// Package collection manages the cards a user owns.
package collection

import (
	"context"
	"encoding/base64"
	"errors"
	"fmt"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/normalize"
)

var (
	ErrInvalid  = errors.New("invalid request")
	ErrNotFound = errors.New("no such line in the collection")
)

// VariantExistsError refuses a change that would make two lines of the same variant.
type VariantExistsError struct{ ID string }

func (VariantExistsError) Error() string { return "the collection already has this variant" }

const maxQuantity = 10000

// Variant is what makes two copies interchangeable.
type Variant struct {
	ScryfallID string
	Finish     string
	Condition  string
	// Language of the copy. It is that of the card, unless Scryfall has no card in this language.
	Language string
}

type Line struct {
	ID       string
	UserID   string
	Quantity int
	Variant
	CreatedAt, UpdatedAt time.Time
}

// Item is a line with its card. Card is nil if Scryfall withdrew it.
type Item struct {
	Line
	Card  *cards.Resolved
	Price cards.Price
}

// Position is the place of a line in the list, last changed first.
type Position struct {
	UpdatedAt time.Time
	ID        string
}

type Store interface {
	// Add adds l.Quantity to the line of this user and variant, once per key.
	Add(ctx context.Context, l Line, key string) (Line, error)
	Get(ctx context.Context, userID, id string) (Line, error)
	// Update writes the quantity, variant and date of l, or returns VariantExistsError.
	Update(ctx context.Context, l Line) (Line, error)
	Delete(ctx context.Context, userID, id string) error
	List(ctx context.Context, userID string, limit int, after *Position) ([]Line, error)
	All(ctx context.Context, userID string) ([]Line, error)
}

type Cards interface {
	ByIDs(ctx context.Context, ids []string) (map[string]cards.Resolved, error)
	HasLanguage(ctx context.Context, card cards.Card, lang string) (bool, error)
}

type Service struct {
	Store Store
	Cards Cards
	Now   func() time.Time
}

type Addition struct {
	ScryfallID string
	Quantity   int
	Condition  string
	Finish     string
	Language   string
}

// Change holds the fields to set. Nil: left as it is.
type Change struct {
	Quantity  *int
	Condition *string
	Finish    *string
	Language  *string
}

func (s Service) Add(ctx context.Context, userID, key string, a Addition) (Item, error) {
	if len(key) < 8 || len(key) > 100 {
		return Item{}, fmt.Errorf("%w: Idempotency-Key must have 8 to 100 characters", ErrInvalid)
	}
	v := Variant{ScryfallID: a.ScryfallID, Finish: a.Finish, Condition: a.Condition, Language: a.Language}
	v, card, err := s.check(ctx, v, a.Quantity)
	if err != nil {
		return Item{}, err
	}
	now := s.now()
	l, err := s.Store.Add(ctx, Line{UserID: userID, Quantity: a.Quantity, Variant: v, CreatedAt: now, UpdatedAt: now}, key)
	if err != nil {
		return Item{}, err
	}
	return Item{Line: l, Card: &card, Price: card.Price(l.Finish)}, nil
}

func (s Service) Update(ctx context.Context, userID, id string, c Change) (Item, error) {
	if c == (Change{}) {
		return Item{}, fmt.Errorf("%w: nothing to change", ErrInvalid)
	}
	if c.Language != nil && strings.TrimSpace(*c.Language) == "" {
		return Item{}, fmt.Errorf("%w: empty language", ErrInvalid)
	}
	l, err := s.Store.Get(ctx, userID, id)
	if err != nil {
		return Item{}, err
	}
	set := func(dst *string, v *string) {
		if v != nil {
			*dst = *v
		}
	}
	set(&l.Condition, c.Condition)
	set(&l.Finish, c.Finish)
	set(&l.Language, c.Language)
	if c.Quantity != nil {
		l.Quantity = *c.Quantity
	}
	var card cards.Resolved
	if l.Variant, card, err = s.check(ctx, l.Variant, l.Quantity); err != nil {
		return Item{}, err
	}
	l.UpdatedAt = s.now()
	if l, err = s.Store.Update(ctx, l); err != nil {
		return Item{}, err
	}
	return Item{Line: l, Card: &card, Price: card.Price(l.Finish)}, nil
}

func (s Service) Delete(ctx context.Context, userID, id string) error {
	return s.Store.Delete(ctx, userID, id)
}

