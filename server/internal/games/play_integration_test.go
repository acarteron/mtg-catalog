//go:build integration

package games_test

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"math/rand/v2"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/db"
	"github.com/acarteron/mtg/server/internal/decks"
	"github.com/acarteron/mtg/server/internal/gameclient"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"github.com/acarteron/mtg/server/internal/games"
	"github.com/coder/websocket"
	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
	"google.golang.org/protobuf/proto"
)

// oneDeck gives each user 40 cards whose names tell whose they are: "ann-0"...
type oneDeck struct{}

func (oneDeck) Get(_ context.Context, userID, _ string) (decks.View, error) {
	v := decks.View{Deck: decks.Deck{Content: decks.Content{Name: userID + "'s deck"}}, Cards: map[string]cards.Resolved{}}
	for i := range 40 {
		id := fmt.Sprintf("%s-%d", userID, i)
		v.Entries = append(v.Entries, decks.Entry{ScryfallID: id, Quantity: 1, Board: decks.Main})
		v.Cards[id] = cards.Resolved{Card: cards.Card{ScryfallID: id, OracleID: id, Name: id}}
	}
	return v, nil
}

type table struct {
	*testing.T
	ctx    context.Context
	db     *mongo.Database
	socket string
	engine *exec.Cmd
	s      *games.Service
	web    *httptest.Server
	store  games.Store
	ping   time.Duration
	// Only with the horde.
	horde    string
	hordeCmd *exec.Cmd
	delay    time.Duration
}

func newTable(t *testing.T) *table {
	t.Helper()
	uri, bin := os.Getenv("MONGO_URI"), os.Getenv("ENGINE_BIN")
	if uri == "" || bin == "" {
		t.Skip("set MONGO_URI and ENGINE_BIN to run this integration test")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	t.Cleanup(cancel)
	client, err := db.Connect(ctx, uri)
	if err != nil {
		t.Fatal(err)
	}
	database := client.Database("mtg_test_" + strings.ToLower(t.Name()[4:min(len(t.Name()), 34)]))
	if err := db.EnsureIndexes(ctx, database); err != nil {
		t.Fatal(err)
	}
	tb := &table{T: t, ctx: ctx, db: database, socket: filepath.Join(t.TempDir(), "e.sock"), store: games.NewStore(database), ping: 5 * time.Second}
	t.Cleanup(func() {
		tb.stop()
		tb.stopEngine()
		_ = database.Drop(context.Background())
		_ = client.Disconnect(context.Background())
	})
	tb.startEngine()
	tb.start()
	return tb
}

func (t *table) startEngine() {
	t.engine = exec.Command(os.Getenv("ENGINE_BIN"))
	t.engine.Env = []string{"ENGINE_SOCKET=" + t.socket}
	if err := t.engine.Start(); err != nil {
		t.Fatal(err)
	}
}
func (t *table) stopEngine() {
	_ = t.engine.Process.Kill()
	_ = t.engine.Wait()
}

func (t *table) start() {
	t.s = &games.Service{Store: t.store, Engine: games.NewEngine(t.socket), Decks: oneDeck{}, Releases: cards.NewStore(t.db), Now: time.Now, PingEvery: t.ping, IdleAfter: time.Minute, Names: zombies{}, HordeDelay: t.delay}
	if t.horde != "" {
		t.s.Horde = games.NewEngine(t.horde)
	}
	// The token is the user.
	t.web = httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if err := t.s.Connect(w, r, strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer "), r.URL.Path[1:]); err != nil {
			http.Error(w, err.Error(), http.StatusNotFound)
		}
	}))
}
func (t *table) stop() {
	t.s.Close()
	t.web.Close()
}

func (t *table) must(err error) {
	t.Helper()
	if err != nil {
		t.Fatal(err)
	}
}

