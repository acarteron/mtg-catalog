package games

import (
	"context"
	"errors"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/decks"
	"github.com/acarteron/mtg/server/internal/enginepb"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"google.golang.org/protobuf/proto"
)

func TestProfiles_AreInOrderAndDistinct(t *testing.T) {
	seen := map[string]bool{}
	for i, p := range Profiles {
		if seen[p.ID] || p.Mulligan == 0 || (p.Released == "") != (i == 0) {
			t.Errorf("%+v", p)
		}
		seen[p.ID] = true
		if i > 1 && p.Released >= Profiles[i-1].Released {
			t.Errorf("%s is not older than %s", p.ID, Profiles[i-1].ID)
		}
	}
}

type fakeDecks struct{ view decks.View }

func (f fakeDecks) Get(_ context.Context, _, id string) (decks.View, error) {
	if id != "d" {
		return decks.View{}, decks.ErrNotFound
	}
	return f.view, nil
}

type fakeReleases map[string]string

func (f fakeReleases) FirstReleases(context.Context, []string) (map[string]string, error) {
	return f, nil
}

type fakeStore struct {
	Store
	created Game
}

func (f *fakeStore) Create(_ context.Context, g Game, _ string) (Game, error) {
	f.created = g
	return g, nil
}

func view(format string, entries ...decks.Entry) decks.View {
	v := decks.View{Deck: decks.Deck{Content: decks.Content{Name: "Deck", Format: format, Entries: entries}}, Cards: map[string]cards.Resolved{}}
	for _, e := range entries {
		if e.ScryfallID != "gone" {
			v.Cards[e.ScryfallID] = cards.Resolved{Card: cards.Card{ScryfallID: e.ScryfallID, OracleID: "o-" + e.ScryfallID, Name: strings.ToUpper(e.ScryfallID)}}
		}
	}
	return v
}

func TestCreate_ChecksTheCardPool(t *testing.T) {
	main := func(id string) decks.Entry { return decks.Entry{ScryfallID: id, Quantity: 4, Board: decks.Main} }
	// The 9th edition came out on 2005-07-29.
	released := fakeReleases{"o-old": "1993-08-05", "o-same": "2005-07-29", "o-after": "2005-07-30", "o-new": "2024-01-01"}
	for _, tc := range []struct {
		name, profile string
		entries       []decks.Entry
		refused       []string
	}{
		{"old, or reprinted since", "9ed", []decks.Entry{main("old")}, nil},
		{"out the same day", "9ed", []decks.Entry{main("same")}, nil},
		{"too recent, named", "9ed", []decks.Entry{main("new"), main("old"), main("after")}, []string{"AFTER", "NEW"}},
		{"in the sideboard too", "9ed", []decks.Entry{main("old"), {ScryfallID: "new", Quantity: 1, Board: decks.Side}}, []string{"NEW"}},
		{"not among the ideas", "9ed", []decks.Entry{main("old"), {ScryfallID: "new", Quantity: 1, Board: decks.Maybe}}, nil},
		{"never printed on paper", "9ed", []decks.Entry{main("digital")}, []string{"DIGITAL"}},
		{"no limit today", Current, []decks.Entry{main("new"), main("digital")}, nil},
	} {
		s := Service{Store: &fakeStore{}, Decks: fakeDecks{view("modern", tc.entries...)}, Releases: released, Now: time.Now}
		_, err := s.Create(context.Background(), "u", "key-12345", New{Name: "Ann", DeckID: "d", Profile: tc.profile})
		var no NotAllowedError
		errors.As(err, &no)
		if !slices.Equal(no.Cards, tc.refused) || (tc.refused == nil && err != nil) {
			t.Errorf("%s: %v", tc.name, err)
		}
	}
}

func TestCreate_UsesTheLatestRulesByDefault(t *testing.T) {
	store := &fakeStore{}
	s := Service{Store: store, Decks: fakeDecks{view("modern", decks.Entry{ScryfallID: "a", Quantity: 60, Board: decks.Main})}, Now: time.Now}
	_, err := s.Create(context.Background(), "u", "key-12345", New{Name: "Ann", DeckID: "d"})
	if err != nil || store.created.Profile != Current || Profiles[0].ID != Current {
		t.Errorf("%q, %v", store.created.Profile, err)
	}
}

