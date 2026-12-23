package cards

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"unicode/utf8"

	"github.com/acarteron/mtg/server/internal/normalize"
)

var (
	ErrNotFound = errors.New("card not found")
	ErrInvalid  = errors.New("invalid request")
)

type Reader interface {
	// Printings returns the cards of a set with one of these numbers, in every language.
	Printings(ctx context.Context, set string, numbers []string) ([]Card, error)
	SearchNames(ctx context.Context, folded string, limit int) ([]NameEntry, error)
}

// Catalog answers questions about cards from the imported data.
type Catalog struct{ Reader Reader }

type Resolved struct {
	Card   Card
	Prices []Price
	// The card does not exist in the language asked for.
	LangFallback bool
}

// Price of one finish, in cents. EUR is nil when unknown.
type Price struct {
	Finish string
	EUR    *int64
	// The price is that of the English printing.
	Estimated bool
}

// Resolve finds a printing from what is written on the card.
func (c Catalog) Resolve(ctx context.Context, set, number, lang string) (Resolved, error) {
	set, err := normalize.Set(set)
	if err != nil {
		return Resolved{}, fmt.Errorf("%w: %w", ErrInvalid, err)
	}
	lang, err = normalize.Lang(lang)
	if err != nil {
		return Resolved{}, fmt.Errorf("%w: %w", ErrInvalid, err)
	}
	number = strings.TrimSpace(number)
	if number == "" {
		return Resolved{}, fmt.Errorf("%w: empty collector number", ErrInvalid)
	}
	// As written, then lowercase, then without the leading zeros printed on recent cards.
	lower := strings.ToLower(number)
	numbers := []string{number, lower, strings.TrimLeft(lower, "0")}

	found, err := c.Reader.Printings(ctx, set, numbers)
	if err != nil {
		return Resolved{}, err
	}
	for _, n := range numbers {
		same := slices.DeleteFunc(slices.Clone(found), func(c Card) bool { return c.CollectorNumber != n })
		if len(same) > 0 {
			return pick(same, lang), nil
		}
	}
	return Resolved{}, ErrNotFound
}

// pick chooses among the languages of one printing.
func pick(same []Card, lang string) Resolved {
	slices.SortFunc(same, func(a, b Card) int { return cmp.Compare(a.Lang, b.Lang) })
	in := func(lang string) *Card {
		i := slices.IndexFunc(same, func(c Card) bool { return c.Lang == lang })
		if i < 0 {
			return nil
		}
		return &same[i]
	}
	english := in("en")
	card := cmp.Or(in(lang), english, &same[0])
	return Resolved{Card: *card, Prices: PricesOf(*card, english), LangFallback: card.Lang != lang}
}

// PricesOf gives the price of each finish of a card. Scryfall seldom prices other languages than
// English: the English printing, if any, then gives an estimate. It has no EUR price for etched.
func PricesOf(card Card, english *Card) []Price {
	eur := func(c *Card, finish string) *int64 {
		switch {
		case c == nil:
			return nil
		case finish == "nonfoil":
			return c.Prices.EUR
		case finish == "foil":
			return c.Prices.EURFoil
		}
		return nil
	}
	out := make([]Price, 0, len(card.Finishes))
	for _, f := range card.Finishes {
		p := Price{Finish: f, EUR: eur(&card, f)}
		if p.EUR == nil {
			p.EUR = eur(english, f)
			p.Estimated = p.EUR != nil
		}
		out = append(out, p)
	}
	return out
}

// Search finds cards by the start of any word of their name, in any language.
func (c Catalog) Search(ctx context.Context, q string, limit int) ([]NameEntry, error) {
	q = Fold(q)
	if utf8.RuneCountInString(q) < 2 {
		return nil, fmt.Errorf("%w: at least 2 letters or digits", ErrInvalid)
	}
	return c.Reader.SearchNames(ctx, q, limit)
}