// game starts a game between ann and bob.
func (t *table) game() games.Game {
	t.Helper()
	g, err := t.s.Create(t.ctx, "ann", "key-of-ann", games.New{Name: "Ann", DeckID: "d", Profile: games.Current})
	t.must(err)
	g, err = t.s.Join(t.ctx, "bob", strings.ToLower(g.Code), "Bob", "d")
	t.must(err)
	return g
}
func (t *table) url(g games.Game) string { return t.web.URL + "/" + g.ID }
func (t *table) sit(g games.Game, user string) *gameclient.Client {
	t.Helper()
	c, err := gameclient.Dial(t.ctx, t.url(g), user)
	t.must(err)
	t.Cleanup(c.Close)
	t.must(c.Until(t.ctx, func() bool { return c.View != nil && c.Connected != nil }))
	return c
}

func draw(n uint32) *pb.Command {
	return &pb.Command{Action: &pb.Command_Draw{Draw: &pb.Draw{Count: n}}}
}
func play(c *gameclient.Client) *pb.Command {
	hand, _ := c.Zone(c.Seat, pb.Zone_ZONE_HAND)
	return &pb.Command{Action: &pb.Command_Move{Move: &pb.Move{Ids: hand[:1], To: pb.Zone_ZONE_BATTLEFIELD}}}
}
func size(c *gameclient.Client, seat uint32, z pb.Zone) int {
	_, n := c.Zone(seat, z)
	return n
}

func TestJoin_TwoPlayersAndNoMore(t0 *testing.T) {
	t := newTable(t0)
	ann, err := t.s.Create(t.ctx, "ann", "key-of-ann", games.New{Name: "Ann", DeckID: "d", Profile: "9ed"})
	if err == nil {
		t.Fatal("releases are unknown here: the 9th edition must be refused")
	}
	ann, err = t.s.Create(t.ctx, "ann", "key-of-ann", games.New{Name: "Ann", DeckID: "d", Profile: games.Current})
	t.must(err)
	if again, err := t.s.Create(t.ctx, "ann", "key-of-ann", games.New{Name: "Ann", DeckID: "d", Profile: games.Current}); err != nil || again.ID != ann.ID {
		t.Fatalf("created twice: %v", err)
	}
	if g, err := t.s.Join(t.ctx, "ann", ann.Code, "Ann", "d"); err != nil || g.Status != games.Waiting {
		t.Fatalf("one cannot play alone: %+v, %v", g.Status, err)
	}
	if _, err := gameclient.Dial(t.ctx, t.url(ann), "ann"); err == nil {
		t.Fatal("nobody to play with yet")
	}
	// Several want the last seat.
	var won, full atomic.Int32
	var all sync.WaitGroup
	for i := range 5 {
		all.Go(func() {
			switch _, err := t.s.Join(t.ctx, fmt.Sprintf("user%d", i), ann.Code, "X", "d"); {
			case err == nil:
				won.Add(1)
			case errors.Is(err, games.ErrFull):
				full.Add(1)
			}
		})
	}
	all.Wait()
	if won.Load() != 1 || full.Load() != 4 {
		t.Fatalf("%d joined, %d refused", won.Load(), full.Load())
	}
	g, err := t.s.Get(t.ctx, "ann", ann.ID)
	t.must(err)
	if g.Status != games.Active || len(g.Players) != 2 {
		t.Fatalf("%+v", g.Status)
	}
	if again, err := t.s.Join(t.ctx, g.Players[1].UserID, g.Code, "X", "d"); err != nil || again.ID != g.ID {
		t.Fatalf("joining again: %v", err)
	}
	for _, err := range []error{
		func() error { _, err := t.s.Get(t.ctx, "eve", g.ID); return err }(),
		func() error { _, err := t.s.Join(t.ctx, "eve", "NOCODE", "X", "d"); return err }(),
		t.s.Cancel(t.ctx, "eve", g.ID),
	} {
		if !errors.Is(err, games.ErrNotFound) {
			t.Errorf("another user: %v", err)
		}
	}
	if err := t.s.Cancel(t.ctx, "ann", g.ID); !errors.Is(err, games.ErrFull) {
		t.Errorf("cancelled a started game: %v", err)
	}
	list, err := t.s.List(t.ctx, "ann")
	if err != nil || len(list) != 1 || list[0].Start != nil || list[0].Players[0].Deck != nil {
		t.Errorf("list: %+v, %v", list, err)
	}
	if _, err := gameclient.Dial(t.ctx, t.url(g), "eve"); err == nil {
		t.Error("eve sat down")
	}
}

