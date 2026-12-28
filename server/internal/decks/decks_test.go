package decks_test

import (
	"context"
	"errors"
	"reflect"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/decks"
)

type shelf map[string]cards.Card

func (s shelf) ByIDs(_ context.Context, ids []string) (map[string]cards.Resolved, error) {
	out := map[string]cards.Resolved{}
	for _, id := range ids {
		if c, ok := s[id]; ok {
			out[id] = cards.Resolved{Card: c, Prices: cards.PricesOf(c, nil)}
		}
	}
	return out, nil
}
func (s shelf) Resolve(_ context.Context, set, number, _ string) (cards.Resolved, error) {
	for _, c := range s {
		if c.Set == strings.ToLower(set) && c.CollectorNumber == number {
			return cards.Resolved{Card: c}, nil
		}
	}
	return cards.Resolved{}, cards.ErrNotFound
}
func (s shelf) ByName(_ context.Context, name, _ string) (cards.Resolved, error) {
	for _, id := range []string{"bolt", "delver", "forest"} {
		if c := s[id]; cards.Fold(c.Name) == cards.Fold(name) || cards.Fold(strings.Split(c.Name, " // ")[0]) == cards.Fold(name) {
			return cards.Resolved{Card: c}, nil
		}
	}
	return cards.Resolved{}, cards.ErrNotFound
}

func cents(n int64) *int64 { return &n }

func everywhere(status string) map[string]string {
	return map[string]string{"modern": status, "vintage": status, "commander": status}
}

var library = shelf{
	"bolt": {ScryfallID: "bolt", OracleID: "bolt", Name: "Lightning Bolt", Set: "2x2", CollectorNumber: "117", TypeLine: "Instant", ManaValue: 1,
		Colors: []string{"R"}, ColorIdentity: []string{"R"}, Legalities: everywhere("legal"), Finishes: []string{"nonfoil", "foil"}, Prices: cards.Prices{EUR: cents(100), EURFoil: cents(500)}},
	"bolt-m10": {ScryfallID: "bolt-m10", OracleID: "bolt", Name: "Lightning Bolt", Set: "m10", CollectorNumber: "146", TypeLine: "Instant", ManaValue: 1,
		Colors: []string{"R"}, ColorIdentity: []string{"R"}, Legalities: everywhere("legal"), Finishes: []string{"foil"}, Prices: cards.Prices{EURFoil: cents(200)}},
	"forest": {ScryfallID: "forest", OracleID: "forest", Name: "Forest", Set: "mh3", CollectorNumber: "318", TypeLine: "Basic Land — Forest",
		ColorIdentity: []string{"G"}, Legalities: everywhere("legal"), Finishes: []string{"nonfoil"}},
	"rats": {ScryfallID: "rats", OracleID: "rats", Name: "Relentless Rats", TypeLine: "Creature — Rat", ManaValue: 3, Colors: []string{"B"}, ColorIdentity: []string{"B"},
		OracleText: "A deck can have any number of cards named Relentless Rats.", Legalities: everywhere("legal")},
	"dwarves": {ScryfallID: "dwarves", OracleID: "dwarves", Name: "Seven Dwarves", TypeLine: "Creature — Dwarf", ManaValue: 3, Colors: []string{"R"}, ColorIdentity: []string{"R"},
		OracleText: "A deck can have up to seven cards named Seven Dwarves.", Legalities: everywhere("legal")},
	"lotus": {ScryfallID: "lotus", OracleID: "lotus", Name: "Black Lotus", TypeLine: "Artifact", Legalities: map[string]string{"vintage": "restricted", "commander": "banned"}},
	"krenko": {ScryfallID: "krenko", OracleID: "krenko", Name: "Krenko, Mob Boss", TypeLine: "Legendary Creature — Goblin Warrior", ManaValue: 4,
		Colors: []string{"R"}, ColorIdentity: []string{"R"}, Legalities: everywhere("legal")},
	"rograkh": {ScryfallID: "rograkh", OracleID: "rograkh", Name: "Rograkh", TypeLine: "Legendary Creature — Kobold", ColorIdentity: []string{"R"}, Keywords: []string{"Partner"}, Legalities: everywhere("legal")},
	"tymna":   {ScryfallID: "tymna", OracleID: "tymna", Name: "Tymna", TypeLine: "Legendary Creature — Human", ColorIdentity: []string{"B", "W"}, Keywords: []string{"Partner"}, Legalities: everywhere("legal")},
	"delver": {ScryfallID: "delver", OracleID: "delver", Name: "Delver of Secrets // Insectile Aberration", Set: "isd", CollectorNumber: "51", Layout: "transform", ManaValue: 1,
		TypeLine: "Creature — Human Wizard // Creature — Human Insect", ColorIdentity: []string{"U"}, Legalities: everywhere("legal"),
		Faces: []cards.Face{{Name: "Delver of Secrets", Colors: []string{"U"}}, {Name: "Insectile Aberration", Colors: []string{"U"}}}},
}

