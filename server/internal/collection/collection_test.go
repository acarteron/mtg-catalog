package collection_test

import (
	"context"
	"errors"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/collection"
)

func cents(n int64) *int64 { return &n }

type fakeCards map[string]cards.Resolved

func (f fakeCards) ByIDs(_ context.Context, ids []string) (map[string]cards.Resolved, error) {
	out := map[string]cards.Resolved{}
	for _, id := range ids {
		if c, ok := f[id]; ok {
			out[id] = c
		}
	}
	return out, nil
}
func (f fakeCards) HasLanguage(_ context.Context, c cards.Card, lang string) (bool, error) {
	for _, o := range f {
		if o.Card.Key() == c.Key() && o.Card.Lang == lang {
			return true, nil
		}
	}
	return false, nil
}

// fakeStore records what reaches it.
type fakeStore struct {
	added  *collection.Line
	change *collection.Variant
	lines  []collection.Line
}

func (f *fakeStore) Add(_ context.Context, l collection.Line, _ string) (collection.Line, error) {
	f.added = &l
	return l, nil
}
func (f *fakeStore) Get(_ context.Context, user, id string) (collection.Line, error) {
	for _, l := range f.lines {
		if l.UserID == user && l.ID == id {
			return l, nil
		}
	}
	return collection.Line{}, collection.ErrNotFound
}
func (f *fakeStore) Update(_ context.Context, l collection.Line) (collection.Line, error) {
	f.change = &l.Variant
	return l, nil
}
func (f *fakeStore) Delete(context.Context, string, string) error { return nil }
func (f *fakeStore) List(context.Context, string, int, *collection.Position) ([]collection.Line, error) {
	return f.lines, nil
}
func (f *fakeStore) All(context.Context, string) ([]collection.Line, error) { return f.lines, nil }

func resolved(id, number, lang string, prices ...cards.Price) cards.Resolved {
	return cards.Resolved{
		Card:   cards.Card{ScryfallID: id, Set: "x", CollectorNumber: number, Lang: lang, Finishes: []string{"nonfoil", "foil"}},
		Prices: prices,
	}
}

var library = fakeCards{
	"en1": resolved("en1", "1", "en", cards.Price{Finish: "nonfoil", EUR: cents(100)}, cards.Price{Finish: "foil", EUR: cents(500)}),
	"fr1": resolved("fr1", "1", "fr", cards.Price{Finish: "nonfoil", EUR: cents(100), Estimated: true}, cards.Price{Finish: "foil"}),
}

func service(s *fakeStore) collection.Service {
	return collection.Service{Store: s, Cards: library, Now: func() time.Time { return time.Unix(1, 5_600_000).UTC() }}
}

const key = "key-0001"

func add(id string, n int, cond, finish, lang string) collection.Addition {
	return collection.Addition{ScryfallID: id, Quantity: n, Condition: cond, Finish: finish, Language: lang}
}

func TestAdd_NormalizesAndDefaultsTheLanguage(t *testing.T) {
	s := &fakeStore{}
	item, err := service(s).Add(context.Background(), "u", key, add("fr1", 2, "nm", "Foil", ""))
	if err != nil {
		t.Fatal(err)
	}
	want := collection.Variant{ScryfallID: "fr1", Finish: "foil", Condition: "NM", Language: "fr"}
	if s.added.Variant != want || s.added.UserID != "u" || s.added.Quantity != 2 || item.Card.Card.ScryfallID != "fr1" {
		t.Fatalf("got %+v", s.added)
	}
	if s.added.UpdatedAt.Nanosecond() != 5_000_000 {
		t.Errorf("dates must have the precision of the database: %v", s.added.UpdatedAt)
	}
}