func TestPlay_EachSeesTheirOwnSide(t0 *testing.T) {
	t := newTable(t0)
	g := t.game()
	ann, bob := t.sit(g, "ann"), t.sit(g, "bob")
	if ann.Seat != 1 || bob.Seat != 2 || size(ann, 2, pb.Zone_ZONE_HAND) != 7 {
		t.Fatalf("seats %d, %d", ann.Seat, bob.Seat)
	}
	t.must(ann.Until(t.ctx, func() bool { return len(ann.Connected) == 2 }))
	t.must(ann.Do(t.ctx, draw(1)))
	t.must(ann.Do(t.ctx, &pb.Command{Action: &pb.Command_Look{Look: &pb.Look{Count: 5}}}))
	t.must(bob.Do(t.ctx, draw(2)))
	t.must(bob.Until(t.ctx, func() bool { return bob.Seq == 3 }))
	t.must(ann.Until(t.ctx, func() bool { return ann.Seq == 3 }))
	if ids, n := ann.Zone(1, pb.Zone_ZONE_HAND); len(ids) != 8 || n != 8 || !strings.HasPrefix(ann.Object(ids[7]).Card.Name, "ann-") {
		t.Errorf("ann sees %d of %d", len(ids), n)
	}
	if ids, n := bob.Zone(1, pb.Zone_ZONE_HAND); len(ids) != 0 || n != 8 {
		t.Errorf("bob sees %d of %d", len(ids), n)
	}
	// On the wire, up to now, including after coming back.
	t.must(bob.Reconnect(t.ctx, t.url(g), "bob"))
	bob.Seq = 0
	t.must(bob.Reconnect(t.ctx, t.url(g), "bob"))
	t.must(bob.Until(t.ctx, func() bool { return bob.Seq == 3 }))
	for _, frame := range bob.Raw {
		if bytes.Contains(frame, []byte("ann-")) {
			t.Fatal("a hidden card was sent to bob")
		}
	}
	// Played, it is seen by both.
	t.must(ann.Do(t.ctx, play(ann)))
	t.must(bob.Until(t.ctx, func() bool { return bob.Seq == 4 }))
	ids, _ := bob.Zone(1, pb.Zone_ZONE_BATTLEFIELD)
	if len(ids) != 1 || !strings.HasPrefix(bob.Object(ids[0]).Card.Name, "ann-") {
		t.Errorf("bob sees %v on the battlefield", ids)
	}
	if err := bob.Do(t.ctx, &pb.Command{Action: &pb.Command_Move{Move: &pb.Move{Ids: ids, To: pb.Zone_ZONE_HAND}}}); gameclient.Code(err) != pb.ErrorCode_ERROR_CODE_NOT_YOURS {
		t.Errorf("bob took a card of ann: %v", err)
	}
}

func TestCommand_SentTwiceIsAppliedOnce(t0 *testing.T) {
	t := newTable(t0)
	g := t.game()
	ann, bob := t.sit(g, "ann"), t.sit(g, "bob")
	c := draw(1)
	c.ClientCmdId = "same"
	t.must(ann.Do(t.ctx, c))
	t.must(ann.Do(t.ctx, c))
	// Each player has their own names for commands.
	d := draw(1)
	d.ClientCmdId = "same"
	t.must(bob.Do(t.ctx, d))
	// Still known after the server restarts.
	t.stop()
	t.start()
	t.must(ann.Reconnect(t.ctx, t.url(g), "ann"))
	t.must(ann.Do(t.ctx, c))
	if ann.Seq != 2 || size(ann, 1, pb.Zone_ZONE_HAND) != 8 {
		t.Errorf("seq %d, %d cards", ann.Seq, size(ann, 1, pb.Zone_ZONE_HAND))
	}
	if n, err := t.db.Collection("game_events").CountDocuments(t.ctx, bson.D{}); err != nil || n != 2 {
		t.Errorf("%d entries, %v", n, err)
	}
}

