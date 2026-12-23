package cards_test

import (
	"reflect"
	"testing"

	"github.com/acarteron/mtg/server/internal/cards"
)

func cents(n int64) *int64 { return &n }

const bolt = `{"id":"s1","oracle_id":"o1","name":"Lightning Bolt","printed_name":"Foudre","lang":"fr","set":"2X2",
"collector_number":"117","cmc":1.0,"mana_cost":"{R}","type_line":"Instant","oracle_text":"Deal 3.",
"printed_type_line":"Éphémère","printed_text":"Inflige 3.","colors":["R"],"color_identity":["R"],"keywords":[],"finishes":["nonfoil","foil"],
"legalities":{"modern":"legal","standard":"not_legal","vintage":"restricted"},
"image_uris":{"small":"s","normal":"n","large":"l","png":"p"},
"prices":{"eur":"1.77","eur_foil":null,"usd":"0.30","usd_foil":"12","usd_etched":null,"tix":"0.03"}}`

func TestFromScryfall_MapsFields(t *testing.T) {
	c, err := cards.FromScryfall([]byte(bolt))
	if err != nil {
		t.Fatal(err)
	}
	want := cards.Card{
		ScryfallID: "s1", OracleID: "o1", Name: "Lightning Bolt", PrintedName: "Foudre",
		Lang: "fr", Set: "2x2", CollectorNumber: "117",
		ManaValue: 1, ManaCost: "{R}", TypeLine: "Instant", OracleText: "Deal 3.",
		PrintedType: "Éphémère", PrintedText: "Inflige 3.",
		Colors: []string{"R"}, ColorIdentity: []string{"R"}, Keywords: []string{},
		Finishes:   []string{"nonfoil", "foil"},
		Legalities: map[string]string{"modern": "legal", "vintage": "restricted"},
		Images:     &cards.Images{Small: "s", Normal: "n", Large: "l"},
		Prices:     cards.Prices{EUR: cents(177), USD: cents(30), USDFoil: cents(1200)},
	}
	if !reflect.DeepEqual(c, want) {
		t.Fatalf("got  %+v\nwant %+v", c, want)
	}
}

func TestFromScryfall_DoubleFaced_KeepsFaceImagesAndText(t *testing.T) {
	c, err := cards.FromScryfall([]byte(`{"id":"s2","oracle_id":"o2","name":"A // B","lang":"en","set":"isd",
"collector_number":"51","type_line":"Creature // Creature","card_faces":[
{"name":"A","mana_cost":"{U}","type_line":"Creature","oracle_text":"x","printed_type_line":"Créature","printed_text":"y","colors":["U"],"power":"1","toughness":"1","image_uris":{"normal":"front"}},
{"name":"B","type_line":"Creature","power":"3","toughness":"2","image_uris":{"normal":"back"}}]}`))
	if err != nil {
		t.Fatal(err)
	}
	if c.Images != nil || len(c.Faces) != 2 || c.Faces[1].Images.Normal != "back" || c.Faces[1].Power != "3" || c.Faces[0].OracleText != "x" ||
		c.Faces[0].PrintedType != "Créature" || c.Faces[0].PrintedText != "y" {
		t.Fatalf("got %+v", c)
	}
}

// Reversible cards carry these fields on their faces only.
func TestFromScryfall_Reversible_TakesOracleIDFromFirstFace(t *testing.T) {
	c, err := cards.FromScryfall([]byte(`{"id":"s3","name":"A // A","lang":"en","set":"sld","collector_number":"1",
"card_faces":[{"name":"A","oracle_id":"o3","type_line":"Artifact","cmc":2.0},{"name":"A","oracle_id":"o3"}]}`))
	if err != nil {
		t.Fatal(err)
	}
	if c.OracleID != "o3" || c.TypeLine != "Artifact" || c.ManaValue != 2 {
		t.Fatalf("got %+v", c)
	}
}

func TestFromScryfall_Unusable_Fails(t *testing.T) {
	for _, s := range []string{
		`not json`,
		`{}`,
		`{"id":"s","oracle_id":"o","name":"A","lang":"en","set":"x"}`,
		`{"id":"s","name":"A","lang":"en","set":"x","collector_number":"1"}`,
		`{"id":"s","oracle_id":"o","name":"A","lang":"en","set":"x","collector_number":"1","prices":{"eur":"abc"}}`,
	} {
		if _, err := cards.FromScryfall([]byte(s)); err == nil {
			t.Errorf("%s: expected error", s)
		}
	}
}

func TestParseCents(t *testing.T) {
	for s, want := range map[string]int64{"0.05": 5, "1.7": 170, "12": 1200, "1234.56": 123456} {
		if got, err := cards.ParseCents(s); err != nil || got != want {
			t.Errorf("%q: got %d, %v", s, got, err)
		}
	}
	for _, s := range []string{"", ".", ".5", "1.", "1.234", "-1", "+1", "1,5", "1e3"} {
		if _, err := cards.ParseCents(s); err == nil {
			t.Errorf("%q: expected error", s)
		}
	}
}
