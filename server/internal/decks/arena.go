package decks

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"slices"
	"strconv"
	"strings"

	"github.com/acarteron/mtg/server/internal/cards"
)

const maxLines = 1000

type Row struct {
	Entry
	Card cards.Resolved
}

type Imported struct {
	Rows []Row
	// Lines whose card was not found, as written.
	Unknown []string
}

var (
	// "4x Lightning Bolt (2X2) 117 *F*": everything but the name is optional.
	listLine = regexp.MustCompile(`^(?:(\d+)[xX]?\s+)?(.+?)(?:\s+\(([A-Za-z0-9]{2,6})\)(?:\s+([^\s*]+))?)?(?:\s+\*\w+\*)*$`)
	sideMark = regexp.MustCompile(`(?i)^SB:\s*`)

	headings = map[string]string{
		"deck": Main, "main": Main, "mainboard": Main, "main deck": Main,
		"side": Side, "sideboard": Side, "reserve": Side, "companion": Side, "compagnon": Side,
		"commander": Commander, "commandant": Commander, "commanders": Commander,
		"maybe": Maybe, "maybeboard": Maybe,
		"about": "", "a propos": "",
	}
)

// Import reads a list in the format of MTG Arena and the like. It saves nothing.
func (s Service) Import(ctx context.Context, text, lang string) (Imported, error) {
	lines := strings.Split(strings.ReplaceAll(text, "\r\n", "\n"), "\n")
	if len(lines) > maxLines {
		return Imported{}, fmt.Errorf("%w: at most %d lines", ErrInvalid, maxLines)
	}
	heading := func(line string) (string, bool) {
		board, ok := headings[cards.Fold(line)]
		return board, ok
	}
	titled := slices.ContainsFunc(lines, func(l string) bool { _, ok := heading(l); return ok })

	var out Imported
	found := map[string]cards.Resolved{}
	board := Main
	for _, raw := range lines {
		line := strings.TrimSpace(raw)
		if line == "" {
			// Without headings, a blank line comes before the sideboard.
			if !titled && len(out.Rows)+len(out.Unknown) > 0 {
				board = Side
			}
			continue
		}
		if b, ok := heading(line); ok {
			board = b
			continue
		}
		if board == "" || strings.HasPrefix(line, "//") || strings.HasPrefix(line, "#") {
			continue
		}
		e := Entry{Quantity: 1, Board: board}
		rest := line
		if mark := sideMark.FindString(line); mark != "" {
			rest, e.Board = line[len(mark):], Side
		}
		m := listLine.FindStringSubmatch(rest)
		if m == nil {
			out.Unknown = append(out.Unknown, line)
			continue
		}
		if m[1] != "" {
			n, err := strconv.Atoi(m[1])
			if err != nil || n < 1 || n > maxQuantity {
				out.Unknown = append(out.Unknown, line)
				continue
			}
			e.Quantity = n
		}
		key := strings.Join(m[2:], "\n")
		card, ok := found[key]
		if !ok {
			var err error
			card, err = s.find(ctx, m[2], m[3], m[4], lang)
			if errors.Is(err, cards.ErrNotFound) {
				out.Unknown = append(out.Unknown, line)
				continue
			}
			if err != nil {
				return Imported{}, err
			}
			found[key] = card
		}
		e.ScryfallID = card.Card.ScryfallID
		if i := slices.IndexFunc(out.Rows, func(r Row) bool { return r.ScryfallID == e.ScryfallID && r.Board == e.Board }); i >= 0 {
			out.Rows[i].Quantity += e.Quantity
			continue
		}
		out.Rows = append(out.Rows, Row{Entry: e, Card: card})
	}
	return out, nil
}

// find prefers the edition written on the line, unless it is that of another card.
func (s Service) find(ctx context.Context, name, set, number, lang string) (cards.Resolved, error) {
	if set != "" && number != "" {
		r, err := s.Cards.Resolve(ctx, set, number, lang)
		if err == nil && r.Card.HasName(name) {
			return r, nil
		}
		if err != nil && !errors.Is(err, cards.ErrNotFound) {
			return cards.Resolved{}, err
		}
	}
	return s.Cards.ByName(ctx, name, lang)
}

// Arena writes the deck as a list that MTG Arena, other sites and Import can read.
func (v View) Arena() string {
	var out strings.Builder
	for _, b := range []struct{ board, title string }{
		{Commander, "Commander"}, {Main, "Deck"}, {Side, "Sideboard"}, {Maybe, "Maybeboard"},
	} {
		titled := false
		for _, e := range v.Entries {
			c, ok := v.Cards[e.ScryfallID]
			if !ok || e.Board != b.board {
				continue
			}
			if !titled {
				if out.Len() > 0 {
					out.WriteByte('\n')
				}
				fmt.Fprintln(&out, b.title)
				titled = true
			}
			fmt.Fprintf(&out, "%d %s (%s) %s\n", e.Quantity, listName(c.Card), strings.ToUpper(c.Card.Set), c.Card.CollectorNumber)
		}
	}
	return out.String()
}

// listName is the English name; only the front of cards that are played from the front.
func listName(c cards.Card) string {
	if c.Layout == "split" {
		return c.Name
	}
	front, _, _ := strings.Cut(c.Name, " // ")
	return front
}