func TestReconnect_CatchesUp(t0 *testing.T) {
	t := newTable(t0)
	g := t.game()
	ann, bob := t.sit(g, "ann"), t.sit(g, "bob")
	t.must(bob.Do(t.ctx, draw(1)))
	bob.Close()
	t.must(ann.Until(t.ctx, func() bool { return slices.Equal(ann.Connected, []uint32{1}) }))
	for range 3 {
		t.must(ann.Do(t.ctx, draw(1)))
	}
	before := len(bob.Raw)
	t.must(bob.Reconnect(t.ctx, t.url(g), "bob"))
	t.must(bob.Until(t.ctx, func() bool { return bob.Seq == 4 }))
	for _, frame := range bob.Raw[before:] {
		var m pb.ServerMessage
		t.must(proto.Unmarshal(frame, &m))
		if m.GetSnapshot() != nil {
			t.Error("the missed events were enough")
		}
	}
	// From too far, or from the future: a snapshot.
	for _, seq := range []uint64{0, 99} {
		c := &gameclient.Client{Seq: seq}
		conn, _, err := websocket.Dial(t.ctx, t.url(g), &websocket.DialOptions{HTTPHeader: http.Header{"Authorization": {"Bearer bob"}}})
		t.must(err)
		hello, _ := proto.Marshal(&pb.ClientMessage{Kind: &pb.ClientMessage_Hello{Hello: &pb.Hello{LastSeq: c.Seq}}})
		t.must(conn.Write(t.ctx, websocket.MessageBinary, hello))
		_, data, err := conn.Read(t.ctx)
		t.must(err)
		var m pb.ServerMessage
		t.must(proto.Unmarshal(data, &m))
		if m.GetSnapshot().GetSeq() != 4 || !proto.Equal(m.GetSnapshot().View, bob.View) {
			t.Errorf("after %d: %v", seq, m.GetSnapshot().GetSeq())
		}
		_ = conn.CloseNow()
	}
}

func TestEngineAndServer_StopWithoutLoss(t0 *testing.T) {
	t := newTable(t0)
	g := t.game()
	ann, bob := t.sit(g, "ann"), t.sit(g, "bob")
	t.must(ann.Do(t.ctx, draw(1)))
	t.stopEngine()
	restarted := make(chan struct{})
	time.AfterFunc(300*time.Millisecond, func() {
		defer close(restarted)
		t.startEngine()
	})
	// The command waits for the engine to be back.
	err := ann.Do(t.ctx, draw(1))
	<-restarted
	t.must(err)
	for range 60 {
		t.must(bob.Do(t.ctx, &pb.Command{Action: &pb.Command_ChangeLife{ChangeLife: &pb.ChangeLife{Delta: -1}}}))
	}
	t.must(ann.Until(t.ctx, func() bool { return ann.Seq == 62 }))
	want := proto.Clone(ann.View)

	// A crash: the last snapshot is old, the rest comes from the journal.
	snapshots := t.db.Collection("game_snapshots")
	if n, err := snapshots.CountDocuments(t.ctx, bson.D{}); err != nil || n != 1 {
		t.Fatalf("%d snapshots, %v", n, err)
	}
	old, err := snapshots.Find(t.ctx, bson.D{})
	t.must(err)
	var kept []bson.D
	t.must(old.All(t.ctx, &kept))
	t.stop()
	_, err = snapshots.DeleteMany(t.ctx, bson.D{})
	t.must(err)
	for _, with := range [][]bson.D{kept, nil} {
		if with != nil {
			_, err = snapshots.InsertMany(t.ctx, with)
			t.must(err)
		}
		t.start()
		again := t.sit(g, "ann")
		if again.Seq != 62 || !proto.Equal(again.View, want) {
			t.Fatalf("with %d snapshots, the game came back different", len(with))
		}
		t.stop()
		_, err = snapshots.DeleteMany(t.ctx, bson.D{})
		t.must(err)
	}
	t.start()
}