func entry(id string, n int, board string) decks.Entry {
	return decks.Entry{ScryfallID: id, Quantity: n, Board: board}
}

func look(t *testing.T, format string, entries ...decks.Entry) decks.View {
	t.Helper()
	d := decks.Deck{Format: format, Entries: entries}
	v, err := decks.Service{Cards: library}.View(context.Background(), d)
	if err != nil {
		t.Fatal(err)
	}
	return v
}

func TestProblems(t *testing.T) {
	type P = decks.Problem
	for name, tc := range map[string]struct {
		format  string
		entries []decks.Entry
		want    []P
	}{
		"legal":              {"modern", []decks.Entry{entry("bolt", 4, "main"), entry("forest", 56, "main")}, nil},
		"too small":          {"modern", []decks.Entry{entry("forest", 59, "main")}, []P{{Code: "too_few_cards", Count: 59, Limit: 60}}},
		"maybe is not deck":  {"modern", []decks.Entry{entry("forest", 60, "main"), entry("bolt", 9, "maybe")}, nil},
		"sideboard":          {"modern", []decks.Entry{entry("forest", 60, "main"), entry("forest", 16, "side")}, []P{{Code: "sideboard_too_big", Count: 16, Limit: 15}}},
		"copies, all boards": {"modern", []decks.Entry{entry("forest", 60, "main"), entry("bolt", 3, "main"), entry("bolt-m10", 2, "side")}, []P{{Code: "too_many_copies", ScryfallID: "bolt", Count: 5, Limit: 4}}},
		"any number":         {"modern", []decks.Entry{entry("rats", 60, "main")}, nil},
		"up to seven":        {"modern", []decks.Entry{entry("forest", 60, "main"), entry("dwarves", 8, "main")}, []P{{Code: "too_many_copies", ScryfallID: "dwarves", Count: 8, Limit: 7}}},
		"restricted":         {"vintage", []decks.Entry{entry("forest", 60, "main"), entry("lotus", 2, "main")}, []P{{Code: "too_many_copies", ScryfallID: "lotus", Count: 2, Limit: 1}}},
		"not legal":          {"modern", []decks.Entry{entry("forest", 60, "main"), entry("lotus", 1, "main")}, []P{{Code: "not_legal", ScryfallID: "lotus"}}},
		"casual allows all":  {"casual", []decks.Entry{entry("lotus", 9, "main")}, nil},
		"withdrawn card":     {"casual", []decks.Entry{entry("gone", 1, "main")}, []P{{Code: "unknown_card", ScryfallID: "gone"}}},
		"no commander there": {"modern", []decks.Entry{entry("forest", 60, "main"), entry("krenko", 1, "commander")}, []P{{Code: "unexpected_commander"}}},

		"commander, too small":       {"commander", []decks.Entry{entry("krenko", 1, "commander"), entry("bolt", 1, "main"), entry("dwarves", 7, "main"), entry("rograkh", 1, "main")}, []P{{Code: "too_few_cards", Count: 10, Limit: 100}}},
		"commander, banned":          {"commander", []decks.Entry{entry("krenko", 1, "commander"), entry("lotus", 99, "main")}, []P{{Code: "too_many_copies", ScryfallID: "lotus", Count: 99, Limit: 1}, {Code: "banned", ScryfallID: "lotus"}}},
		"commander, missing":         {"commander", []decks.Entry{entry("forest", 100, "main")}, []P{{Code: "no_commander"}}},
		"commander, too many cards":  {"commander", []decks.Entry{entry("tymna", 1, "commander"), entry("rats", 100, "main")}, []P{{Code: "too_many_cards", Count: 101, Limit: 100}}},
		"commander, wrong colours":   {"commander", []decks.Entry{entry("krenko", 1, "commander"), entry("forest", 99, "main")}, []P{{Code: "outside_colors", ScryfallID: "forest"}}},
		"commander, not a commander": {"commander", []decks.Entry{entry("bolt", 1, "commander"), entry("rats", 99, "main")}, []P{{Code: "outside_colors", ScryfallID: "rats"}, {Code: "bad_commander", ScryfallID: "bolt"}}},
		"partners":                   {"commander", []decks.Entry{entry("rograkh", 1, "commander"), entry("tymna", 1, "commander"), entry("rats", 98, "main")}, nil},
		"not partners":               {"commander", []decks.Entry{entry("krenko", 1, "commander"), entry("tymna", 1, "commander"), entry("rats", 98, "main")}, []P{{Code: "too_many_commanders", Count: 2, Limit: 1}}},
	} {
		t.Run(name, func(t *testing.T) {
			got := look(t, tc.format, tc.entries...).Problems
			if len(got)+len(tc.want) > 0 && !reflect.DeepEqual(got, tc.want) {
				t.Fatalf("got %+v\nwant %+v", got, tc.want)
			}
		})
	}
}

