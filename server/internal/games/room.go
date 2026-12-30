package games

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"log"
	"slices"
	"sync"
	"time"
	"unicode/utf8"

	"github.com/acarteron/mtg/server/internal/enginepb"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"google.golang.org/protobuf/proto"
)

const (
	snapshotEvery = 50
	// Events kept to catch up a player who comes back.
	keptEvents = 200
	// Messages waiting for a slow player before they are disconnected.
	maxWaiting = 256
	writeLimit = 10 * time.Second
	// To carry out a command.
	commandLimit = 5 * time.Second
)

// room is a game in memory. Commands go through it one at a time, whoever sends them.
type room struct {
	s    *Service
	id   string
	game Game

	mu     sync.Mutex
	closed bool
	state  []byte
	seq    uint64
	// The last events, one version per seat.
	recent [][]*pb.Event
	// Seq of each command already applied, by user and client id.
	done     map[[2]string]uint64
	players  map[*player]bool
	savedSeq uint64
	idle     *time.Timer

	// Seat of the horde, or 0. What it remembers, what it is about to do, and whether it will soon.
	horde  uint32
	memory []byte
	next   *pb.Command
	waking bool
	// The journal may hold a command the room has not seen: it must be read again.
	inDoubt bool
}

// player is one connection. A user may have several.
type player struct {
	seat   int
	userID string
	out    chan []byte
	// Ends the connection. Can be called several times.
	leave context.CancelFunc
}

// room returns the open room of the game, opening it if needed.
func (s *Service) room(ctx context.Context, g Game) (*room, error) {
	s.mu.Lock()
	if s.closed {
		s.mu.Unlock()
		return nil, errors.New("the server is stopping")
	}
	if s.rooms == nil {
		s.rooms = map[string]*room{}
	}
	r := s.rooms[g.ID]
	if r == nil {
		r = &room{s: s, id: g.ID, game: g, players: map[*player]bool{}, closed: true, horde: uint32(g.SeatOf(hordeID))}
		s.rooms[g.ID] = r
		// Taken before anyone else can see the room: they wait until it is loaded.
		r.mu.Lock()
		s.mu.Unlock()
		defer r.mu.Unlock()
		if err := r.load(ctx); err != nil {
			s.forget(r)
			return nil, err
		}
		r.closed = false
		r.idle = time.AfterFunc(s.IdleAfter, r.closeIfEmpty)
		return r, nil
	}
	s.mu.Unlock()
	return r, nil
}

func (s *Service) forget(r *room) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.rooms[r.id] == r {
		delete(s.rooms, r.id)
	}
}

// load rebuilds the state from the last snapshot and the journal.
func (r *room) load(ctx context.Context) error {
	last, found, err := r.s.Store.LastSnapshot(ctx, r.id)
	if err != nil {
		return err
	}
	if !found {
		last = Snapshot{State: r.game.Start}
	}
	r.state, r.seq, r.savedSeq, r.memory = last.State, last.Seq, last.Seq, last.Memory
	if r.done, err = r.s.Store.Commands(ctx, r.id); err != nil {
		return err
	}
	entries, err := r.s.Store.After(ctx, r.id, last.Seq)
	if err != nil {
		return err
	}
	for _, e := range entries {
		var command enginepb.Apply
		if err := proto.Unmarshal(e.Command, &command); err != nil {
			return err
		}
		command.State = r.state
		res, err := r.s.Engine.Do(ctx, &enginepb.Request{Kind: &enginepb.Request_Apply{Apply: &command}})
		if err != nil {
			return err
		}
		if res.Error != nil {
			return fmt.Errorf("game %s: command %d is refused when played again: %s", r.id, e.Seq, res.Error.Message)
		}
		if res.Seq != e.Seq {
			return fmt.Errorf("game %s: command %d comes back as %d", r.id, e.Seq, res.Seq)
		}
		if digest(res.State) != e.Digest {
			// The engine has changed since. In a sandbox, going on beats losing the game.
			log.Printf("game %s: command %d played again gives another state", r.id, e.Seq)
		}
		r.apply(res, e)
	}
	if r.horde != 0 && r.game.Status != Finished {
		thought, err := r.s.think(ctx, r.state, r.horde, r.memory)
		if err != nil {
			return err
		}
		r.next = thought.Command
	}
	return nil
}

