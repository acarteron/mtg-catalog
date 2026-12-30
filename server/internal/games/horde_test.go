package games

import (
	"context"
	"errors"
	"slices"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/decks"
	"github.com/acarteron/mtg/server/internal/enginepb"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"google.golang.org/protobuf/proto"
)

// everyName knows all the cards but one.
type everyName struct{ but string }

func (n everyName) ByName(_ context.Context, name, _ string) (cards.Resolved, error) {
	if name == n.but || n.but == "*" {
		return cards.Resolved{}, cards.ErrNotFound
	}
	return cards.Resolved{Card: cards.Card{Name: name, OracleID: "o-" + name}}, nil
}

// fakeEngine starts any game and remembers how.
type fakeEngine struct{ setup *enginepb.Setup }

func (f *fakeEngine) Do(_ context.Context, r *enginepb.Request) (*enginepb.Response, error) {
	if s := r.GetSetup(); s != nil {
		f.setup = s
	}
	return &enginepb.Response{State: []byte("start"), Views: []*pb.View{{}, {}, {}, {}}}, nil
}

type fakeHorde struct{ err error }

func (f fakeHorde) Think(context.Context, *enginepb.Think) (*enginepb.Thought, error) {
	return &enginepb.Thought{}, f.err
}

func hordeService(e *fakeEngine, horde Thinker, names Names, first fakeReleases) (*Service, *fakeStore) {
	store := &fakeStore{}
	v := view("casual", decks.Entry{ScryfallID: "a", Quantity: 60, Board: decks.Main})
	return &Service{Store: store, Engine: e, Decks: fakeDecks{v}, Releases: first, Now: time.Now, Horde: horde, Names: names}, store
}

func TestCreateHorde_AloneStartsAtOnce(t *testing.T) {
	e := &fakeEngine{}
	s, store := hordeService(e, fakeHorde{}, everyName{}, nil)
	if _, err := s.Create(context.Background(), "u", "key-12345", New{Name: "Ann", DeckID: "d", Profile: Current, Mode: Horde}); err != nil {
		t.Fatal(err)
	}
	g := store.created
	if g.Status != Active || g.Size != 1 || len(g.Players) != 2 || g.SeatOf(hordeID) != 2 || string(g.Start) != "start" {
		t.Errorf("%+v", g)
	}
	seat := e.setup.Seats[1]
	total := uint32(0)
	for _, p := range seat.Piles {
		total += p.Count
	}
	if !seat.Automatic || total != 30 {
		t.Errorf("%d cards, automatic: %v", total, seat.Automatic)
	}
}

func TestCreateHorde_Refusals(t *testing.T) {
	down := errors.New("down")
	for name, tc := range map[string]struct {
		n     New
		horde Thinker
		names Names
		want  error
	}{
		"too many":        {New{Mode: Horde, Players: 4}, fakeHorde{}, everyName{}, ErrInvalid},
		"nobody":          {New{Mode: Horde, Players: -1}, fakeHorde{}, everyName{}, ErrInvalid},
		"other mode":      {New{Mode: "chess"}, fakeHorde{}, everyName{}, ErrInvalid},
		"sandbox of 3":    {New{Players: 3}, fakeHorde{}, everyName{}, ErrInvalid},
		"no horde here":   {New{Mode: Horde}, nil, everyName{}, ErrEngine},
		"horde is down":   {New{Mode: Horde}, fakeHorde{down}, everyName{}, down},
		"empty catalogue": {New{Mode: Horde}, fakeHorde{}, everyName{"*"}, ErrInvalid},
	} {
		tc.n.Name, tc.n.DeckID, tc.n.Profile = "Ann", "d", Current
		s, _ := hordeService(&fakeEngine{}, tc.horde, tc.names, nil)
		if _, err := s.Create(context.Background(), "u", "key-12345", tc.n); !errors.Is(err, tc.want) {
			t.Errorf("%s: %v", name, err)
		}
	}
}

func TestHorde_OnlyHasCardsOfTheRulesVersion(t *testing.T) {
	first := fakeReleases{"o-Scathe Zombies": "1993-08-05", "o-Bad Moon": "1993-08-05", "o-Grave Titan": "2010-07-16"}
	s, _ := hordeService(&fakeEngine{}, fakeHorde{}, everyName{but: "Bad Moon"}, first)
	rules, _ := profile("9ed")
	for players, want := range map[int]uint32{1: 30, 2: 45, 3: 60} {
		p, err := s.horde(context.Background(), players, rules)
		if err != nil {
			t.Fatal(err)
		}
		var seat enginepb.Seat
		if err := proto.Unmarshal(p.Deck, &seat); err != nil {
			t.Fatal(err)
		}
		total := uint32(0)
		for _, pile := range seat.Piles {
			total += pile.Count
		}
		if total != want || slices.ContainsFunc(seat.Piles, func(p *enginepb.Pile) bool { return p.Card.Name != "Scathe Zombies" }) {
			t.Errorf("%d players: %d cards, %v", players, total, &seat)
		}
	}
}
