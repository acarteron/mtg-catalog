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
	// CardsNamed returns the cards with exactly this folded name in any language, most played first.
	CardsNamed(ctx context.Context, folded string) ([]NameEntry, error)
	CardsByID(ctx context.Context, ids []string) ([]Card, error)
	CardsByOracle(ctx context.Context, oracleID string) ([]Card, error)
	EnglishPrintings(ctx context.Context, keys []PrintKey) ([]Card, error)
}

// PrintKey identifies an edition of a card, all languages together.
type PrintKey struct{ Set, Number string }

func (c Card) Key() PrintKey { return PrintKey{c.Set, c.CollectorNumber} }

// Catalog answers questions about cards from the imported data.
type Catalog struct{ Reader Reader }

type Resolved struct {
	Card   Card
	Prices []Price
	// The card does not exist in the language asked for.
	LangFallback bool
}

// Price returns the price of a finish, without amount when there is none.
func (r Resolved) Price(finish string) Price {
	for _, p := range r.Prices {
		if p.Finish == finish {
			return p
		}
	}
	return Price{Finish: finish}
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

// ByIDs returns the cards that exist among ids, with their prices.
func (c Catalog) ByIDs(ctx context.Context, ids []string) (map[string]Resolved, error) {
	found, err := c.Reader.CardsByID(ctx, ids)
	if err != nil {
		return nil, err
	}
	var keys []PrintKey
	for _, card := range found {
		if card.Lang != "en" {
			keys = append(keys, card.Key())
		}
	}
	english, err := c.Reader.EnglishPrintings(ctx, keys)
	if err != nil {
		return nil, err
	}
	byKey := make(map[PrintKey]*Card, len(english))
	for i := range english {
		byKey[english[i].Key()] = &english[i]
	}
	out := make(map[string]Resolved, len(found))
	for _, card := range found {
		out[card.ScryfallID] = Resolved{Card: card, Prices: PricesOf(card, byKey[card.Key()])}
	}
	return out, nil
}

// HasLanguage tells whether the edition of card exists in lang.
func (c Catalog) HasLanguage(ctx context.Context, card Card, lang string) (bool, error) {
	same, err := c.Reader.Printings(ctx, card.Set, []string{card.CollectorNumber})
	return slices.ContainsFunc(same, func(o Card) bool { return o.Lang == lang }), err
}

// Printings lists the paper editions of a card, most recent first.
func (c Catalog) Printings(ctx context.Context, oracleID, lang string) ([]Resolved, error) {
	lang, err := normalize.Lang(lang)
	if err != nil {
		return nil, fmt.Errorf("%w: %w", ErrInvalid, err)
	}
	found, err := c.Reader.CardsByOracle(ctx, oracleID)
	if err != nil {
		return nil, err
	}
	editions := map[PrintKey][]Card{}
	for _, card := range found {
		if !card.Digital {
			editions[card.Key()] = append(editions[card.Key()], card)
		}
	}
	if len(editions) == 0 {
		return nil, ErrNotFound
	}
	out := make([]Resolved, 0, len(editions))
	for _, same := range editions {
		out = append(out, pick(same, lang))
	}
	slices.SortFunc(out, func(a, b Resolved) int {
		return cmp.Or(
			cmp.Compare(b.Card.ReleasedAt, a.Card.ReleasedAt),
			cmp.Compare(a.Card.Set, b.Card.Set),
			cmp.Compare(a.Card.CollectorNumber, b.Card.CollectorNumber),
		)
	})
	return out, nil
}