func TestAdd_Refusals(t *testing.T) {
	for _, tc := range []struct {
		name, key string
		a         collection.Addition
		want      error
	}{
		{"no key", "", add("en1", 1, "NM", "foil", ""), collection.ErrInvalid},
		{"unknown card", key, add("zz", 1, "NM", "foil", ""), cards.ErrNotFound},
		{"quantity 0", key, add("en1", 0, "NM", "foil", ""), collection.ErrInvalid},
		{"quantity too big", key, add("en1", 10001, "NM", "foil", ""), collection.ErrInvalid},
		{"condition", key, add("en1", 1, "MINT", "foil", ""), collection.ErrInvalid},
		{"finish this card does not have", key, add("en1", 1, "NM", "etched", ""), collection.ErrInvalid},
		{"language that has its own card", key, add("en1", 1, "NM", "foil", "fr"), collection.ErrInvalid},
		{"other language on a card that is not English", key, add("fr1", 1, "NM", "foil", "de"), collection.ErrInvalid},
	} {
		s := &fakeStore{}
		if _, err := service(s).Add(context.Background(), "u", tc.key, tc.a); !errors.Is(err, tc.want) || s.added != nil {
			t.Errorf("%s: got %v, stored %+v", tc.name, err, s.added)
		}
	}
}

func TestAdd_LanguageMissingFromScryfall_UsesTheEnglishCard(t *testing.T) {
	s := &fakeStore{}
	if _, err := service(s).Add(context.Background(), "u", key, add("en1", 1, "NM", "foil", "ru")); err != nil {
		t.Fatal(err)
	}
	if s.added.Language != "ru" || s.added.ScryfallID != "en1" {
		t.Fatalf("got %+v", s.added)
	}
}

func line(id, card, finish string, n int) collection.Line {
	return collection.Line{ID: id, UserID: "u", Quantity: n,
		Variant: collection.Variant{ScryfallID: card, Finish: finish, Condition: "NM", Language: "en"}}
}

func TestUpdate_KeepsWhatIsNotGivenAndValidates(t *testing.T) {
	s := &fakeStore{lines: []collection.Line{line("l1", "en1", "foil", 3)}}
	lp, etched, none, zero := "lp", "etched", "", 0
	item, err := service(s).Update(context.Background(), "u", "l1", collection.Change{Condition: &lp})
	if err != nil || item.Line.Quantity != 3 || s.change.Condition != "LP" || s.change.Finish != "foil" {
		t.Fatalf("got %+v, %v", item.Line, err)
	}
	for _, c := range []collection.Change{{}, {Quantity: &zero}, {Finish: &etched}, {Language: &none}} {
		if _, err := service(s).Update(context.Background(), "u", "l1", c); !errors.Is(err, collection.ErrInvalid) {
			t.Errorf("%+v: got %v", c, err)
		}
	}
	if _, err := service(s).Update(context.Background(), "someone else", "l1", collection.Change{Condition: &lp}); !errors.Is(err, collection.ErrNotFound) {
		t.Errorf("another user: got %v", err)
	}
}

func TestValue_CountsEstimatedAndUnpricedCopies(t *testing.T) {
	s := &fakeStore{lines: []collection.Line{
		line("1", "en1", "nonfoil", 2), line("2", "en1", "foil", 1), line("3", "fr1", "nonfoil", 3),
		line("4", "fr1", "foil", 4), line("5", "withdrawn", "foil", 5),
	}}
	v, err := service(s).Value(context.Background(), "u")
	want := collection.Value{TotalEUR: 2*100 + 500 + 3*100, Copies: 15, Estimated: 3, Unpriced: 9}
	if err != nil || v != want {
		t.Fatalf("got %+v, %v", v, err)
	}
}

func TestList_CursorOnlyWhenThereIsMore(t *testing.T) {
	s := &fakeStore{lines: []collection.Line{line("1", "en1", "foil", 1), line("2", "withdrawn", "foil", 1), line("3", "en1", "foil", 1)}}
	items, next, err := service(s).List(context.Background(), "u", 2, "")
	if err != nil || len(items) != 2 || next == "" || items[1].Card != nil || items[1].Price.Finish != "foil" {
		t.Fatalf("got %d items, %q, %v", len(items), next, err)
	}
	if _, _, err := service(s).List(context.Background(), "u", 2, next); err != nil {
		t.Errorf("own cursor refused: %v", err)
	}
	if _, next, _ := service(s).List(context.Background(), "u", 3, ""); next != "" {
		t.Errorf("last page has a cursor")
	}
	if _, _, err := service(s).List(context.Background(), "u", 2, "garbage"); !errors.Is(err, collection.ErrInvalid) {
		t.Errorf("bad cursor: got %v", err)
	}
}
