package cards

import (
	"maps"
	"math"
	"slices"
	"strings"
	"unicode"

	"golang.org/x/text/unicode/norm"
)

// NameEntry is a card as found by its name, all editions together.
type NameEntry struct {
	OracleID string `bson:"_id"`
	// A recent printing, in English when it exists.
	ScryfallID string `bson:"scryfall_id"`
	Name       string `bson:"name"`
	TypeLine   string `bson:"type_line"`
	ManaCost   string `bson:"mana_cost"`
	Image      string `bson:"image"`
	// Popularity: lower is more played.
	Rank int `bson:"rank"`
	// Folded names in every language, whole and from each of their words.
	Terms []string `bson:"terms"`
	// Folded names in every language, whole only: of the card and of each of its faces.
	Whole []string `bson:"whole"`
}

var folds = strings.NewReplacer("æ", "ae", "œ", "oe", "ß", "ss", "ø", "o", "'", "", "\u2019", "")

// Fold reduces a name to lowercase words, without accents or punctuation.
func Fold(s string) string {
	s = folds.Replace(strings.ToLower(s))
	var b strings.Builder
	for _, r := range norm.NFD.String(s) {
		switch {
		case unicode.IsLetter(r) || unicode.IsDigit(r):
			b.WriteRune(r)
		case r >= 0x300 && r < 0x370: // accents of Latin, Greek and Cyrillic letters
		case unicode.Is(unicode.M, r): // marks that change the letter, as in Japanese
			b.WriteRune(r)
		default:
			b.WriteByte(' ')
		}
	}
	return norm.NFC.String(strings.Join(strings.Fields(b.String()), " "))
}

// Names gathers the search entries while cards go by.
type Names struct{ cards map[string]*named }

type named struct {
	entry NameEntry
	best  Card
	terms map[string]struct{}
	whole map[string]struct{}
}

func (n *Names) Add(c Card) {
	switch c.Layout {
	case "token", "double_faced_token", "emblem", "art_series", "front_card":
		return
	}
	if c.Digital {
		return
	}
	if n.cards == nil {
		n.cards = map[string]*named{}
	}
	e := n.cards[c.OracleID]
	if e == nil {
		e = &named{terms: map[string]struct{}{}, whole: map[string]struct{}{}}
		n.cards[c.OracleID] = e
	}
	for _, name := range foldedNames(c) {
		e.whole[name] = struct{}{}
		for t := name; t != ""; {
			e.terms[t] = struct{}{}
			_, t, _ = strings.Cut(t, " ")
		}
	}
	english, bestEnglish := c.Lang == "en", e.best.Lang == "en"
	if e.best.OracleID != "" && (english != bestEnglish && !english || english == bestEnglish && c.ReleasedAt <= e.best.ReleasedAt) {
		return
	}
	e.best = c
	e.entry = NameEntry{
		OracleID: c.OracleID, ScryfallID: c.ScryfallID, Name: c.Name,
		TypeLine: c.TypeLine, ManaCost: c.ManaCost, Rank: math.MaxInt32,
	}
	if c.Rank != nil {
		e.entry.Rank = *c.Rank
	}
	images := c.Images
	if len(c.Faces) > 0 {
		if images == nil {
			images = c.Faces[0].Images
		}
		if c.ManaCost == "" {
			e.entry.ManaCost = c.Faces[0].ManaCost
		}
	}
	if images != nil {
		e.entry.Image = images.Small
	}
}

func (n *Names) Entries() []NameEntry {
	out := make([]NameEntry, 0, len(n.cards))
	for _, e := range n.cards {
		e.entry.Terms = slices.Sorted(maps.Keys(e.terms))
		e.entry.Whole = slices.Sorted(maps.Keys(e.whole))
		out = append(out, e.entry)
	}
	return out
}