func TestCreate_FreezesTheDeck(t *testing.T) {
	store := &fakeStore{}
	v := view("commander", decks.Entry{ScryfallID: "chief", Quantity: 1, Board: decks.Commander}, decks.Entry{ScryfallID: "land", Quantity: 99, Board: decks.Main},
		decks.Entry{ScryfallID: "idea", Quantity: 1, Board: decks.Maybe}, decks.Entry{ScryfallID: "side", Quantity: 2, Board: decks.Side})
	s := Service{Store: store, Decks: fakeDecks{v}, Now: time.Now}
	if _, err := s.Create(context.Background(), "u", "key-12345", New{Name: " Ann ", DeckID: "d", Profile: Current}); err != nil {
		t.Fatal(err)
	}
	g := store.created
	var seat enginepb.Seat
	if err := proto.Unmarshal(g.Players[0].Deck, &seat); err != nil {
		t.Fatal(err)
	}
	if g.Life != 40 || g.Players[0].Name != "Ann" || len(g.Code) != codeLength || g.Status != Waiting || len(seat.Piles) != 3 {
		t.Errorf("%+v %v", g, &seat)
	}
	if p := seat.Piles[0]; p.Zone != pb.Zone_ZONE_COMMAND || p.Count != 1 || p.Card.Name != "CHIEF" {
		t.Errorf("%v", p)
	}
}

func TestCreate_RefusesBadRequests(t *testing.T) {
	ok := view("modern", decks.Entry{ScryfallID: "a", Quantity: 60, Board: decks.Main})
	try := func(v decks.View, key, name, deck, profile string) error {
		s := Service{Store: &fakeStore{}, Decks: fakeDecks{v}, Now: time.Now}
		_, err := s.Create(context.Background(), "u", key, New{Name: name, DeckID: deck, Profile: profile})
		return err
	}
	for name, err := range map[string]error{
		"key": try(ok, "short", "Ann", "d", Current), "no name": try(ok, "key-12345", " ", "d", Current),
		"long name": try(ok, "key-12345", strings.Repeat("a", 31), "d", Current), "profile": try(ok, "key-12345", "Ann", "d", "x"),
		"empty deck": try(view("modern"), "key-12345", "Ann", "d", Current),
		"gone card":  try(view("modern", decks.Entry{ScryfallID: "gone", Quantity: 1, Board: decks.Main}), "key-12345", "Ann", "d", Current),
		"huge deck":  try(view("casual", decks.Entry{ScryfallID: "a", Quantity: 1001, Board: decks.Main}), "key-12345", "Ann", "d", Current),
	} {
		if !errors.Is(err, ErrInvalid) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if err := try(ok, "key-12345", "Ann", "other", Current); !errors.Is(err, decks.ErrNotFound) {
		t.Errorf("deck of nobody: %v", err)
	}
}

func TestCardOf_ReadsBothFaces(t *testing.T) {
	face := func(name, image string) cards.Face {
		return cards.Face{Name: name + " en", PrintedName: name, ManaCost: "{U}", Images: &cards.Images{Normal: image}}
	}
	c := cardOf(cards.Card{Name: "A en // B en", Faces: []cards.Face{face("A", "a.jpg"), face("B", "b.jpg")}})
	if c.Name != "A" || c.Image != "a.jpg" || c.BackImage != "b.jpg" || c.ManaCost != "{U}" {
		t.Errorf("%v", c)
	}
	c = cardOf(cards.Card{Name: "Bolt", PrintedName: "Foudre", TypeLine: "Instant", PrintedType: "Éphémère", Images: &cards.Images{Normal: "f.jpg"}})
	if c.Name != "Foudre" || c.TypeLine != "Éphémère" || c.Image != "f.jpg" || c.BackImage != "" {
		t.Errorf("%v", c)
	}
}
