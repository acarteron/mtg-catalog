package api_test

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/api"
	"github.com/acarteron/mtg/server/internal/auth"
)

type fakeAuth struct{ err error }

var session = auth.Session{Token: "good", ExpiresAt: time.Unix(1800000000, 0), User: auth.User{ID: "u1", Email: "a@example.com", PasswordHash: "HASH"}}

func (f fakeAuth) Register(context.Context, string, string, string) (auth.Session, error) {
	return session, f.err
}
func (f fakeAuth) Login(context.Context, string, string) (auth.Session, error)  { return session, f.err }
func (f fakeAuth) ChangePassword(context.Context, string, string, string) error { return f.err }
func (f fakeAuth) Reset(context.Context, string, string, string) (auth.Session, error) {
	return session, f.err
}
func (f fakeAuth) UserID(token string) (string, error) {
	if token != "good" {
		return "", auth.ErrToken
	}
	return "u1", nil
}

const (
	registerBody = `{"email":"a@example.com","password":"correct horse","invite_code":"x"}`
	loginBody    = `{"email":"a@example.com","password":"correct horse"}`
	changeBody   = `{"email":"a@example.com","current_password":"correct horse","new_password":"another horse"}`
	resetBody    = `{"email":"a@example.com","code":"ABCD-EFGH-JKMN","new_password":"another horse"}`
)

func TestAuth_OK_FollowsTheContractAndHidesTheHash(t *testing.T) {
	for _, tc := range []struct {
		path, body string
		code       int
	}{{"/api/auth/register", registerBody, 201}, {"/api/auth/login", loginBody, 200}, {"/api/auth/reset", resetBody, 200}} {
		code, body := callWith(t, api.Deps{Auth: fakeAuth{}}, "POST", tc.path, tc.body, true)
		if code != tc.code || !strings.Contains(body, `"token":"good"`) || strings.Contains(body, "HASH") {
			t.Errorf("%s: %d %s", tc.path, code, body)
		}
	}
	if code, body := callWith(t, api.Deps{Auth: fakeAuth{}}, "POST", "/api/auth/password", changeBody, true); code != 204 || body != "" {
		t.Errorf("change: %d %s", code, body)
	}
}

func TestAuth_Errors_FollowTheContract(t *testing.T) {
	for _, tc := range []struct {
		path, body string
		err        error
		code       int
		word       string
	}{
		{"/api/auth/register", registerBody, auth.ErrClosed, 403, "registration_closed"},
		{"/api/auth/register", registerBody, auth.ErrInvite, 403, "invalid_invite"},
		{"/api/auth/register", registerBody, auth.ErrEmailTaken, 409, "email_taken"},
		{"/api/auth/register", registerBody, fmt.Errorf("%w: password", auth.ErrInvalid), 400, "invalid_request"},
		{"/api/auth/login", loginBody, auth.ErrCredentials, 401, "invalid_credentials"},
		{"/api/auth/password", changeBody, auth.ErrCredentials, 401, "invalid_credentials"},
		{"/api/auth/password", changeBody, fmt.Errorf("%w: password", auth.ErrInvalid), 400, "invalid_request"},
		{"/api/auth/reset", resetBody, auth.ErrResetCode, 403, "invalid_reset_code"},
		{"/api/auth/login", loginBody, errors.New("mongo secret detail"), 500, "internal"},
	} {
		code, body := callWith(t, api.Deps{Auth: fakeAuth{err: tc.err}}, "POST", tc.path, tc.body, true)
		if code != tc.code || !strings.Contains(body, tc.word) || strings.Contains(body, "secret") {
			t.Errorf("%s %v: got %d %s", tc.path, tc.err, code, body)
		}
	}
}

func handler(d api.Deps) http.Handler {
	d.Ping = func(context.Context) error { return nil }
	d.Catalog = &fakeCatalog{}
	if d.Auth == nil {
		d.Auth = fakeAuth{}
	}
	return api.NewHandler(d)
}

func do(h http.Handler, method, target string, set func(*http.Request)) *httptest.ResponseRecorder {
	req := httptest.NewRequest(method, target, strings.NewReader(loginBody))
	if set != nil {
		set(req)
	}
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, req)
	return rec
}

func TestCardRoutes_NeedAValidToken(t *testing.T) {
	h := handler(api.Deps{})
	for header, want := range map[string]int{"": 401, "Bearer bad": 401, "good": 401, "Basic good": 401, "Bearer good": 200, "bearer good": 200} {
		rec := do(h, "GET", "/api/cards/search?q=bolt", func(r *http.Request) { r.Header.Set("Authorization", header) })
		if rec.Code != want {
			t.Errorf("%q: got %d want %d", header, rec.Code, want)
		}
	}
	if rec := do(h, "GET", "/healthz", nil); rec.Code != 200 {
		t.Errorf("healthz must stay public: %d", rec.Code)
	}
}

