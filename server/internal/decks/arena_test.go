package decks_test

import (
	"context"
	"reflect"
	"strings"
	"testing"

	"github.com/acarteron/mtg/server/internal/decks"
)

func TestImport(t *testing.T) {
	for name, tc := range map[string]struct {
		text    string
		want    []decks.Entry
		unknown []string
	}{
		"arena": {"Commander\n1 Krenko (2X2) 117\n\nDeck\n4 Lightning Bolt (M10) 146\n20 Forest\n\nSideboard\n2 Delver of Secrets (ISD) 51\n",
			[]decks.Entry{entry("bolt-m10", 4, "main"), entry("forest", 20, "main"), entry("delver", 2, "side")}, []string{"1 Krenko (2X2) 117"}},
		"names only, blank line before the sideboard": {"4 lightning bolt\r\n20x Forest\r\n\r\n2 Delver of Secrets // Insectile Aberration",
			[]decks.Entry{entry("bolt", 4, "main"), entry("forest", 20, "main"), entry("delver", 2, "side")}, nil},
		"french headings":                 {"Deck\n1 Forest\n\nRéserve\n1 Lightning Bolt\nCommandant\n1 Delver of Secrets", []decks.Entry{entry("forest", 1, "main"), entry("bolt", 1, "side"), entry("delver", 1, "commander")}, nil},
		"side marks, comments, foils":     {"// my deck\n# x\n4 Lightning Bolt *F*\nSB: 2 Forest", []decks.Entry{entry("bolt", 4, "main"), entry("forest", 2, "side")}, nil},
		"no quantity is one":              {"Forest", []decks.Entry{entry("forest", 1, "main")}, nil},
		"same card twice":                 {"2 Forest\n3 Forest", []decks.Entry{entry("forest", 5, "main")}, nil},
		"set unknown, found by name":      {"4 Lightning Bolt (XYZ) 1", []decks.Entry{entry("bolt", 4, "main")}, nil},
		"about section":                   {"About\nName Burn\n\nDeck\n1 Forest", []decks.Entry{entry("forest", 1, "main")}, nil},
		"unknown and impossible quantity": {"4 Nope\n0 Forest\n999999 Forest", nil, []string{"4 Nope", "0 Forest", "999999 Forest"}},
		"several blank lines":             {"1 Forest\n\n\n1 Lightning Bolt\n\n1 Delver of Secrets", []decks.Entry{entry("forest", 1, "main"), entry("bolt", 1, "side"), entry("delver", 1, "side")}, nil},
	} {
		t.Run(name, func(t *testing.T) {
			got, err := decks.Service{Cards: library}.Import(context.Background(), tc.text, "")
			if err != nil {
				t.Fatal(err)
			}
			var entries []decks.Entry
			for _, r := range got.Rows {
				entries = append(entries, r.Entry)
			}
			if !reflect.DeepEqual(entries, tc.want) || !reflect.DeepEqual(got.Unknown, tc.unknown) {
				t.Fatalf("got %+v, unknown %q", entries, got.Unknown)
			}
		})
	}
}

func TestImport_RefusesTooMuch(t *testing.T) {
	if _, err := (decks.Service{Cards: library}).Import(context.Background(), strings.Repeat("1 Forest\n", 1001), ""); err == nil {
		t.Fatal("no error")
	}
}

func TestExport_CanBeImportedBack(t *testing.T) {
	v := look(t, "casual", entry("bolt", 4, "main"), entry("delver", 2, "side"), entry("bolt-m10", 1, "commander"), entry("forest", 3, "maybe"), entry("gone", 1, "main"))
	want := "Commander\n1 Lightning Bolt (M10) 146\n\nDeck\n4 Lightning Bolt (2X2) 117\n\nSideboard\n2 Delver of Secrets (ISD) 51\n\nMaybeboard\n3 Forest (MH3) 318\n"
	if got := v.Arena(); got != want {
		t.Fatalf("got\n%s", got)
	}
	back, err := decks.Service{Cards: library}.Import(context.Background(), want, "")
	if err != nil || len(back.Rows) != 4 || back.Unknown != nil || back.Rows[0].Entry != entry("bolt-m10", 1, "commander") {
		t.Fatalf("got %+v, %v", back, err)
	}
}
