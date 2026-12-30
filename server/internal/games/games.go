// Package games holds the games: their creation, and the rooms where the players meet. What happens
// in a game is decided by the engine, a Rust process; this package orders the commands, keeps the
// journal and gives each player their own view.
package games

import (
	"cmp"
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"slices"
	"strings"
	"sync"
	"time"
	"unicode/utf8"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/decks"
	"github.com/acarteron/mtg/server/internal/enginepb"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"google.golang.org/protobuf/proto"
)

var (
	ErrInvalid  = errors.New("invalid request")
	ErrNotFound = errors.New("no such game")
	ErrFull     = errors.New("the game has all its players")
	ErrEngine   = errors.New("the game engine does not answer")
	// ErrConflict: another process wrote in the journal, or the write may have been done.
	ErrConflict = errors.New("the journal has moved on")
)

// NotAllowedError names the cards that did not exist yet in the rules version of the game.
type NotAllowedError struct{ Cards []string }

func (e NotAllowedError) Error() string {
	return "not released yet in this version: " + strings.Join(e.Cards, ", ")
}

const (
	Waiting, Active, Finished = "waiting", "active", "finished"

	// In Sandbox two players face each other. In Horde, one to three play together against a program.
	Sandbox, Horde = "sandbox", "horde"

	maxHordePlayers = 3
	maxCards        = 1000
	// Without the letters and digits that look alike.
	codeLetters, codeLength = "ABCDEFGHJKMNPQRSTUVWXYZ23456789", 6
)

type Game struct {
	ID string
	// Code is what a player gives to another to join.
	Code          string
	Mode, Profile string
	Status        string
	Life          int
	// Size is the number of users the game waits for.
	Size                 int
	Players              []Player
	Winner               int
	CreatedAt, UpdatedAt time.Time
	// Start is the first state, once every player is there.
	Start []byte
}

type Player struct {
	UserID, Name, DeckName string
	Seat                   int
	// Deck is a copy, encoded: later changes of the deck do not touch the game.
	Deck []byte
}

func (g Game) SeatOf(userID string) int {
	for _, p := range g.Players {
		if p.UserID == userID {
			return p.Seat
		}
	}
	return 0
}

// Entry is one command of the journal, with all it takes to play it again.
type Entry struct {
	Seq         uint64
	EventID     string
	ActorID     string
	ClientCmdID string
	Type        string
	// Command is an encoded enginepb.Apply without its state. It holds the seed: never sent.
	Command []byte
	// Digest of the state after the command.
	Digest string
	At     time.Time
	// Memory of the horde after the command.
	Memory []byte
}

type Snapshot struct {
	Seq    uint64
	State  []byte
	Memory []byte
}

type Store interface {
	// Create keeps the game once per key.
	Create(ctx context.Context, g Game, key string) (Game, error)
	Get(ctx context.Context, id string) (Game, error)
	// ByCode finds a game whose last player is awaited.
	ByCode(ctx context.Context, code string) (Game, error)
	// Add adds players from the seat of the first one, and starts the game if start is given. It returns
	// ErrFull once the game has started, and the game with ErrConflict if that seat has been taken.
	Add(ctx context.Context, id string, players []Player, start []byte, at time.Time) (Game, error)
	// List returns the games of the user, last used first.
	List(ctx context.Context, userID string, limit int) ([]Game, error)
	// Cancel removes a game that has not started.
	Cancel(ctx context.Context, id string) error
	Finish(ctx context.Context, id string, winner int, at time.Time) error

	// Append adds the next command, or returns ErrConflict.
	Append(ctx context.Context, gameID string, e Entry) error
	// After returns the commands after seq, in order.
	After(ctx context.Context, gameID string, seq uint64) ([]Entry, error)
	// Commands returns the seq of each command, by actor and client id.
	Commands(ctx context.Context, gameID string) (map[[2]string]uint64, error)
	LastSnapshot(ctx context.Context, gameID string) (Snapshot, bool, error)
	SaveSnapshot(ctx context.Context, gameID string, s Snapshot, at time.Time) error
}

