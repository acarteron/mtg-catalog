package cards_test

import (
	"context"
	"errors"
	"reflect"
	"slices"
	"testing"

	"github.com/acarteron/mtg/server/internal/cards"
)

// library is a shelf that also knows the whole names.
type library struct{ shelf }

func (l library) CardsNamed(_ context.Context, folded string) ([]cards.NameEntry, error) {
	var n cards.Names
	for _, c := range l.shelf {
		n.Add(c)
	}
	return slices.DeleteFunc(n.Entries(), func(e cards.NameEntry) bool { return !slices.Contains(e.Whole, folded) }), nil
}

func card(id, oracle, set, number, lang, date, name, printed string) cards.Card {
	return cards.Card{ScryfallID: id, OracleID: oracle, Set: set, CollectorNumber: number, Lang: lang,
		ReleasedAt: date, Name: name, PrintedName: printed, Layout: "normal", Finishes: []string{"nonfoil"}}
}

var recognized = cards.Catalog{Reader: library{shelf{
	card("bolt-en", "bolt", "2x2", "117", "en", "2022-07-08", "Lightning Bolt", ""),
	card("bolt-fr", "bolt", "2x2", "117", "fr", "2022-07-08", "Lightning Bolt", "Foudre"),
	card("bolt-m10-fr", "bolt", "m10", "146", "fr", "2009-07-17", "Lightning Bolt", "Foudre"),
	card("bolt-m10-en", "bolt", "m10", "146", "en", "2009-07-17", "Lightning Bolt", ""),
	card("bolt-4ed-fr", "bolt", "4ed", "208", "fr", "1995-04-01", "Lightning Bolt", "Foudre"),
	card("other-m10", "other", "m10", "117", "en", "2009-07-17", "Other Card", ""),
	card("elk-en", "elk", "mh3", "12", "en", "2024-06-14", "Elk of the Woods", ""),
	card("elk-token", "elk-token", "tmh3", "12", "en", "2024-06-14", "Elk", ""),
	card("shivan", "shivan", "4ed", "220", "en", "1995-04-01", "Shivan Dragon", ""),
	card("forest-fr", "forest", "mh3", "318", "fr", "2024-06-14", "Forest", "Forêt"),
	card("elves-fr", "elves", "mh3", "319", "fr", "2024-06-14", "Elves of the Forest", "Elfes de la forêt"),
	card("ice", "ice", "dmr", "215", "en", "2023-01-13", "Fire // Ice", ""),
}}}

// lines gives the text read on a card, from top to bottom.
func lines(texts ...string) []cards.Line {
	out := make([]cards.Line, len(texts))
	for i, t := range texts {
		out[i] = cards.Line{Text: t, Top: float64(i * 40)}
	}
	return out
}

