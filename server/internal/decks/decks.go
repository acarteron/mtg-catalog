// Package decks manages the decks of a user. A deck may break the rules of its format: that is
// reported, never refused.
package decks

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/acarteron/mtg/server/internal/cards"
)

var (
	ErrInvalid  = errors.New("invalid request")
	ErrNotFound = errors.New("no such deck")
	// ErrChanged refuses a change made on an old version, which would erase a newer one.
	ErrChanged = errors.New("the deck has changed since")
)

const (
	Main, Side, Maybe, Commander = "main", "side", "maybe", "commander"

	maxName, maxEntries, maxQuantity = 100, 1000, 250
)

var boards = []string{Commander, Main, Side, Maybe}

type Entry struct {
	ScryfallID string
	Quantity   int
	Board      string
}

// Content is what the user decides of a deck.
type Content struct {
	Name, Format string
	Entries      []Entry
}

type Deck struct {
	ID, UserID string
	// Version grows by one with each change.
	Version int
	Content
	CreatedAt, UpdatedAt time.Time
}

// View is a deck with its cards and what can be said of it. Cards Scryfall withdrew are missing.
type View struct {
	Deck
	Cards    map[string]cards.Resolved
	Stats    Stats
	Problems []Problem
}

type Store interface {
	// Create keeps the deck once per key.
	Create(ctx context.Context, d Deck, key string) (Deck, error)
	Get(ctx context.Context, userID, id string) (Deck, error)
	// Replace writes the content of d and the next version, or returns ErrChanged when d.Version is
	// not the current one.
	Replace(ctx context.Context, d Deck) (Deck, error)
	Delete(ctx context.Context, userID, id string) error
	// List returns the decks last changed first.
	List(ctx context.Context, userID string) ([]Deck, error)
}

type Cards interface {
	ByIDs(ctx context.Context, ids []string) (map[string]cards.Resolved, error)
	Resolve(ctx context.Context, set, number, lang string) (cards.Resolved, error)
	ByName(ctx context.Context, name, lang string) (cards.Resolved, error)
}

type Service struct {
	Store Store
	Cards Cards
	Now   func() time.Time
}

func (s Service) Create(ctx context.Context, userID, key string, c Content) (View, error) {
	if len(key) < 8 || len(key) > 100 {
		return View{}, fmt.Errorf("%w: Idempotency-Key must have 8 to 100 characters", ErrInvalid)
	}
	c, err := clean(c)
	if err != nil {
		return View{}, err
	}
	now := s.now()
	v, err := s.View(ctx, Deck{UserID: userID, Version: 1, Content: c, CreatedAt: now, UpdatedAt: now})
	if err != nil {
		return View{}, err
	}
	if err := known(v, nil); err != nil {
		return View{}, err
	}
	d, err := s.Store.Create(ctx, v.Deck, key)
	if err != nil {
		return View{}, err
	}
	return s.View(ctx, d)
}

func (s Service) Get(ctx context.Context, userID, id string) (View, error) {
	d, err := s.Store.Get(ctx, userID, id)
	if err != nil {
		return View{}, err
	}
	return s.View(ctx, d)
}

// Update replaces the content of a deck, if version is still the current one.
func (s Service) Update(ctx context.Context, userID, id string, version int, c Content) (View, error) {
	c, err := clean(c)
	if err != nil {
		return View{}, err
	}
	old, err := s.Store.Get(ctx, userID, id)
	if err != nil {
		return View{}, err
	}
	// The same change sent again after a lost answer.
	if old.Version == version+1 && same(old.Content, c) {
		return s.View(ctx, old)
	}
	next := old
	next.Version, next.Content, next.UpdatedAt = version, c, s.now()
	v, err := s.View(ctx, next)
	if err != nil {
		return View{}, err
	}
	if err := known(v, old.Entries); err != nil {
		return View{}, err
	}
	v.Deck, err = s.Store.Replace(ctx, next)
	if err != nil {
		return View{}, err
	}
	return v, nil
}

func (s Service) Delete(ctx context.Context, userID, id string) error {
	return s.Store.Delete(ctx, userID, id)
}

func (s Service) List(ctx context.Context, userID string) ([]Deck, error) {
	return s.Store.List(ctx, userID)
}

// View adds the cards, the statistics and the problems.
func (s Service) View(ctx context.Context, d Deck) (View, error) {
	ids := make([]string, 0, len(d.Entries))
	for _, e := range d.Entries {
		ids = append(ids, e.ScryfallID)
	}
	slices.Sort(ids)
	found, err := s.Cards.ByIDs(ctx, slices.Compact(ids))
	if err != nil {
		return View{}, err
	}
	return View{Deck: d, Cards: found, Stats: statsOf(d, found), Problems: problemsOf(d, found)}, nil
}

// Size counts the cards one plays with: main deck and commanders.
func (d Deck) Size() int {
	n := 0
	for _, e := range d.Entries {
		if e.Board == Main || e.Board == Commander {
			n += e.Quantity
		}
	}
	return n
}

func same(a, b Content) bool {
	return a.Name == b.Name && a.Format == b.Format && slices.Equal(a.Entries, b.Entries)
}

// known refuses cards that do not exist, except those the deck already had.
func known(v View, before []Entry) error {
	for _, e := range v.Entries {
		if _, ok := v.Cards[e.ScryfallID]; ok {
			continue
		}
		if !slices.ContainsFunc(before, func(o Entry) bool { return o.ScryfallID == e.ScryfallID }) {
			return cards.ErrNotFound
		}
	}
	return nil
}

// clean checks a content, and joins the entries of the same card in the same board.
func clean(c Content) (Content, error) {
	refuse := func(format string, args ...any) (Content, error) {
		return Content{}, fmt.Errorf("%w: "+format, append([]any{ErrInvalid}, args...)...)
	}
	c.Name = strings.TrimSpace(c.Name)
	if n := utf8.RuneCountInString(c.Name); n < 1 || n > maxName {
		return refuse("the name must have 1 to %d characters", maxName)
	}
	if _, ok := formats[c.Format]; !ok {
		return refuse("unknown format %q", c.Format)
	}
	if len(c.Entries) > maxEntries {
		return refuse("at most %d different cards", maxEntries)
	}
	c.Entries = merge(c.Entries)
	for _, e := range c.Entries {
		if !slices.Contains(boards, e.Board) {
			return refuse("unknown board %q", e.Board)
		}
		if e.Quantity < 1 || e.Quantity > maxQuantity {
			return refuse("a quantity must be between 1 and %d", maxQuantity)
		}
	}
	return c, nil
}

func merge(entries []Entry) []Entry {
	out := make([]Entry, 0, len(entries))
	for _, e := range entries {
		i := slices.IndexFunc(out, func(o Entry) bool { return o.ScryfallID == e.ScryfallID && o.Board == e.Board })
		if i < 0 {
			out = append(out, e)
			continue
		}
		out[i].Quantity += e.Quantity
	}
	return out
}

// now has the precision of the database, so that what is returned is what is stored.
func (s Service) now() time.Time { return s.Now().UTC().Truncate(time.Millisecond) }
