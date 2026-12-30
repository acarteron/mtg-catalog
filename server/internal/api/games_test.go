package api_test

import (
	"context"
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/api"
	"github.com/acarteron/mtg/server/internal/games"
)

type fakeGames struct {
	err   error
	given string
}

func (f *fakeGames) game() (games.Game, error) {
	at := time.Unix(1_700_000_000, 0).UTC()
	return games.Game{
		ID: "g1", Code: "ABCDEF", Mode: "sandbox", Profile: "9ed", Status: games.Active, Size: 2, CreatedAt: at, UpdatedAt: at, Start: []byte("secret"),
		Players: []games.Player{{UserID: "u1", Name: "Ann", Seat: 1, DeckName: "secret"}, {UserID: "u2", Name: "Bob", Seat: 2, DeckName: "secret"}},
	}, f.err
}
func (f *fakeGames) List(context.Context, string) ([]games.Game, error) {
	g, err := f.game()
	return []games.Game{g}, err
}
func (f *fakeGames) Get(context.Context, string, string) (games.Game, error) { return f.game() }
func (f *fakeGames) Create(_ context.Context, user, key string, n games.New) (games.Game, error) {
	f.given = fmt.Sprint(user, key, n)
	return f.game()
}
func (f *fakeGames) Join(_ context.Context, user, code, name, deck string) (games.Game, error) {
	f.given = fmt.Sprint(user, code, name, deck)
	return f.game()
}
func (f *fakeGames) Cancel(context.Context, string, string) error { return f.err }
func (f *fakeGames) Connect(w http.ResponseWriter, _ *http.Request, _, _ string) error {
	return f.err
}

func TestGames_FollowTheContract(t *testing.T) {
	for _, tc := range []struct {
		method, target, body string
		code                 int
		given                string
	}{
		{"GET", "/api/games", "", 200, ""},
		{"GET", "/api/games/g1", "", 200, ""},
		{"POST", "/api/games", `{"name":"Ann","deck_id":"d1","rules_profile":"9ed"}`, 200, "u1test-key-1{Ann d1 9ed  0}"},
		{"POST", "/api/games", `{"name":"Ann","deck_id":"d1","rules_profile":"9ed","mode":"horde","players":2}`, 200, "u1test-key-1{Ann d1 9ed horde 2}"},
		{"POST", "/api/games/join", `{"code":"ABCDEF","name":"Ann","deck_id":"d1"}`, 200, "u1ABCDEFAnnd1"},
		{"DELETE", "/api/games/g1", "", 204, ""},
	} {
		f := &fakeGames{}
		code, body := callWith(t, api.Deps{Auth: fakeAuth{}, Games: f}, tc.method, tc.target, tc.body, true)
		if code != tc.code || f.given != tc.given {
			t.Errorf("%s %s: %d %s, given %q", tc.method, tc.target, code, body, f.given)
		}
		if strings.Contains(body, "secret") || code == 200 && !strings.Contains(body, `"seat":1`) {
			t.Errorf("%s %s: %s", tc.method, tc.target, body)
		}
	}
}

func TestGames_Errors(t *testing.T) {
	for _, tc := range []struct {
		err  error
		code int
		want string
	}{
		{games.ErrNotFound, 404, "game_not_found"},
		{games.ErrFull, 409, "game_full"},
		{games.ErrInvalid, 400, "invalid_request"},
		{fmt.Errorf("%w: gone", games.ErrEngine), 503, "engine_unavailable"},
		{games.NotAllowedError{Cards: []string{"Foudre", "Forêt"}}, 400, `"cards":["Foudre","Forêt"]`},
		{games.NotAllowedError{Cards: []string{"Foudre"}}, 400, "cards_not_allowed"},
	} {
		code, body := callWith(t, api.Deps{Auth: fakeAuth{}, Games: &fakeGames{err: tc.err}}, "POST", "/api/games/join", `{"code":"ABCDEF","name":"Ann","deck_id":"d1"}`, true)
		if code != tc.code || !strings.Contains(body, tc.want) {
			t.Errorf("%v: %d %s", tc.err, code, body)
		}
	}
	if code, _ := callWith(t, api.Deps{Auth: fakeAuth{}, Games: &fakeGames{err: games.ErrNotFound}}, "GET", "/api/games/g1/socket", "", true); code != 404 {
		t.Errorf("socket of no game: %d", code)
	}
}

func TestProfiles_FollowTheContract(t *testing.T) {
	code, body := callWith(t, api.Deps{Auth: fakeAuth{}, Games: &fakeGames{}}, "GET", "/api/games/profiles", "", true)
	if code != 200 || !strings.Contains(body, `"id":"9ed"`) || !strings.Contains(body, `"released_at":null`) {
		t.Errorf("%d %s", code, body)
	}
}
