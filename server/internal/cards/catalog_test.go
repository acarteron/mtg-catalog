package cards_test

import (
	"context"
	"errors"
	"reflect"
	"slices"
	"testing"

	"github.com/acarteron/mtg/server/internal/cards"
)

type shelf []cards.Card

func (s shelf) Printings(_ context.Context, set string, numbers []string) ([]cards.Card, error) {
	var out []cards.Card
	for _, c := range s {
		if c.Set == set && slices.Contains(numbers, c.CollectorNumber) {
			out = append(out, c)
		}
	}
	return out, nil
}
func (s shelf) CardsByID(_ context.Context, ids []string) ([]cards.Card, error) {
	return s.where(func(c cards.Card) bool { return slices.Contains(ids, c.ScryfallID) }), nil
}
func (s shelf) CardsByOracle(_ context.Context, id string) ([]cards.Card, error) {
	return s.where(func(c cards.Card) bool { return c.OracleID == id }), nil
}
func (s shelf) EnglishPrintings(_ context.Context, keys []cards.PrintKey) ([]cards.Card, error) {
	return s.where(func(c cards.Card) bool { return c.Lang == "en" && slices.Contains(keys, c.Key()) }), nil
}
func (s shelf) where(ok func(cards.Card) bool) []cards.Card {
	return slices.DeleteFunc(slices.Clone(s), func(c cards.Card) bool { return !ok(c) })
}
func (shelf) CardsNamed(context.Context, string) ([]cards.NameEntry, error)       { return nil, nil }
func (shelf) SearchNames(context.Context, string, int) ([]cards.NameEntry, error) { return nil, nil }

func printing(id, number, lang string, eur, foil *int64) cards.Card {
	return cards.Card{
		ScryfallID: id, Set: "2x2", CollectorNumber: number, Lang: lang,
		Finishes: []string{"nonfoil", "foil", "etched"}, Prices: cards.Prices{EUR: eur, EURFoil: foil},
	}
}

func TestResolve_LanguageThenEnglishThenAny(t *testing.T) {
	c := cards.Catalog{Reader: shelf{
		printing("en", "117", "en", nil, nil), printing("fr", "117", "fr", nil, nil),
		printing("ja", "200", "ja", nil, nil), printing("ko", "200", "ko", nil, nil),
	}}
	for _, tc := range []struct {
		set, number, lang, id string
		fallback              bool
	}{
		{"2X2", "117", "FR", "fr", false},
		{"2x2", "117", "", "en", false},
		{"2x2", "0117", "fr", "fr", false},
		{"2x2", "117", "de", "en", true},
		{"2x2", "200", "fr", "ja", true},
	} {
		r, err := c.Resolve(context.Background(), tc.set, tc.number, tc.lang)
		if err != nil || r.Card.ScryfallID != tc.id || r.LangFallback != tc.fallback {
			t.Errorf("%+v: got %s, %v, %v", tc, r.Card.ScryfallID, r.LangFallback, err)
		}
	}
}

func TestResolve_ExactNumberWinsOverItsVariants(t *testing.T) {
	c := cards.Catalog{Reader: shelf{printing("lower", "12a", "en", nil, nil), printing("upper", "12A", "en", nil, nil)}}
	r, err := c.Resolve(context.Background(), "2x2", "12A", "en")
	if err != nil || r.Card.ScryfallID != "upper" {
		t.Fatalf("got %s, %v", r.Card.ScryfallID, err)
	}
}

func TestResolve_Errors(t *testing.T) {
	c := cards.Catalog{Reader: shelf{}}
	if _, err := c.Resolve(context.Background(), "2x2", "1", ""); !errors.Is(err, cards.ErrNotFound) {
		t.Errorf("got %v", err)
	}
	for _, in := range [][3]string{{"", "1", ""}, {"2x2", " ", ""}, {"2x2", "1", "french"}} {
		if _, err := c.Resolve(context.Background(), in[0], in[1], in[2]); !errors.Is(err, cards.ErrInvalid) {
			t.Errorf("%q: got %v", in, err)
		}
	}
}

func TestResolve_Prices_OwnThenEnglishThenNone(t *testing.T) {
	c := cards.Catalog{Reader: shelf{
		printing("en", "1", "en", cents(100), cents(300)),
		printing("fr", "1", "fr", nil, cents(250)),
	}}
	r, err := c.Resolve(context.Background(), "2x2", "1", "fr")
	if err != nil {
		t.Fatal(err)
	}
	want := []cards.Price{
		{Finish: "nonfoil", EUR: cents(100), Estimated: true},
		{Finish: "foil", EUR: cents(250)},
		{Finish: "etched"},
	}
	if !reflect.DeepEqual(r.Prices, want) {
		t.Fatalf("got %+v", r.Prices)
	}
}

func TestFold(t *testing.T) {
	for in, want := range map[string]string{
		"Jace, the Mind Sculptor": "jace the mind sculptor",
		"Éclair de l'Æther ":      "eclair de laether",
		"Urza\u2019s  Saga":       "urzas saga",
		"Fire // Ice":             "fire ice",
		"稲妻":                      "稲妻",
		"?!":                      "",
	} {
		if got := cards.Fold(in); got != want {
			t.Errorf("%q: got %q want %q", in, got, want)
		}
	}
}