func TestStats_MainAndCommanderOnly(t *testing.T) {
	got := look(t, "casual", entry("bolt", 3, "main"), entry("bolt-m10", 1, "main"), entry("forest", 20, "main"), entry("delver", 4, "main"),
		entry("krenko", 1, "commander"), entry("rats", 4, "side"), entry("gone", 2, "main")).Stats
	want := decks.Stats{
		Cards: 31, Curve: [8]int{1: 8, 4: 1},
		Types:  map[string]int{"instant": 4, "land": 20, "creature": 5},
		Colors: map[string]int{"R": 5, "U": 4},
		// The foil price when the printing is foil only.
		TotalEUR: 3*100 + 200, Unpriced: 27,
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("got  %+v\nwant %+v", got, want)
	}
}

type memory struct{ kept map[string]decks.Deck }

func (m *memory) Create(_ context.Context, d decks.Deck, key string) (decks.Deck, error) {
	d.ID = "id-" + key
	if old, ok := m.kept[d.ID]; ok {
		return old, nil
	}
	m.kept[d.ID] = d
	return d, nil
}
func (m *memory) Get(_ context.Context, user, id string) (decks.Deck, error) {
	if d, ok := m.kept[id]; ok && d.UserID == user {
		return d, nil
	}
	return decks.Deck{}, decks.ErrNotFound
}
func (m *memory) Replace(_ context.Context, d decks.Deck) (decks.Deck, error) {
	if m.kept[d.ID].Version != d.Version {
		return decks.Deck{}, decks.ErrChanged
	}
	d.Version++
	m.kept[d.ID] = d
	return d, nil
}
func (m *memory) Delete(context.Context, string, string) error       { return nil }
func (m *memory) List(context.Context, string) ([]decks.Deck, error) { return nil, nil }

func service() decks.Service {
	return decks.Service{Store: &memory{kept: map[string]decks.Deck{}}, Cards: library, Now: func() time.Time { return time.Unix(100, 0) }}
}

