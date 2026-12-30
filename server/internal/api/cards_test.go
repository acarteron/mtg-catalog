package api_test

import (
	"bytes"
	"context"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"reflect"
	"strings"
	"testing"

	"github.com/acarteron/mtg/server/internal/api"
	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/getkin/kin-openapi/openapi3"
	"github.com/getkin/kin-openapi/openapi3filter"
	"github.com/getkin/kin-openapi/routers/gorillamux"
)

type fakeCatalog struct {
	resolved  cards.Resolved
	names     []cards.NameEntry
	printings []cards.Resolved
	err       error
	limit     int
	seen      cards.Recognition
	lines     []cards.Line
	hint      string
}

func (f *fakeCatalog) Resolve(context.Context, string, string, string) (cards.Resolved, error) {
	return f.resolved, f.err
}
func (f *fakeCatalog) Printings(context.Context, string, string) ([]cards.Resolved, error) {
	return f.printings, f.err
}
func (f *fakeCatalog) Search(_ context.Context, _ string, limit int) ([]cards.NameEntry, error) {
	f.limit = limit
	return f.names, f.err
}

func (f *fakeCatalog) Recognize(_ context.Context, lines []cards.Line, hint string) (cards.Recognition, error) {
	f.lines, f.hint = lines, hint
	return f.seen, f.err
}

func call(t *testing.T, cat api.Catalog, method, target, body string, validRequest bool) (int, string) {
	t.Helper()
	return callWith(t, api.Deps{Catalog: cat, Auth: fakeAuth{}}, method, target, body, validRequest)
}

// callWith checks the response against openapi.yaml, and the request too when it is meant to be valid.
func callWith(t *testing.T, d api.Deps, method, target, body string, validRequest bool) (int, string) {
	t.Helper()
	doc, err := openapi3.NewLoader().LoadFromFile("../../openapi.yaml")
	if err != nil {
		t.Fatal(err)
	}
	if err := doc.Validate(context.Background()); err != nil {
		t.Fatal(err)
	}
	router, err := gorillamux.NewRouter(doc)
	if err != nil {
		t.Fatal(err)
	}
	req := httptest.NewRequest(method, target, strings.NewReader(body))
	req.Header.Set("Authorization", "Bearer good")
	req.Header.Set("Idempotency-Key", "test-key-1")
	if body != "" {
		req.Header.Set("Content-Type", "application/json")
	}
	route, params, err := router.FindRoute(req)
	if err != nil {
		t.Fatalf("%s %s is not in the contract: %v", method, target, err)
	}
	in := &openapi3filter.RequestValidationInput{Request: req, PathParams: params, Route: route,
		Options: &openapi3filter.Options{AuthenticationFunc: openapi3filter.NoopAuthenticationFunc}}
	if err := openapi3filter.ValidateRequest(context.Background(), in); (err == nil) != validRequest {
		t.Fatalf("request valid in the contract: %v, want %v (%v)", err == nil, validRequest, err)
	}
	req.Body = io.NopCloser(strings.NewReader(body))

	rec := httptest.NewRecorder()
	d.Ping = func(context.Context) error { return nil }
	api.NewHandler(d).ServeHTTP(rec, req)
	err = openapi3filter.ValidateResponse(context.Background(), &openapi3filter.ResponseValidationInput{
		RequestValidationInput: in, Status: rec.Code, Header: rec.Header(),
		Body:    io.NopCloser(bytes.NewReader(rec.Body.Bytes())),
		Options: &openapi3filter.Options{IncludeResponseStatus: true},
	})
	if err != nil {
		t.Fatalf("response breaks the contract: %v\n%s", err, rec.Body)
	}
	return rec.Code, rec.Body.String()
}

const wanted = `{"set":"isd","collector_number":"51","lang":"fr"}`

func TestResolve_OK_FollowsTheContract(t *testing.T) {
	n := int64(57)
	cat := &fakeCatalog{resolved: cards.Resolved{
		Card: cards.Card{ScryfallID: "s", Name: "Delver", Faces: []cards.Face{
			{Name: "Delver", Images: &cards.Images{Normal: "front"}}, {Name: "Aberration"},
		}},
		Prices:       []cards.Price{{Finish: "nonfoil", EUR: &n, Estimated: true}, {Finish: "foil"}},
		LangFallback: true,
	}}
	code, body := call(t, cat, "POST", "/api/cards/resolve", wanted, true)
	for _, want := range []string{`"eur_cents":57,"estimated":true`, `"eur_cents":null`, `"lang_fallback":true`, `"normal":"front"`, `"images":null`} {
		if code != 200 || !strings.Contains(body, want) {
			t.Errorf("%d: %s not in %s", code, want, body)
		}
	}
}

func TestResolve_NoFace_IsAnEmptyList(t *testing.T) {
	if code, body := call(t, &fakeCatalog{}, "POST", "/api/cards/resolve", wanted, true); code != 200 || !strings.Contains(body, `"faces":[]`) {
		t.Fatalf("%d %s", code, body)
	}
}

