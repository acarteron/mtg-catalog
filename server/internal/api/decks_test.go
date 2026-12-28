package api_test

import (
	"context"
	"reflect"
	"strings"
	"testing"

	"github.com/acarteron/mtg/server/internal/api"
	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/decks"
)

type fakeDecks struct {
	err     error
	user    string
	content decks.Content
	version int
	text    string
}

var deck = decks.Deck{ID: "d1", Version: 3, Content: decks.Content{Name: "Burn", Format: "modern", Entries: []decks.Entry{
	{ScryfallID: "bolt", Quantity: 4, Board: "main"}, {ScryfallID: "gone", Quantity: 1, Board: "side"},
}}}
var view = decks.View{Deck: deck, Cards: map[string]cards.Resolved{"bolt": {Card: cards.Card{ScryfallID: "bolt", Name: "Bolt", Set: "2x2", CollectorNumber: "117"}}},
	Stats:    decks.Stats{Cards: 4, Curve: [8]int{1: 4}, Types: map[string]int{"instant": 4}, Colors: map[string]int{"R": 4}, TotalEUR: 400},
	Problems: []decks.Problem{{Code: "too_few_cards", Count: 4, Limit: 60}, {Code: "unknown_card", ScryfallID: "gone"}}}

func (f *fakeDecks) Create(_ context.Context, user, _ string, c decks.Content) (decks.View, error) {
	f.user, f.content = user, c
	return view, f.err
}
func (f *fakeDecks) Get(_ context.Context, user, _ string) (decks.View, error) {
	f.user = user
	return view, f.err
}
func (f *fakeDecks) Update(_ context.Context, user, _ string, version int, c decks.Content) (decks.View, error) {
	f.user, f.version, f.content = user, version, c
	return view, f.err
}
func (f *fakeDecks) Delete(_ context.Context, user, _ string) error {
	f.user = user
	return f.err
}
func (f *fakeDecks) List(_ context.Context, user string) ([]decks.Deck, error) {
	f.user = user
	return []decks.Deck{deck}, f.err
}
func (f *fakeDecks) Import(_ context.Context, text, _ string) (decks.Imported, error) {
	f.text = text
	return decks.Imported{Rows: []decks.Row{{Entry: deck.Entries[0], Card: view.Cards["bolt"]}}, Unknown: []string{"1 Nope"}}, f.err
}

const deckBody = `"name":"Burn","format":"modern","cards":[{"scryfall_id":"bolt","quantity":4,"board":"main"}]}`

func TestDecks_FollowTheContractForTheRightUser(t *testing.T) {
	for _, tc := range []struct {
		method, path, body string
		code               int
		want               []string
	}{
		{"GET", "/api/decks", "", 200, []string{`{"decks":[{"id":"d1","name":"Burn","format":"modern","version":3,"size":4,`}},
		{"POST", "/api/decks", `{` + deckBody, 200, []string{`"version":3`, `"curve":[0,4,0,0,0,0,0,0]`, `"code":"too_few_cards","count":4,"limit":60`, `"total_eur_cents":400`}},
		{"GET", "/api/decks/d1", "", 200, []string{`"name":"Bolt"`, `{"scryfall_id":"gone","quantity":1,"board":"side","card":null}`}},
		{"PUT", "/api/decks/d1", `{"version":3,` + deckBody, 200, []string{`"id":"d1"`}},
		{"DELETE", "/api/decks/d1", "", 204, nil},
		{"GET", "/api/decks/d1/export", "", 200, []string{`{"text":"Deck\n4 Bolt (2X2) 117\n"}`}},
	} {
		f := &fakeDecks{}
		code, body := callWith(t, api.Deps{Auth: fakeAuth{}, Decks: f}, tc.method, tc.path, tc.body, true)
		if code != tc.code || f.user != "u1" {
			t.Errorf("%s %s: got %d %s for user %q", tc.method, tc.path, code, body, f.user)
		}
		for _, want := range tc.want {
			if !strings.Contains(body, want) {
				t.Errorf("%s %s: no %s in %s", tc.method, tc.path, want, body)
			}
		}
		if tc.body != "" && (!reflect.DeepEqual(f.content.Entries, deck.Entries[:1]) || f.content.Name != "Burn") {
			t.Errorf("%s: given %+v", tc.method, f.content)
		}
		if tc.method == "PUT" && f.version != 3 {
			t.Errorf("version %d", f.version)
		}
	}
}

func TestDecks_Import(t *testing.T) {
	f := &fakeDecks{}
	code, body := callWith(t, api.Deps{Auth: fakeAuth{}, Decks: f}, "POST", "/api/decks/import", `{"text":"4 Bolt\n1 Nope"}`, true)
	if code != 200 || f.text != "4 Bolt\n1 Nope" || !strings.Contains(body, `"unknown":["1 Nope"]`) || !strings.Contains(body, `"board":"main"`) {
		t.Fatalf("%d %s", code, body)
	}
}

func TestDecks_Errors_FollowTheContract(t *testing.T) {
	for _, tc := range []struct {
		err  error
		code int
		word string
	}{
		{decks.ErrChanged, 409, "deck_changed"}, {decks.ErrNotFound, 404, "deck_not_found"},
		{decks.ErrInvalid, 400, "invalid_request"}, {cards.ErrNotFound, 404, "card_not_found"},
	} {
		code, body := callWith(t, api.Deps{Auth: fakeAuth{}, Decks: &fakeDecks{err: tc.err}}, "PUT", "/api/decks/d1", `{"version":3,`+deckBody, true)
		if code != tc.code || !strings.Contains(body, tc.word) {
			t.Errorf("%v: got %d %s", tc.err, code, body)
		}
	}
	if code, _ := callWith(t, api.Deps{Auth: fakeAuth{}, Decks: &fakeDecks{}}, "PUT", "/api/decks/d1", `{`+deckBody, false); code != 400 {
		t.Errorf("no version: got %d", code)
	}
}