type Asker interface {
	Do(ctx context.Context, req *enginepb.Request) (*enginepb.Response, error)
}

type Thinker interface {
	Think(ctx context.Context, req *enginepb.Think) (*enginepb.Thought, error)
}

type Decks interface {
	Get(ctx context.Context, userID, id string) (decks.View, error)
}

type Names interface {
	ByName(ctx context.Context, name, lang string) (cards.Resolved, error)
}

type Releases interface {
	// FirstReleases gives the day of the first paper printing of each card that has one.
	FirstReleases(ctx context.Context, oracleIDs []string) (map[string]string, error)
}

// Service must be closed. The fields are not to be changed after the first call.
type Service struct {
	Store    Store
	Engine   Asker
	Decks    Decks
	Releases Releases
	Now      func() time.Time
	// Horde plays the horde with cards found in Names. Nil: that mode is not available.
	Horde Thinker
	Names Names
	// HordeDelay is the time between two of its actions, for the players to follow.
	HordeDelay time.Duration
	// PingEvery finds the connections that are dead. IdleAfter closes the rooms left empty.
	PingEvery, IdleAfter time.Duration

	mu     sync.Mutex
	rooms  map[string]*room
	closed bool
}

func (s *Service) List(ctx context.Context, userID string) ([]Game, error) {
	return s.Store.List(ctx, userID, 50)
}

// Get returns a game to its players only.
func (s *Service) Get(ctx context.Context, userID, id string) (Game, error) {
	g, err := s.Store.Get(ctx, id)
	if err == nil && g.SeatOf(userID) == 0 {
		return Game{}, ErrNotFound
	}
	return g, err
}

// New is what the creator of a game chooses.
type New struct {
	Name, DeckID string
	// Profile is Current when empty: the latest rules, with every card.
	Profile string
	// Mode is Sandbox when empty.
	Mode string
	// Players is only for the horde: 1 when absent.
	Players int
}

func (s *Service) Create(ctx context.Context, userID, key string, n New) (Game, error) {
	if len(key) < 8 || len(key) > 100 {
		return Game{}, fmt.Errorf("%w: Idempotency-Key must have 8 to 100 characters", ErrInvalid)
	}
	rules, ok := profile(cmp.Or(n.Profile, Current))
	if !ok {
		return Game{}, fmt.Errorf("%w: unknown rules version", ErrInvalid)
	}
	mode, size := cmp.Or(n.Mode, Sandbox), 2
	switch mode {
	case Sandbox:
		if n.Players != 0 && n.Players != size {
			return Game{}, fmt.Errorf("%w: the sandbox is for two players", ErrInvalid)
		}
	case Horde:
		if size = cmp.Or(n.Players, 1); size < 1 || size > maxHordePlayers {
			return Game{}, fmt.Errorf("%w: 1 to %d players against the horde", ErrInvalid, maxHordePlayers)
		}
		if s.Horde == nil {
			return Game{}, fmt.Errorf("%w: there is no horde on this server", ErrEngine)
		}
	default:
		return Game{}, fmt.Errorf("%w: unknown mode", ErrInvalid)
	}
	p, life, err := s.player(ctx, userID, n.Name, n.DeckID, rules)
	if err != nil {
		return Game{}, err
	}
	p.Seat = 1
	now := s.now()
	g := Game{
		Code: newCode(), Mode: mode, Profile: rules.ID, Status: Waiting, Life: life, Size: size,
		Players: []Player{p}, CreatedAt: now, UpdatedAt: now,
	}
	if size == 1 {
		if g.Players, g.Start, err = s.start(ctx, g, rules); err != nil {
			return Game{}, err
		}
		g.Status = Active
	}
	return s.Store.Create(ctx, g, key)
}