func TestResolve_Errors_FollowTheContract(t *testing.T) {
	for _, tc := range []struct {
		err  error
		code int
		word string
	}{
		{cards.ErrNotFound, 404, "card_not_found"},
		{cards.ErrInvalid, 400, "invalid_request"},
		{errors.New("mongo secret detail"), 500, "internal"},
	} {
		code, body := call(t, &fakeCatalog{err: tc.err}, "POST", "/api/cards/resolve", wanted, true)
		if code != tc.code || !strings.Contains(body, tc.word) || strings.Contains(body, "secret") {
			t.Errorf("%v: got %d %s", tc.err, code, body)
		}
	}
}

func TestResolve_BadBody_400(t *testing.T) {
	for _, body := range []string{`{`, `[]`, `{"set":"a","collector_number":"1","extra":1}`, `{"set":"a","collector_number":1}`} {
		if code, _ := call(t, &fakeCatalog{}, "POST", "/api/cards/resolve", body, false); code != http.StatusBadRequest {
			t.Errorf("%s: got %d", body, code)
		}
	}
	// The contract checker reads the first value only.
	if code, _ := call(t, &fakeCatalog{}, "POST", "/api/cards/resolve", wanted+wanted, true); code != http.StatusBadRequest {
		t.Errorf("two values: got %d", code)
	}
}

func TestSearch_FollowsTheContract(t *testing.T) {
	cat := &fakeCatalog{names: []cards.NameEntry{{OracleID: "o", ScryfallID: "s", Name: "Lightning Bolt"}}}
	code, body := call(t, cat, "GET", "/api/cards/search?q=bolt", "", true)
	if code != 200 || !strings.Contains(body, "Lightning Bolt") || cat.limit != 20 {
		t.Fatalf("%d %s, limit %d", code, body, cat.limit)
	}
	if _, body := call(t, &fakeCatalog{}, "GET", "/api/cards/search?q=zz&limit=50", "", true); !strings.Contains(body, `"results":[]`) {
		t.Fatalf("no match must be an empty list: %s", body)
	}
	for _, q := range []string{"q=bolt&limit=0", "q=bolt&limit=51", "q=bolt&limit=x"} {
		if code, _ := call(t, cat, "GET", "/api/cards/search?"+q, "", false); code != 400 {
			t.Errorf("%s: got %d", q, code)
		}
	}
}

func TestResolve_GivesTheTextWrittenOnTheCard(t *testing.T) {
	cat := &fakeCatalog{resolved: cards.Resolved{Card: cards.Card{
		ScryfallID: "s", TypeLine: "Instant", OracleText: "Deal 3.", PrintedType: "Éphémère", PrintedText: "Inflige 3.", Loyalty: "4",
		Faces: []cards.Face{{Name: "A", PrintedType: "Créature", PrintedText: "Vol", Power: "1+*", Toughness: "0"}},
	}}}
	code, body := call(t, cat, "POST", "/api/cards/resolve", `{"set":"a","collector_number":"1","lang":"fr"}`, true)
	if code != 200 {
		t.Fatalf("got %d %s", code, body)
	}
	for _, want := range []string{
		`"printed_type_line":"Éphémère"`, `"printed_text":"Inflige 3."`, `"printed_type_line":"Créature"`, `"printed_text":"Vol"`, `"oracle_text":"Deal 3."`,
		`"loyalty":"4"`, `"power":"1+*"`, `"toughness":"0"`,
	} {
		if !strings.Contains(body, want) {
			t.Errorf("no %s in %s", want, body)
		}
	}
}

func TestRecognize_FollowsTheContract(t *testing.T) {
	cat := &fakeCatalog{seen: cards.Recognition{
		By: cards.ByNumberAndName, Read: cards.Read{Set: "2x2", Number: "117", Lang: "fr"},
		Candidates: []cards.Resolved{{Card: cards.Card{ScryfallID: "s", Name: "Lightning Bolt"}}},
	}}
	code, body := call(t, cat, "POST", "/api/cards/recognize", `{"lines":[{"text":"Foudre","top":12.5},{"text":"117/331 U","top":800}],"lang":"fr"}`, true)
	if code != 200 || cat.hint != "fr" || !reflect.DeepEqual(cat.lines, []cards.Line{{Text: "Foudre", Top: 12.5}, {Text: "117/331 U", Top: 800}}) {
		t.Fatalf("%d %s, given %+v %q", code, body, cat.lines, cat.hint)
	}
	for _, want := range []string{`"matched_by":"number_and_name"`, `"read":{"set":"2x2","collector_number":"117","lang":"fr"}`, `"scryfall_id":"s"`} {
		if !strings.Contains(body, want) {
			t.Errorf("no %s in %s", want, body)
		}
	}
	code, body = call(t, &fakeCatalog{seen: cards.Recognition{By: cards.NoMatch}}, "POST", "/api/cards/recognize", `{"lines":[]}`, true)
	if code != 200 || !strings.Contains(body, `"candidates":[]`) {
		t.Errorf("nothing found must be an empty list: %d %s", code, body)
	}
}

func TestRecognize_RefusesTooMuchText(t *testing.T) {
	many := `{"lines":[` + strings.Repeat(`{"text":"a","top":1},`, 200) + `{"text":"a","top":1}]}`
	long := `{"lines":[{"text":"` + strings.Repeat("a", 501) + `","top":1}]}`
	for _, body := range []string{many, long, `{}`} {
		if code, _ := call(t, &fakeCatalog{}, "POST", "/api/cards/recognize", body, false); code != 400 {
			t.Errorf("%.40s: got %d", body, code)
		}
	}
}