// lostAnswer writes in the journal but says it failed, once.
type lostAnswer struct {
	games.Store
	fail atomic.Bool
}

func (l *lostAnswer) Append(ctx context.Context, id string, e games.Entry) error {
	err := l.Store.Append(ctx, id, e)
	if l.fail.CompareAndSwap(true, false) {
		return errors.New("connection lost")
	}
	return err
}

func TestJournal_InDoubtIsReadAgain(t0 *testing.T) {
	t := newTable(t0)
	lost := &lostAnswer{Store: t.store}
	t.stop()
	t.store = lost
	t.start()
	g := t.game()
	ann := t.sit(g, "ann")
	lost.fail.Store(true)
	c := draw(1)
	if err := ann.Do(t.ctx, c); gameclient.Code(err) != pb.ErrorCode_ERROR_CODE_UNAVAILABLE {
		t.Fatalf("got %v", err)
	}
	if _, err := ann.Next(t.ctx); err == nil {
		t.Fatal("the connection must end")
	}
	t.must(ann.Reconnect(t.ctx, t.url(g), "ann"))
	t.must(ann.Do(t.ctx, c))
	if ann.Seq != 1 || size(ann, 1, pb.Zone_ZONE_HAND) != 8 {
		t.Errorf("seq %d, %d cards: drawn twice", ann.Seq, size(ann, 1, pb.Zone_ZONE_HAND))
	}
}

func TestSocket_DeadOrRudeConnections(t0 *testing.T) {
	t := newTable(t0)
	t.stop()
	t.ping = 200 * time.Millisecond
	t.start()
	g := t.game()
	ann := t.sit(g, "ann")
	header := &websocket.DialOptions{HTTPHeader: http.Header{"Authorization": {"Bearer bob"}}}
	hello, _ := proto.Marshal(&pb.ClientMessage{Kind: &pb.ClientMessage_Hello{Hello: &pb.Hello{}}})

	// It does not answer pings, since nobody reads it.
	dead, _, err := websocket.Dial(t.ctx, t.url(g), header)
	t.must(err)
	defer dead.CloseNow()
	t.must(dead.Write(t.ctx, websocket.MessageBinary, hello))
	t.must(ann.Until(t.ctx, func() bool { return len(ann.Connected) == 2 }))
	t.must(ann.Until(t.ctx, func() bool { return len(ann.Connected) == 1 }))

	rude, _, err := websocket.Dial(t.ctx, t.url(g), header)
	t.must(err)
	defer rude.CloseNow()
	t.must(rude.Write(t.ctx, websocket.MessageBinary, hello))
	answers := func(kind websocket.MessageType, data []byte) pb.ErrorCode {
		t.Helper()
		t.must(rude.Write(t.ctx, kind, data))
		for {
			_, got, err := rude.Read(t.ctx)
			t.must(err)
			var m pb.ServerMessage
			t.must(proto.Unmarshal(got, &m))
			if m.GetError() != nil {
				return m.GetError().Code
			}
		}
	}
	command := func(c *pb.Command) []byte {
		data, _ := proto.Marshal(&pb.ClientMessage{Kind: &pb.ClientMessage_Command{Command: c}})
		return data
	}
	for name, code := range map[string]pb.ErrorCode{
		"text":      answers(websocket.MessageText, []byte("hello")),
		"noise":     answers(websocket.MessageBinary, []byte{0xff, 0xff}),
		"empty":     answers(websocket.MessageBinary, nil),
		"no id":     answers(websocket.MessageBinary, command(draw(1))),
		"no action": answers(websocket.MessageBinary, command(&pb.Command{ClientCmdId: "x"})),
		"long id":   answers(websocket.MessageBinary, command(&pb.Command{ClientCmdId: strings.Repeat("x", 65), Action: draw(1).Action})),
	} {
		if code != pb.ErrorCode_ERROR_CODE_MALFORMED {
			t.Errorf("%s: %v", name, code)
		}
	}
	// Not a hello first: out.
	c, _, err := websocket.Dial(t.ctx, t.url(g), header)
	t.must(err)
	t.must(c.Write(t.ctx, websocket.MessageBinary, command(draw(1))))
	if _, _, err := c.Read(t.ctx); websocket.CloseStatus(err) != websocket.StatusPolicyViolation {
		t.Errorf("without hello: %v", err)
	}
	// A page of another site.
	evil := &websocket.DialOptions{HTTPHeader: http.Header{"Authorization": {"Bearer bob"}, "Origin": {"https://evil.example"}}}
	if _, _, err := websocket.Dial(t.ctx, t.url(g), evil); err == nil {
		t.Error("a page of another site connected")
	}
}