func TestRecognize(t *testing.T) {
	for name, tc := range map[string]struct {
		lines []cards.Line
		hint  string
		ids   []string
		by    cards.Match
	}{
		"recent card":                     {lines("Foudre", "Éphémère", "La Foudre inflige 3 blessures", "117/331 U", "2X2 • FR CHRISTOPHER MOELLER"), "", []string{"bolt-fr"}, cards.ByNumberAndName},
		"since 2023, rarity first":        {lines("Elk of the Woods", "C 0012", "MH3 • EN Someone"), "", []string{"elk-en"}, cards.ByNumberAndName},
		"foil star":                       {lines("Foudre", "117/331 U", "2X2★FR MOELLER"), "", []string{"bolt-fr"}, cards.ByNumberAndName},
		"dot lost":                        {lines("Foudre", "117/331 U", "2X2 FR MOELLER"), "", []string{"bolt-fr"}, cards.ByNumberAndName},
		"number and set on one line":      {lines("Foudre", "117/331 U 2X2 • FR MOELLER"), "", []string{"bolt-fr"}, cards.ByNumberAndName},
		"letters read for digits":         {lines("Foudre", "l17/33I U", "ZX2 • FR"), "", []string{"bolt-fr"}, cards.ByNumberAndName},
		"digit read for a letter":         {lines("Foudre", "146/249 C", "MIO • FR"), "", []string{"bolt-m10-fr"}, cards.ByNumberAndName},
		"name slightly misread":           {lines("Lightnlng Bolt", "117/331 U", "2X2 • EN"), "", []string{"bolt-en"}, cards.ByNumberAndName},
		"mana cost read after the name":   {lines("Foudre @", "117/331 U", "2X2 • FR"), "", []string{"bolt-fr"}, cards.ByNumberAndName},
		"name unreadable":                 {lines("xx", "117/331 U", "2X2 • FR"), "", []string{"bolt-fr"}, cards.ByNumber},
		"language not in the catalogue":   {lines("Blitzschlag", "117/331 U", "2X2 • DE"), "", []string{"bolt-en"}, cards.ByNumber},
		"language stuck to the artist":    {lines("Foudre", "117/331U", "2X2 FRCHRISToPHER MoELER"), "", []string{"bolt-fr"}, cards.ByNumberAndName},
		"rarity stuck to the number":      {lines("Elk of the Woods", "C0012", "MH3 • ENSOMEONE"), "", []string{"elk-en"}, cards.ByNumberAndName},
		"zero read as a letter":           {lines("Elk of the Woods", "CO012", "MH3•EN"), "", []string{"elk-en"}, cards.ByNumberAndName},
		"all stuck together":              {lines("Elk of the Woods", "c 0012", "MH3ENSOMEONE"), "", []string{"elk-en"}, cards.ByNumberAndName},
		"set misread, number unread":      {lines("Foudre", "MIO.FR~G SooNE"), "", []string{"bolt-m10-fr", "bolt-fr", "bolt-4ed-fr"}, cards.ByName},
		"token":                           {lines("Elk", "T 0012", "MH3 • EN"), "", []string{"elk-token"}, cards.ByNumberAndName},
		"split card, one half read":       {lines("Ice", "215/261 U", "DMR • EN"), "", []string{"ice"}, cards.ByNumberAndName},
		"number without set code":         {lines("Foudre", "TM & © 1993-2009 Wizards of the Coast LLC 146/249"), "", []string{"bolt-m10-fr"}, cards.ByName},
		"no number, year first":           {lines("Foudre", "© 1995 Wizards of the Coast"), "", []string{"bolt-4ed-fr", "bolt-fr", "bolt-m10-fr"}, cards.ByName},
		"name only, language of the name": {lines("Lightning Bolt"), "fr", []string{"bolt-en", "bolt-m10-en", "bolt-4ed-fr"}, cards.ByName},
		"the name beats a wrong number":   {lines("Foudre", "117/249 U", "M10 • FR"), "", []string{"bolt-fr", "bolt-m10-fr", "bolt-4ed-fr"}, cards.ByName},
		"part of a name is not a name":    {lines("Dragon"), "", nil, cards.NoMatch},
		"power is not a number":           {lines("xx", "3/3", "2X2 • EN"), "", nil, cards.NoMatch},
		"whole name in another language":  {lines("Forêt"), "", []string{"forest-fr"}, cards.ByName},
		"nothing useful":                  {lines("", "???"), "", nil, cards.NoMatch},
	} {
		t.Run(name, func(t *testing.T) {
			got, err := recognized.Recognize(context.Background(), tc.lines, tc.hint)
			if err != nil {
				t.Fatal(err)
			}
			var ids []string
			for _, r := range got.Candidates {
				ids = append(ids, r.Card.ScryfallID)
			}
			if !reflect.DeepEqual(ids, tc.ids) || got.By != tc.by {
				t.Fatalf("got %v by %q, want %v by %q (read %+v)", ids, got.By, tc.ids, tc.by, got.Read)
			}
		})
	}
}

func TestRecognize_OrderOfLinesDoesNotMatter(t *testing.T) {
	in := lines("Foudre", "Éphémère", "117/331 U", "2X2 • FR")
	slices.Reverse(in)
	got, err := recognized.Recognize(context.Background(), in, "")
	if err != nil || got.By != cards.ByNumberAndName {
		t.Fatalf("got %+v, %v", got, err)
	}
}

func TestRecognize_SaysWhatItRead(t *testing.T) {
	got, err := recognized.Recognize(context.Background(), lines("???", "0999 R", "ABC • JP"), "")
	if err != nil {
		t.Fatal(err)
	}
	if want := (cards.Read{Set: "abc", Number: "0999", Lang: "ja"}); got.Read != want || got.By != cards.NoMatch {
		t.Fatalf("got %+v", got)
	}
}

func TestRecognize_RefusesABadHint(t *testing.T) {
	if _, err := recognized.Recognize(context.Background(), lines("Foudre"), "french"); !errors.Is(err, cards.ErrInvalid) {
		t.Fatalf("got %v", err)
	}
}
