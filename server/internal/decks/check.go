package decks

import (
	"math"
	"regexp"
	"slices"
	"strings"

	"github.com/acarteron/mtg/server/internal/cards"
)

type format struct {
	// Name of the format in the legalities of Scryfall. Empty: every card is allowed.
	legality  string
	commander bool
}

var formats = map[string]format{
	"casual":    {},
	"standard":  {legality: "standard"},
	"pioneer":   {legality: "pioneer"},
	"modern":    {legality: "modern"},
	"legacy":    {legality: "legacy"},
	"vintage":   {legality: "vintage"},
	"pauper":    {legality: "pauper"},
	"premodern": {legality: "premodern"},
	"oldschool": {legality: "oldschool"},
	"commander": {legality: "commander", commander: true},
	"duel":      {legality: "duel", commander: true},
}

const (
	minMain, maxSide, maxCopies, commanderSize = 60, 15, 4, 100
)

// Problem is a rule the deck breaks. The other fields depend on the code.
type Problem struct {
	Code         string
	ScryfallID   string
	Count, Limit int
}

func problemsOf(d Deck, found map[string]cards.Resolved) []Problem {
	var out []Problem
	add := func(p Problem) { out = append(out, p) }
	rules := formats[d.Format]

	count := map[string]int{}
	for _, e := range d.Entries {
		count[e.Board] += e.Quantity
	}
	if rules.legality != "" {
		switch size := d.Size(); {
		case rules.commander && size < commanderSize:
			add(Problem{Code: "too_few_cards", Count: size, Limit: commanderSize})
		case rules.commander && size > commanderSize:
			add(Problem{Code: "too_many_cards", Count: size, Limit: commanderSize})
		case !rules.commander && count[Main] < minMain:
			add(Problem{Code: "too_few_cards", Count: count[Main], Limit: minMain})
		}
		if !rules.commander && count[Side] > maxSide {
			add(Problem{Code: "sideboard_too_big", Count: count[Side], Limit: maxSide})
		}
	}

	var leaders []cards.Card
	var identity []string
	copies := map[string]int{} // by card, all editions together
	for _, e := range d.Entries {
		c, ok := found[e.ScryfallID]
		if !ok || e.Board == Maybe {
			continue
		}
		copies[c.Card.OracleID] += e.Quantity
		if e.Board == Commander {
			leaders = append(leaders, slices.Repeat([]cards.Card{c.Card}, e.Quantity)...)
			identity = append(identity, c.Card.ColorIdentity...)
		}
	}
	seen := map[string]bool{}
	for _, e := range d.Entries {
		r, ok := found[e.ScryfallID]
		if !ok {
			add(Problem{Code: "unknown_card", ScryfallID: e.ScryfallID})
			continue
		}
		c := r.Card
		if rules.legality == "" || e.Board == Maybe || seen[c.OracleID] {
			continue
		}
		seen[c.OracleID] = true
		status := c.Legalities[rules.legality]
		if n, most := copies[c.OracleID], copiesAllowed(c, rules, status); n > most {
			add(Problem{Code: "too_many_copies", ScryfallID: c.ScryfallID, Count: n, Limit: most})
		}
		switch status {
		case "":
			add(Problem{Code: "not_legal", ScryfallID: c.ScryfallID})
		case "banned":
			add(Problem{Code: "banned", ScryfallID: c.ScryfallID})
		}
		if rules.commander && len(leaders) > 0 && slices.ContainsFunc(c.ColorIdentity, func(color string) bool { return !slices.Contains(identity, color) }) {
			add(Problem{Code: "outside_colors", ScryfallID: c.ScryfallID})
		}
	}

	switch {
	case rules.legality == "":
	case !rules.commander:
		if len(leaders) > 0 {
			add(Problem{Code: "unexpected_commander"})
		}
	case count[Commander] == 0:
		add(Problem{Code: "no_commander"})
	default:
		most := 1
		if len(leaders) > 1 && canPair(leaders[0]) && canPair(leaders[1]) {
			most = 2
		}
		if len(leaders) > most {
			add(Problem{Code: "too_many_commanders", Count: len(leaders), Limit: most})
		}
		for _, c := range leaders {
			if !canLead(c) {
				add(Problem{Code: "bad_commander", ScryfallID: c.ScryfallID})
			}
		}
	}
	return out
}

