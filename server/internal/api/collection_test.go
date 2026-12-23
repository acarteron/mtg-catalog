package api_test

import (
	"context"
	"fmt"
	"net/http"
	"strings"
	"testing"

	"github.com/acarteron/mtg/server/internal/api"
	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/collection"
)

type fakeCollection struct {
	err       error
	user, key string
}

var item = collection.Item{
	Line:  collection.Line{ID: "l1", Quantity: 2, Variant: collection.Variant{ScryfallID: "s", Finish: "foil", Condition: "NM", Language: "fr"}},
	Price: cards.Price{Finish: "foil"},
}

func (f *fakeCollection) Add(_ context.Context, user, key string, _ collection.Addition) (collection.Item, error) {
	f.user, f.key = user, key
	return item, f.err
}
func (f *fakeCollection) Update(_ context.Context, user, _ string, _ collection.Change) (collection.Item, error) {
	f.user = user
	withCard := item
	withCard.Card = &cards.Resolved{Card: cards.Card{Name: "Bolt"}}
	return withCard, f.err
}
func (f *fakeCollection) Delete(_ context.Context, user, _ string) error {
	f.user = user
	return f.err
}
func (f *fakeCollection) List(_ context.Context, user string, _ int, cursor string) ([]collection.Item, string, error) {
	f.user = user
	if cursor == "last" {
		return nil, "", f.err
	}
	return []collection.Item{item}, "more", f.err
}
func (f *fakeCollection) Value(_ context.Context, user string) (collection.Value, error) {
	f.user = user
	return collection.Value{TotalEUR: 1050, Copies: 3, Estimated: 1, Unpriced: 1}, f.err
}

const addBody = `{"scryfall_id":"s","quantity":2,"condition":"NM","finish":"foil"}`

func TestCollection_FollowsTheContractForTheRightUser(t *testing.T) {
	for _, tc := range []struct {
		method, path, body string
		code               int
		want               string
	}{
		{"GET", "/api/collection", "", 200, `"next_cursor":"more"`},
		{"GET", "/api/collection?cursor=last&limit=200", "", 200, `{"items":[],"next_cursor":null}`},
		{"POST", "/api/collection", addBody, 200, `"card":null`},
		{"PATCH", "/api/collection/l1", `{"quantity":3}`, 200, `"name":"Bolt"`},
		{"DELETE", "/api/collection/l1", "", 204, ""},
		{"GET", "/api/collection/value", "", 200, `"total_eur_cents":1050`},
	} {
		f := &fakeCollection{}
		code, body := callWith(t, api.Deps{Auth: fakeAuth{}, Collection: f}, tc.method, tc.path, tc.body, true)
		if code != tc.code || !strings.Contains(body, tc.want) || f.user != "u1" {
			t.Errorf("%s %s: got %d %s for user %q", tc.method, tc.path, code, body, f.user)
		}
		if tc.method == "POST" && f.key != "test-key-1" {
			t.Errorf("key %q", f.key)
		}
	}
}

func TestCollection_Errors_FollowTheContract(t *testing.T) {
	for _, tc := range []struct {
		method, path, body string
		err                error
		code               int
		word               string
	}{
		{"POST", "/api/collection", addBody, fmt.Errorf("%w: finish", collection.ErrInvalid), 400, "invalid_request"},
		{"POST", "/api/collection", addBody, cards.ErrNotFound, 404, "card_not_found"},
		{"PATCH", "/api/collection/l1", `{"finish":"foil"}`, collection.VariantExistsError{ID: "l2"}, 409, `"existing_id":"l2"`},
		{"PATCH", "/api/collection/l1", `{"finish":"foil"}`, collection.ErrNotFound, 404, "item_not_found"},
		{"DELETE", "/api/collection/l1", "", collection.ErrNotFound, 404, "item_not_found"},
	} {
		code, body := callWith(t, api.Deps{Auth: fakeAuth{}, Collection: &fakeCollection{err: tc.err}}, tc.method, tc.path, tc.body, true)
		if code != tc.code || !strings.Contains(body, tc.word) {
			t.Errorf("%s %v: got %d %s", tc.method, tc.err, code, body)
		}
	}
	if code, _ := callWith(t, api.Deps{Auth: fakeAuth{}, Collection: &fakeCollection{}}, "GET", "/api/collection?limit=201", "", false); code != 400 {
		t.Errorf("limit: got %d", code)
	}
}

func TestCollection_NeedsAToken(t *testing.T) {
	h := handler(api.Deps{Collection: &fakeCollection{}})
	for _, r := range [][2]string{
		{"GET", "/api/collection"}, {"POST", "/api/collection"}, {"GET", "/api/collection/value"},
		{"PATCH", "/api/collection/l1"}, {"DELETE", "/api/collection/l1"}, {"GET", "/api/cards/o/printings"},
	} {
		if rec := do(h, r[0], r[1], nil); rec.Code != http.StatusUnauthorized {
			t.Errorf("%v: got %d", r, rec.Code)
		}
	}
}

func TestPrintings_FollowsTheContract(t *testing.T) {
	cat := &fakeCatalog{printings: []cards.Resolved{{Card: cards.Card{Name: "Bolt"}}}}
	if code, body := call(t, cat, "GET", "/api/cards/o1/printings?lang=fr", "", true); code != 200 || !strings.Contains(body, `"printings":[{`) {
		t.Errorf("%d %s", code, body)
	}
	if code, _ := call(t, &fakeCatalog{err: cards.ErrNotFound}, "GET", "/api/cards/o1/printings", "", true); code != 404 {
		t.Errorf("got %d", code)
	}
}