// apply moves the room to the state after an entry of the journal.
func (r *room) apply(res *enginepb.Response, e Entry) {
	for _, event := range res.Events {
		event.GameId, event.EventId, event.TsMs = r.id, e.EventID, e.At.UnixMilli()
	}
	res.Events[r.game.SeatOf(e.ActorID)-1].ClientCmdId = e.ClientCmdID
	r.state, r.seq, r.memory = res.State, res.Seq, e.Memory
	r.recent = append(r.recent, res.Events)
	if len(r.recent) > keptEvents {
		r.recent = slices.Clone(r.recent[len(r.recent)-keptEvents:])
	}
}

func digest(state []byte) string {
	sum := sha256.Sum256(state)
	return hex.EncodeToString(sum[:8])
}

var errClosed = errors.New("the room is closed")

// join adds a connection and sends what it lacks since lastSeq.
func (r *room) join(ctx context.Context, p *player, lastSeq uint64) error {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.closed {
		return errClosed
	}
	if missed := r.seq - lastSeq; lastSeq > 0 && lastSeq <= r.seq && missed <= uint64(len(r.recent)) {
		for _, events := range r.recent[len(r.recent)-int(missed):] {
			r.send(p, &pb.ServerMessage{Kind: &pb.ServerMessage_Event{Event: events[p.seat-1]}})
		}
	} else {
		res, err := r.s.Engine.Do(ctx, &enginepb.Request{Kind: &enginepb.Request_Views{Views: &enginepb.Views{State: r.state}}})
		if err != nil {
			return err
		}
		if res.Error != nil {
			return errors.New(res.Error.Message)
		}
		r.send(p, &pb.ServerMessage{Kind: &pb.ServerMessage_Snapshot{Snapshot: &pb.Snapshot{
			GameId: r.id, Seq: res.Seq, You: uint32(p.seat), View: res.Views[p.seat-1],
		}}})
	}
	r.idle.Stop()
	r.players[p] = true
	r.sayPresence()
	r.wake(r.s.HordeDelay)
	return nil
}

func (r *room) quit(p *player) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if !r.players[p] {
		return
	}
	delete(r.players, p)
	if len(r.players) == 0 {
		r.idle.Reset(r.s.IdleAfter)
	}
	r.sayPresence()
}

func (r *room) sayPresence() {
	var seats []uint32
	if r.horde != 0 {
		seats = append(seats, r.horde)
	}
	for p := range r.players {
		if !slices.Contains(seats, uint32(p.seat)) {
			seats = append(seats, uint32(p.seat))
		}
	}
	slices.Sort(seats)
	for p := range r.players {
		r.send(p, &pb.ServerMessage{Kind: &pb.ServerMessage_Presence{Presence: &pb.Presence{Connected: seats}}})
	}
}

// send never waits: a player who does not follow is disconnected and will catch up.
func (r *room) send(p *player, m *pb.ServerMessage) {
	data, err := proto.Marshal(m)
	if err != nil {
		log.Printf("game %s: %v", r.id, err)
		p.leave()
		return
	}
	select {
	case p.out <- data:
	default:
		p.leave()
	}
}

func (r *room) refuse(p *player, id string, code pb.ErrorCode, message string) {
	r.send(p, &pb.ServerMessage{Kind: &pb.ServerMessage_Error{Error: &pb.Error{ClientCmdId: id, Code: code, Message: message}}})
}

func (r *room) command(p *player, c *pb.Command) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if !r.players[p] {
		return
	}
	id := c.GetClientCmdId()
	if id == "" || len(id) > 64 || !utf8.ValidString(id) || c.GetAction() == nil {
		r.refuse(p, "", pb.ErrorCode_ERROR_CODE_MALFORMED, "a command needs an action and a client_cmd_id of 1 to 64 bytes")
		return
	}
	ack := func(seq uint64) {
		r.send(p, &pb.ServerMessage{Kind: &pb.ServerMessage_Ack{Ack: &pb.Ack{ClientCmdId: id, Seq: seq}}})
	}
	if seq, known := r.done[[2]string{p.userID, id}]; known {
		ack(seq)
		return
	}

	// Not the life of the connection: a command under way is finished even if its player leaves.
	ctx, cancel := context.WithTimeout(context.Background(), commandLimit)
	defer cancel()
	seq, refusal := r.do(ctx, p.userID, uint32(p.seat), id, c)
	if refusal != nil {
		r.refuse(p, id, refusal.Code, refusal.Message)
		if r.inDoubt {
			r.shut()
		}
		return
	}
	ack(seq)
}