// check normalizes a variant and makes sure that such a copy can exist.
func (s Service) check(ctx context.Context, v Variant, quantity int) (Variant, cards.Resolved, error) {
	refuse := func(err error) (Variant, cards.Resolved, error) {
		return Variant{}, cards.Resolved{}, fmt.Errorf("%w: %w", ErrInvalid, err)
	}
	if _, err := normalize.Quantity(quantity); err != nil {
		return refuse(err)
	}
	if quantity > maxQuantity {
		return refuse(fmt.Errorf("at most %d copies at a time", maxQuantity))
	}
	var err error
	if v.Condition, err = normalize.Condition(v.Condition); err != nil {
		return refuse(err)
	}
	if v.Finish, err = normalize.Finish(v.Finish); err != nil {
		return refuse(err)
	}
	found, err := s.Cards.ByIDs(ctx, []string{v.ScryfallID})
	if err != nil {
		return Variant{}, cards.Resolved{}, err
	}
	card, ok := found[v.ScryfallID]
	if !ok {
		return Variant{}, cards.Resolved{}, cards.ErrNotFound
	}
	if !slices.Contains(card.Card.Finishes, v.Finish) {
		return refuse(fmt.Errorf("this card does not exist in %s", v.Finish))
	}
	if strings.TrimSpace(v.Language) == "" {
		v.Language = card.Card.Lang
		return v, card, nil
	}
	if v.Language, err = normalize.Lang(v.Language); err != nil {
		return refuse(err)
	}
	if v.Language != card.Card.Lang {
		exists, err := s.Cards.HasLanguage(ctx, card.Card, v.Language)
		if err != nil {
			return Variant{}, cards.Resolved{}, err
		}
		if exists || card.Card.Lang != "en" {
			return refuse(fmt.Errorf("use the card in %q, or the English one if there is none", v.Language))
		}
	}
	return v, card, nil
}

// List returns a page and the cursor of the next one, empty on the last page.
func (s Service) List(ctx context.Context, userID string, limit int, cursor string) ([]Item, string, error) {
	var after *Position
	if cursor != "" {
		p, err := parseCursor(cursor)
		if err != nil {
			return nil, "", err
		}
		after = &p
	}
	// One more than asked tells whether there is a next page.
	lines, err := s.Store.List(ctx, userID, limit+1, after)
	if err != nil {
		return nil, "", err
	}
	next := ""
	if len(lines) > limit {
		lines = lines[:limit]
		next = formatCursor(lines[limit-1])
	}
	found, err := s.cardsOf(ctx, lines)
	if err != nil {
		return nil, "", err
	}
	items := make([]Item, 0, len(lines))
	for _, l := range lines {
		it := Item{Line: l, Price: found[l.ScryfallID].Price(l.Finish)}
		if card, ok := found[l.ScryfallID]; ok {
			it.Card = &card
		}
		items = append(items, it)
	}
	return items, next, nil
}

// Value counts copies, and money in cents.
type Value struct {
	TotalEUR                    int64
	Copies, Estimated, Unpriced int
}

func (s Service) Value(ctx context.Context, userID string) (Value, error) {
	lines, err := s.Store.All(ctx, userID)
	if err != nil {
		return Value{}, err
	}
	found, err := s.cardsOf(ctx, lines)
	if err != nil {
		return Value{}, err
	}
	var v Value
	for _, l := range lines {
		v.Copies += l.Quantity
		p := found[l.ScryfallID].Price(l.Finish)
		switch {
		case p.EUR == nil:
			v.Unpriced += l.Quantity
			continue
		case p.Estimated:
			v.Estimated += l.Quantity
		}
		v.TotalEUR += int64(l.Quantity) * *p.EUR
	}
	return v, nil
}

func (s Service) cardsOf(ctx context.Context, lines []Line) (map[string]cards.Resolved, error) {
	ids := make([]string, 0, len(lines))
	for _, l := range lines {
		ids = append(ids, l.ScryfallID)
	}
	slices.Sort(ids)
	return s.Cards.ByIDs(ctx, slices.Compact(ids))
}

// now has the precision of the database, so that what is returned is what is stored.
func (s Service) now() time.Time { return s.Now().UTC().Truncate(time.Millisecond) }

func formatCursor(l Line) string {
	return base64.RawURLEncoding.EncodeToString(fmt.Appendf(nil, "%d.%s", l.UpdatedAt.UnixMilli(), l.ID))
}

func parseCursor(s string) (Position, error) {
	raw, err := base64.RawURLEncoding.DecodeString(s)
	if err == nil {
		date, id, ok := strings.Cut(string(raw), ".")
		ms, err := strconv.ParseInt(date, 10, 64)
		if ok && err == nil {
			return Position{UpdatedAt: time.UnixMilli(ms).UTC(), ID: id}, nil
		}
	}
	return Position{}, fmt.Errorf("%w: cursor", ErrInvalid)
}