// Join takes the next seat, and starts the game if it was the last one. Joining again changes nothing.
func (s *Service) Join(ctx context.Context, userID, code, name, deckID string) (Game, error) {
	g, err := s.Store.ByCode(ctx, strings.ToUpper(strings.TrimSpace(code)))
	if err != nil {
		return Game{}, err
	}
	if g.SeatOf(userID) != 0 {
		return g, nil
	}
	if g.Status != Waiting {
		return Game{}, ErrFull
	}
	rules, ok := profile(g.Profile)
	if !ok {
		return Game{}, fmt.Errorf("game %s has an unknown rules version %q", g.ID, g.Profile)
	}
	p, _, err := s.player(ctx, userID, name, deckID, rules)
	if err != nil {
		return Game{}, err
	}
	for {
		p.Seat = len(g.Players) + 1
		added := []Player{p}
		var start []byte
		if p.Seat == g.Size {
			full := g
			full.Players = append(slices.Clone(g.Players), p)
			var all []Player
			if all, start, err = s.start(ctx, full, rules); err != nil {
				return Game{}, err
			}
			added = all[len(g.Players):]
		}
		// In conflict, someone else took the seat: the next one may be free.
		if g, err = s.Store.Add(ctx, g.ID, added, start, s.now()); !errors.Is(err, ErrConflict) {
			return g, err
		}
	}
}

// start gives all the players, the horde last if there is one, and the first state.
func (s *Service) start(ctx context.Context, g Game, rules Profile) ([]Player, []byte, error) {
	players := slices.Clone(g.Players)
	if g.Mode == Horde {
		horde, err := s.horde(ctx, len(players), rules)
		if err != nil {
			return nil, nil, err
		}
		players = append(players, horde)
	}
	setup := &enginepb.Setup{RulesProfile: rules.ID, Mulligan: rules.Mulligan, Life: int32(g.Life), Seed: newSeed()}
	for _, each := range players {
		var seat enginepb.Seat
		if err := proto.Unmarshal(each.Deck, &seat); err != nil {
			return nil, nil, err
		}
		setup.Seats = append(setup.Seats, &seat)
	}
	ctx, cancel := context.WithTimeout(ctx, 5*time.Second)
	defer cancel()
	res, err := s.Engine.Do(ctx, &enginepb.Request{Kind: &enginepb.Request_Setup{Setup: setup}})
	if err != nil {
		return nil, nil, err
	}
	if res.Error != nil {
		return nil, nil, fmt.Errorf("%w: %s", ErrInvalid, res.Error.Message)
	}
	if g.Mode == Horde {
		// Better to know now that it does not answer.
		if _, err := s.think(ctx, res.State, uint32(len(players)), nil); err != nil {
			return nil, nil, err
		}
	}
	return players, res.State, nil
}

// Cancel removes a game that has not started, for its creator only.
func (s *Service) Cancel(ctx context.Context, userID, id string) error {
	g, err := s.Get(ctx, userID, id)
	if err != nil {
		return err
	}
	if g.Players[0].UserID != userID {
		return fmt.Errorf("%w: only its creator removes a game", ErrInvalid)
	}
	return s.Store.Cancel(ctx, id)
}

// player reads the deck of a player and checks it against the card pool.
func (s *Service) player(ctx context.Context, userID, name, deckID string, rules Profile) (Player, int, error) {
	name = strings.TrimSpace(name)
	if n := utf8.RuneCountInString(name); n < 1 || n > 30 {
		return Player{}, 0, fmt.Errorf("%w: the name must have 1 to 30 characters", ErrInvalid)
	}
	deck, err := s.Decks.Get(ctx, userID, deckID)
	if err != nil {
		return Player{}, 0, err
	}
	seat, err := seatOf(name, deck)
	if err != nil {
		return Player{}, 0, err
	}
	if rules.Released != "" {
		if err := s.allowed(ctx, deck, rules.Released); err != nil {
			return Player{}, 0, err
		}
	}
	data, err := proto.Marshal(seat)
	life := 20
	if deck.Format == "commander" {
		life = 40
	}
	return Player{UserID: userID, Name: name, DeckName: deck.Name, Deck: data}, life, err
}