var upTo = regexp.MustCompile(`A deck can have up to (\w+) cards named`)

func copiesAllowed(c cards.Card, rules format, status string) int {
	if strings.Contains(c.TypeLine, "Basic") || strings.Contains(c.OracleText, "A deck can have any number of cards named") {
		return math.MaxInt
	}
	if m := upTo.FindStringSubmatch(c.OracleText); m != nil {
		// The only numbers in use.
		if n := map[string]int{"seven": 7, "nine": 9}[m[1]]; n > 0 {
			return n
		}
	}
	if rules.commander || status == "restricted" {
		return 1
	}
	return maxCopies
}

func frontType(c cards.Card) string {
	front, _, _ := strings.Cut(c.TypeLine, " // ")
	return front
}

func canLead(c cards.Card) bool {
	t := frontType(c)
	return strings.Contains(t, "Legendary") && (strings.Contains(t, "Creature") || strings.Contains(t, "Vehicle") || strings.Contains(t, "Spacecraft") || strings.Contains(t, "Background")) ||
		strings.Contains(c.OracleText, "can be your commander")
}

// canPair tells whether a commander may come with a second one. Which one exactly is not checked.
func canPair(c cards.Card) bool {
	for _, k := range c.Keywords {
		if strings.HasPrefix(k, "Partner") || k == "Friends forever" || k == "Choose a background" || k == "Choose a Background" || k == "Doctor's companion" {
			return true
		}
	}
	return strings.Contains(c.TypeLine, "Background") || strings.Contains(c.TypeLine, "Time Lord Doctor")
}

// Stats describe the main deck and the commanders, in copies.
type Stats struct {
	Cards int
	// Cards other than lands by mana value. The last one counts 7 and more.
	Curve [8]int
	// Each card counts once, in the first type it has.
	Types map[string]int
	// A card of two colours counts in both.
	Colors map[string]int
	// In cents.
	TotalEUR            int64
	Estimated, Unpriced int
}

var types = []string{"Land", "Creature", "Planeswalker", "Battle", "Instant", "Sorcery", "Artifact", "Enchantment"}

func statsOf(d Deck, found map[string]cards.Resolved) Stats {
	s := Stats{Cards: d.Size(), Types: map[string]int{}, Colors: map[string]int{}}
	for _, e := range d.Entries {
		if e.Board != Main && e.Board != Commander {
			continue
		}
		r, ok := found[e.ScryfallID]
		if !ok {
			s.Unpriced += e.Quantity
			continue
		}
		p := r.Price("nonfoil")
		if p.EUR == nil {
			p = r.Price("foil")
		}
		if p.EUR == nil {
			s.Unpriced += e.Quantity
		} else {
			s.TotalEUR += *p.EUR * int64(e.Quantity)
			if p.Estimated {
				s.Estimated += e.Quantity
			}
		}
		line := frontType(r.Card)
		if i := slices.IndexFunc(types, func(t string) bool { return strings.Contains(line, t) }); i >= 0 {
			s.Types[strings.ToLower(types[i])] += e.Quantity
		}
		if !strings.Contains(line, "Land") {
			s.Curve[max(0, min(7, int(r.Card.ManaValue)))] += e.Quantity
		}
		colors := r.Card.Colors
		if colors == nil && len(r.Card.Faces) > 0 {
			colors = r.Card.Faces[0].Colors
		}
		for _, c := range colors {
			s.Colors[c] += e.Quantity
		}
	}
	return s
}