// do carries out a command: the engine, the horde, the journal, then the players.
func (r *room) do(ctx context.Context, actor string, seat uint32, id string, c *pb.Command) (uint64, *pb.Error) {
	refused := func(code pb.ErrorCode, message string) (uint64, *pb.Error) {
		return 0, &pb.Error{Code: code, Message: message}
	}
	unavailable := func(err error) (uint64, *pb.Error) {
		log.Printf("game %s: %v", r.id, err)
		return refused(pb.ErrorCode_ERROR_CODE_UNAVAILABLE, "try again")
	}
	apply := &enginepb.Apply{Seat: seat, Command: c, Seed: newSeed()}
	journal, err := proto.Marshal(apply)
	if err != nil {
		return refused(pb.ErrorCode_ERROR_CODE_MALFORMED, "unreadable command")
	}
	apply.State, apply.View = r.state, r.horde
	res, err := r.s.Engine.Do(ctx, &enginepb.Request{Kind: &enginepb.Request_Apply{Apply: apply}})
	if err != nil {
		return unavailable(err)
	}
	if res.Error != nil {
		return refused(res.Error.Code, res.Error.Message)
	}
	thought := &enginepb.Thought{}
	if r.horde != 0 {
		// Before the journal, which keeps what it remembers: without an answer, nothing has happened.
		thought, err = r.s.Horde.Think(ctx, &enginepb.Think{Seat: r.horde, View: res.Views[0], Event: res.Events[r.horde-1], Memory: r.memory})
		if err != nil {
			return unavailable(err)
		}
	}

	entry := Entry{
		Seq: res.Seq, EventID: rand.Text(), ActorID: actor, ClientCmdID: id, Type: typeOf(c),
		Command: journal, Digest: digest(res.State), At: r.s.now(), Memory: thought.Memory,
	}
	if err := r.s.Store.Append(ctx, r.id, entry); err != nil {
		// It may have been written all the same. Only the journal knows: read it again.
		r.inDoubt = true
		return unavailable(fmt.Errorf("journal: %w", err))
	}
	r.apply(res, entry)
	r.next = thought.Command
	r.done[[2]string{actor, id}] = res.Seq
	for each := range r.players {
		r.send(each, &pb.ServerMessage{Kind: &pb.ServerMessage_Event{Event: res.Events[each.seat-1]}})
	}
	if res.Finished && r.game.Status != Finished {
		if err := r.s.Store.Finish(ctx, r.id, int(res.Winner), r.s.now()); err != nil {
			log.Printf("game %s: finish: %v", r.id, err)
		} else {
			r.game.Status = Finished
		}
	}
	if r.seq-r.savedSeq >= snapshotEvery {
		r.save(ctx)
	}
	r.wake(r.s.HordeDelay)
	return res.Seq, nil
}

// typeOf names the action, for the one who reads the journal.
func typeOf(c *pb.Command) string {
	m := c.ProtoReflect()
	return string(m.WhichOneof(m.Descriptor().Oneofs().ByName("action")).Name())
}

// save writes a snapshot. Without it, the journal is only longer to read.
func (r *room) save(ctx context.Context) {
	if r.seq == r.savedSeq {
		return
	}
	if err := r.s.Store.SaveSnapshot(ctx, r.id, Snapshot{r.seq, r.state, r.memory}, r.s.now()); err != nil {
		log.Printf("game %s: snapshot: %v", r.id, err)
		return
	}
	r.savedSeq = r.seq
}

// shut disconnects everyone. The next connection reads the game again.
func (r *room) shut() {
	r.closed = true
	r.idle.Stop()
	for p := range r.players {
		// The writer empties the queue before it stops.
		close(p.out)
	}
	clear(r.players)
	r.s.forget(r)
}

func (r *room) closeIfEmpty() {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.closed || len(r.players) > 0 {
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), writeLimit)
	defer cancel()
	r.save(ctx)
	r.shut()
}

// Close saves the games under way and disconnects the players.
func (s *Service) Close() {
	s.mu.Lock()
	s.closed = true
	open := make([]*room, 0, len(s.rooms))
	for _, r := range s.rooms {
		open = append(open, r)
	}
	s.mu.Unlock()
	ctx, cancel := context.WithTimeout(context.Background(), writeLimit)
	defer cancel()
	for _, r := range open {
		r.mu.Lock()
		if !r.closed {
			r.save(ctx)
			r.shut()
		}
		r.mu.Unlock()
	}
}