func TestSearch_NeedsTwoCharacters(t *testing.T) {
	c := cards.Catalog{Reader: shelf{}}
	for _, q := range []string{"", "a", " a, "} {
		if _, err := c.Search(context.Background(), q, 10); !errors.Is(err, cards.ErrInvalid) {
			t.Errorf("%q: got %v", q, err)
		}
	}
	// Two characters are a whole name in Japanese.
	if _, err := c.Search(context.Background(), "稲妻", 10); err != nil {
		t.Error(err)
	}
}

func TestNames_OneEntryPerCard_RecentEnglishPaperPrinting(t *testing.T) {
	rank := 5
	base := cards.Card{OracleID: "o", Name: "Lightning Bolt", Layout: "normal", Rank: &rank}
	with := func(id, lang, date, printed string, digital bool) cards.Card {
		c := base
		c.ScryfallID, c.Lang, c.ReleasedAt, c.PrintedName, c.Digital = id, lang, date, printed, digital
		return c
	}
	var n cards.Names
	n.Add(with("old", "en", "1993-08-05", "", false))
	n.Add(with("fr", "fr", "2025-01-01", "Foudre", false))
	n.Add(with("new", "en", "2022-07-08", "", false))
	n.Add(with("arena", "en", "2026-01-01", "", true))
	for _, layout := range []string{"token", "double_faced_token", "emblem", "art_series", "front_card"} {
		n.Add(cards.Card{OracleID: layout, Name: "Lightning Bolt", Lang: "en", Layout: layout})
	}

	got := n.Entries()
	if len(got) != 1 {
		t.Fatalf("got %+v", got)
	}
	want := []string{"bolt", "foudre", "lightning bolt"}
	if got[0].ScryfallID != "new" || got[0].Rank != 5 || !reflect.DeepEqual(got[0].Terms, want) {
		t.Fatalf("got %+v", got[0])
	}
}

func TestByIDs_EstimatesFromEnglish(t *testing.T) {
	c := cards.Catalog{Reader: shelf{
		printing("en", "1", "en", cents(100), nil), printing("fr", "1", "fr", nil, nil), printing("ja", "2", "ja", nil, nil),
	}}
	got, err := c.ByIDs(context.Background(), []string{"en", "fr", "ja", "gone"})
	if err != nil || len(got) != 3 {
		t.Fatalf("got %+v, %v", got, err)
	}
	if p := got["fr"].Price("nonfoil"); *p.EUR != 100 || !p.Estimated {
		t.Errorf("fr: %+v", p)
	}
	if p := got["en"].Price("nonfoil"); *p.EUR != 100 || p.Estimated {
		t.Errorf("en: %+v", p)
	}
	if p := got["ja"].Price("nonfoil"); p.EUR != nil || p.Estimated || p.Finish != "nonfoil" {
		t.Errorf("ja: %+v", p)
	}
}

func TestPrintings_OnePerEditionRecentFirstPaperOnly(t *testing.T) {
	with := func(id, number, lang, date string, digital bool) cards.Card {
		c := printing(id, number, lang, nil, nil)
		c.OracleID, c.ReleasedAt, c.Digital = "o", date, digital
		return c
	}
	c := cards.Catalog{Reader: shelf{
		with("old-en", "1", "en", "2000-01-01", false), with("old-fr", "1", "fr", "2000-01-01", false),
		with("new-en", "2", "en", "2020-01-01", false), with("arena", "3", "en", "2025-01-01", true),
	}}
	got, err := c.Printings(context.Background(), "o", "fr")
	if err != nil {
		t.Fatal(err)
	}
	var ids []string
	for _, r := range got {
		ids = append(ids, r.Card.ScryfallID)
	}
	if !reflect.DeepEqual(ids, []string{"new-en", "old-fr"}) {
		t.Fatalf("got %v", ids)
	}
	if _, err := c.Printings(context.Background(), "nothing", "fr"); !errors.Is(err, cards.ErrNotFound) {
		t.Errorf("unknown card: %v", err)
	}
}

func TestByName_WholeNamesInAnyLanguage(t *testing.T) {
	c := cards.Catalog{Reader: library{shelf{
		card("dragon", "shivan", "4ed", "220", "en", "1995-04-01", "Shivan Dragon", ""),
		card("bolt-old", "bolt", "m10", "146", "en", "2009-07-17", "Lightning Bolt", ""),
		card("bolt-new", "bolt", "2x2", "117", "en", "2022-07-08", "Lightning Bolt", ""),
		card("bolt-fr", "bolt", "m10", "146", "fr", "2009-07-17", "Lightning Bolt", "Foudre"),
		card("ice", "ice", "dmr", "215", "en", "2023-01-13", "Fire // Ice", ""),
	}}}
	for _, tc := range []struct{ name, lang, id string }{
		{"lightning bolt", "", "bolt-new"}, {"Lightning Bolt", "fr", "bolt-fr"}, {"Foudre", "", "bolt-new"}, {"FOUDRE", "fr", "bolt-fr"},
		{"Fire // Ice", "", "ice"}, {"Fire", "", "ice"}, {"Dragon", "", ""}, {"Lightning Bolt again", "", ""}, {"", "", ""},
	} {
		r, err := c.ByName(context.Background(), tc.name, tc.lang)
		if r.Card.ScryfallID != tc.id || (tc.id == "") != errors.Is(err, cards.ErrNotFound) {
			t.Errorf("%q %q: got %q, %v", tc.name, tc.lang, r.Card.ScryfallID, err)
		}
	}
}