var zones = map[string]pb.Zone{
	decks.Main: pb.Zone_ZONE_LIBRARY, decks.Side: pb.Zone_ZONE_SIDEBOARD, decks.Commander: pb.Zone_ZONE_COMMAND,
}

func seatOf(name string, deck decks.View) (*enginepb.Seat, error) {
	seat := &enginepb.Seat{Name: name}
	total, main := 0, 0
	for _, e := range deck.Entries {
		zone, plays := zones[e.Board]
		if !plays {
			continue
		}
		found, ok := deck.Cards[e.ScryfallID]
		if !ok {
			return nil, fmt.Errorf("%w: the deck has a card that no longer exists", ErrInvalid)
		}
		seat.Piles = append(seat.Piles, &enginepb.Pile{Card: cardOf(found.Card), Count: uint32(e.Quantity), Zone: zone})
		total += e.Quantity
		if e.Board == decks.Main {
			main += e.Quantity
		}
	}
	if main == 0 || total > maxCards {
		return nil, fmt.Errorf("%w: a deck must have 1 to %d cards", ErrInvalid, maxCards)
	}
	return seat, nil
}

func cardOf(c cards.Card) *pb.Card {
	out := &pb.Card{
		ScryfallId: c.ScryfallID, Name: c.Name, TypeLine: c.TypeLine, ManaCost: c.ManaCost, Power: c.Power, Toughness: c.Toughness,
	}
	if c.PrintedName != "" {
		out.Name = c.PrintedName
	}
	if c.PrintedType != "" {
		out.TypeLine = c.PrintedType
	}
	if c.Images != nil {
		out.Image = c.Images.Normal
	}
	for i, f := range c.Faces {
		if i == 0 {
			if f.PrintedName != "" && c.PrintedName == "" {
				out.Name = f.PrintedName
			}
			if out.ManaCost == "" {
				out.ManaCost = f.ManaCost
			}
			if out.Power == "" {
				out.Power, out.Toughness = f.Power, f.Toughness
			}
		}
		if f.Images == nil {
			continue
		}
		if i == 0 && out.Image == "" {
			out.Image = f.Images.Normal
		} else if i == 1 && c.Images == nil {
			out.BackImage = f.Images.Normal
		}
	}
	return out
}

func (s *Service) allowed(ctx context.Context, deck decks.View, last string) error {
	names := map[string]string{}
	for _, e := range deck.Entries {
		if _, plays := zones[e.Board]; plays {
			c := deck.Cards[e.ScryfallID].Card
			names[c.OracleID] = cmp.Or(c.PrintedName, c.Name)
		}
	}
	ids := make([]string, 0, len(names))
	for id := range names {
		ids = append(ids, id)
	}
	first, err := s.Releases.FirstReleases(ctx, ids)
	if err != nil {
		return err
	}
	var refused []string
	for id, name := range names {
		if day, printed := first[id]; !printed || day > last {
			refused = append(refused, name)
		}
	}
	if len(refused) == 0 {
		return nil
	}
	slices.Sort(refused)
	return NotAllowedError{refused}
}

func (s *Service) now() time.Time { return s.Now().UTC().Truncate(time.Millisecond) }

func newSeed() []byte {
	seed := make([]byte, 32)
	_, _ = rand.Read(seed) // Never fails: it stops the program instead.
	return seed
}

func newCode() string {
	random := newSeed()
	code := make([]byte, codeLength)
	for i := range code {
		// 31 letters for 256 values: slightly uneven, which is of no use to anyone.
		code[i] = codeLetters[int(random[i])%len(codeLetters)]
	}
	return string(code)
}