func TestAuth_RateLimitedPerAddress(t *testing.T) {
	now := time.Unix(0, 0)
	h := handler(api.Deps{Now: func() time.Time { return now }})
	from := func(peer, forwarded string) *httptest.ResponseRecorder {
		return do(h, "POST", "/api/auth/login", func(r *http.Request) {
			r.RemoteAddr = peer
			if forwarded != "" {
				r.Header.Set("X-Forwarded-For", forwarded)
			}
		})
	}
	const caddy = "172.18.0.3:4000"
	for i := range api.AuthAttempts {
		if rec := from(caddy, "203.0.113.1"); rec.Code != 200 {
			t.Fatalf("attempt %d: %d", i, rec.Code)
		}
	}
	rec := from(caddy, "203.0.113.1")
	if rec.Code != 429 || rec.Header().Get("Retry-After") == "" || !strings.Contains(rec.Body.String(), "rate_limited") {
		t.Fatalf("got %d %v %s", rec.Code, rec.Header(), rec.Body)
	}
	if rec := from(caddy, "198.51.100.9, 203.0.113.1"); rec.Code != 429 {
		t.Errorf("an address added by the client changed the count: %d", rec.Code)
	}
	if rec := from(caddy, "203.0.113.2"); rec.Code != 200 {
		t.Errorf("another client is blocked: %d", rec.Code)
	}
	for range api.AuthAttempts {
		from("203.0.113.7:1", "")
	}
	if rec := from("203.0.113.7:1", "203.0.113.99"); rec.Code != 429 {
		t.Errorf("a public peer chose its own address: %d", rec.Code)
	}
	now = now.Add(api.AuthWindow)
	if rec := from(caddy, "203.0.113.1"); rec.Code != 200 {
		t.Errorf("still blocked after the window: %d", rec.Code)
	}
}

// One count for all: nobody may guess more by going from one route to another.
func TestAuth_RateLimitCoversEveryWayToGuess(t *testing.T) {
	h := handler(api.Deps{})
	paths := []string{"/api/auth/login", "/api/auth/password", "/api/auth/reset"}
	for i := range api.AuthAttempts {
		do(h, "POST", paths[i%len(paths)], nil)
	}
	for _, p := range paths {
		if rec := do(h, "POST", p, nil); rec.Code != 429 {
			t.Errorf("%s: %d", p, rec.Code)
		}
	}
}

func TestAuth_RateLimit_IPv6CountsTheNetwork(t *testing.T) {
	h := handler(api.Deps{})
	var last int
	for i := range api.AuthAttempts + 1 {
		last = do(h, "POST", "/api/auth/login", func(r *http.Request) { r.RemoteAddr = fmt.Sprintf("[2001:db8:1:2::%x]:1", i+1) }).Code
	}
	if last != 429 {
		t.Fatalf("got %d", last)
	}
}

func TestCORS_OnlyConfiguredOrigins(t *testing.T) {
	h := handler(api.Deps{Origins: []string{"https://app.example"}})
	preflight := func(origin string) *httptest.ResponseRecorder {
		return do(h, "OPTIONS", "/api/cards/resolve", func(r *http.Request) {
			r.Header.Set("Origin", origin)
			r.Header.Set("Access-Control-Request-Method", "POST")
		})
	}
	ok := preflight("https://app.example")
	if ok.Code != 204 || ok.Header().Get("Access-Control-Allow-Origin") != "https://app.example" ||
		!strings.Contains(ok.Header().Get("Access-Control-Allow-Headers"), "Authorization") {
		t.Errorf("got %d %v", ok.Code, ok.Header())
	}
	for _, o := range []string{"https://evil.example", "null", "https://app.example.evil"} {
		if rec := preflight(o); rec.Code != 403 || rec.Header().Get("Access-Control-Allow-Origin") != "" {
			t.Errorf("%s: got %d %v", o, rec.Code, rec.Header())
		}
	}
	rec := do(h, "POST", "/api/auth/login", func(r *http.Request) { r.Header.Set("Origin", "https://app.example") })
	if rec.Header().Get("Access-Control-Allow-Origin") == "" || rec.Header().Get("Vary") != "Origin" {
		t.Errorf("actual request: %v", rec.Header())
	}
}

// Every method of the API must be allowed to the pages of the origins that may call it.
func TestCORS_AllowsEveryMethodOfTheAPI(t *testing.T) {
	h := api.NewHandler(api.Deps{Auth: fakeAuth{}, Origins: []string{"https://app.example"}})
	for _, method := range []string{"GET", "POST", "PUT", "PATCH", "DELETE"} {
		req := httptest.NewRequest("OPTIONS", "/api/decks/d1", nil)
		req.Header.Set("Origin", "https://app.example")
		req.Header.Set("Access-Control-Request-Method", method)
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, req)
		if !strings.Contains(rec.Header().Get("Access-Control-Allow-Methods"), method) {
			t.Errorf("%s is refused: %q", method, rec.Header().Get("Access-Control-Allow-Methods"))
		}
	}
}