func TestConcede_FinishesTheGame(t0 *testing.T) {
	t := newTable(t0)
	g := t.game()
	ann, bob := t.sit(g, "ann"), t.sit(g, "bob")
	t.must(ann.Do(t.ctx, &pb.Command{Action: &pb.Command_Concede{Concede: &pb.Concede{}}}))
	t.must(bob.Until(t.ctx, func() bool { return bob.View.Outcome.GetFinished() }))
	if err := bob.Do(t.ctx, draw(1)); gameclient.Code(err) != pb.ErrorCode_ERROR_CODE_GAME_OVER {
		t.Errorf("got %v", err)
	}
	g, err := t.s.Get(t.ctx, "ann", g.ID)
	if err != nil || g.Status != games.Finished || g.Winner != 2 {
		t.Errorf("%s, winner %d, %v", g.Status, g.Winner, err)
	}
}

func TestBothAtOnce_AgreeInTheEnd(t0 *testing.T) {
	t := newTable(t0)
	g := t.game()
	ann, bob := t.sit(g, "ann"), t.sit(g, "bob")
	const each = 150
	var all sync.WaitGroup
	for n, c := range []*gameclient.Client{ann, bob} {
		all.Go(func() {
			d := rand.New(rand.NewPCG(1, uint64(n)))
			for i := range each {
				var command *pb.Command
				hand, _ := c.Zone(c.Seat, pb.Zone_ZONE_HAND)
				switch {
				case len(hand) > 0 && d.IntN(3) == 0:
					command = play(c)
				case d.IntN(4) == 0 && size(c, c.Seat, pb.Zone_ZONE_LIBRARY) > 0:
					command = draw(1)
				default:
					command = &pb.Command{Action: &pb.Command_Roll{Roll: &pb.Roll{Sides: 6, Count: 1}}}
				}
				if err := c.Do(t.ctx, command); err != nil {
					t.Errorf("command %d of %d: %v", i, n, err)
					return
				}
				if i%40 == 39 {
					if err := c.Reconnect(t.ctx, t.url(g), []string{"ann", "bob"}[n]); err != nil {
						t.Errorf("reconnection: %v", err)
						return
					}
				}
			}
			if err := c.Until(t.ctx, func() bool { return c.Seq == 2*each }); err != nil {
				t.Error(err)
			}
		})
	}
	all.Wait()
	if !proto.Equal(t.sit(g, "ann").View, ann.View) || !proto.Equal(t.sit(g, "bob").View, bob.View) {
		t.Error("following the events does not give the state of the server")
	}
}