func TestCreate_ChecksAndMergesTheEntries(t *testing.T) {
	s, ctx := service(), context.Background()
	v, err := s.Create(ctx, "u", "key-12345", decks.Content{Name: "  Burn ", Format: "modern", Entries: []decks.Entry{
		entry("bolt", 2, "main"), entry("forest", 1, "main"), entry("bolt", 2, "main"), entry("bolt", 1, "side"),
	}})
	want := []decks.Entry{entry("bolt", 4, "main"), entry("forest", 1, "main"), entry("bolt", 1, "side")}
	if err != nil || v.Name != "Burn" || v.Version != 1 || !reflect.DeepEqual(v.Entries, want) {
		t.Fatalf("got %+v, %v", v.Deck, err)
	}
	for name, c := range map[string]decks.Content{
		"no name":       {Name: " ", Format: "modern"},
		"long name":     {Name: strings.Repeat("a", 101), Format: "modern"},
		"format":        {Name: "a", Format: "chess"},
		"board":         {Name: "a", Format: "modern", Entries: []decks.Entry{entry("bolt", 1, "hand")}},
		"quantity":      {Name: "a", Format: "modern", Entries: []decks.Entry{entry("bolt", 0, "main")}},
		"too many":      {Name: "a", Format: "modern", Entries: []decks.Entry{entry("bolt", 1000, "main")}},
		"too many rows": {Name: "a", Format: "modern", Entries: slices.Repeat([]decks.Entry{entry("bolt", 1, "main")}, 1001)},
	} {
		if _, err := s.Create(ctx, "u", "key-12345", c); !errors.Is(err, decks.ErrInvalid) {
			t.Errorf("%s: got %v", name, err)
		}
	}
	if _, err := s.Create(ctx, "u", "key-12345", decks.Content{Name: "a", Format: "modern", Entries: []decks.Entry{entry("gone", 1, "main")}}); !errors.Is(err, cards.ErrNotFound) {
		t.Errorf("unknown card: got %v", err)
	}
	if _, err := s.Create(ctx, "u", "short", decks.Content{Name: "a", Format: "modern"}); !errors.Is(err, decks.ErrInvalid) {
		t.Errorf("key: got %v", err)
	}
}

func TestUpdate_RefusesAnOldVersion_ButAcceptsTheSameChangeTwice(t *testing.T) {
	s, ctx := service(), context.Background()
	v, err := s.Create(ctx, "u", "key-12345", decks.Content{Name: "a", Format: "modern"})
	if err != nil {
		t.Fatal(err)
	}
	change := decks.Content{Name: "b", Format: "modern", Entries: []decks.Entry{entry("bolt", 4, "main")}}
	for range 2 { // The second time as after a lost answer.
		got, err := s.Update(ctx, "u", v.ID, 1, change)
		if err != nil || got.Version != 2 || got.Name != "b" {
			t.Fatalf("got %+v, %v", got.Deck, err)
		}
	}
	change.Name = "c"
	if _, err := s.Update(ctx, "u", v.ID, 1, change); !errors.Is(err, decks.ErrChanged) {
		t.Fatalf("got %v", err)
	}
	if _, err := s.Update(ctx, "other", v.ID, 2, change); !errors.Is(err, decks.ErrNotFound) {
		t.Fatalf("got %v", err)
	}
}

func TestUpdate_KeepsACardThatScryfallWithdrew(t *testing.T) {
	m := &memory{kept: map[string]decks.Deck{"d": {ID: "d", UserID: "u", Version: 1, Content: decks.Content{Entries: []decks.Entry{entry("gone", 1, "main")}}}}}
	s := decks.Service{Store: m, Cards: library, Now: time.Now}
	c := decks.Content{Name: "a", Format: "casual", Entries: []decks.Entry{entry("gone", 1, "main"), entry("bolt", 1, "main")}}
	if _, err := s.Update(context.Background(), "u", "d", 1, c); err != nil {
		t.Fatal(err)
	}
}
