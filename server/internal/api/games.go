package api

import (
	"context"
	"net/http"
	"time"

	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"github.com/acarteron/mtg/server/internal/games"
)

type Games interface {
	List(ctx context.Context, userID string) ([]games.Game, error)
	Get(ctx context.Context, userID, id string) (games.Game, error)
	Create(ctx context.Context, userID, key string, n games.New) (games.Game, error)
	Join(ctx context.Context, userID, code, name, deckID string) (games.Game, error)
	Cancel(ctx context.Context, userID, id string) error
	// Connect opens the WebSocket of a player and serves it until it ends.
	Connect(w http.ResponseWriter, r *http.Request, userID, gameID string) error
}

type gameJSON struct {
	ID        string           `json:"id"`
	Code      string           `json:"code"`
	Mode      string           `json:"mode"`
	Profile   string           `json:"rules_profile"`
	Status    string           `json:"status"`
	Seat      int              `json:"seat"`
	Winner    int              `json:"winner"`
	Size      int              `json:"size"`
	Players   []gamePlayerJSON `json:"players"`
	CreatedAt time.Time        `json:"created_at"`
	UpdatedAt time.Time        `json:"updated_at"`
}

type gamePlayerJSON struct {
	Seat int    `json:"seat"`
	Name string `json:"name"`
}

// toGame leaves out the decks: the players discover them by playing.
func toGame(g games.Game, userID string) gameJSON {
	out := gameJSON{
		ID: g.ID, Code: g.Code, Mode: g.Mode, Profile: g.Profile, Status: g.Status, Seat: g.SeatOf(userID), Winner: g.Winner, Size: g.Size,
		CreatedAt: g.CreatedAt, UpdatedAt: g.UpdatedAt,
	}
	for _, p := range g.Players {
		out.Players = append(out.Players, gamePlayerJSON{p.Seat, p.Name})
	}
	return out
}

func answerGame(w http.ResponseWriter, r *http.Request, userID string, do func(context.Context) (games.Game, error)) {
	ctx, cancel := context.WithTimeout(r.Context(), 10*time.Second)
	defer cancel()
	g, err := do(ctx)
	if err != nil {
		fail(w, r, err)
		return
	}
	writeJSON(w, http.StatusOK, toGame(g, userID))
}

func listGames(d Games) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		found, err := d.List(ctx, userID)
		if err != nil {
			fail(w, r, err)
			return
		}
		out := make([]gameJSON, 0, len(found))
		for _, g := range found {
			out = append(out, toGame(g, userID))
		}
		writeJSON(w, http.StatusOK, map[string]any{"games": out})
	}
}

func createGame(d Games) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		var in struct {
			Name    string `json:"name"`
			DeckID  string `json:"deck_id"`
			Profile string `json:"rules_profile"`
			Mode    string `json:"mode"`
			Players int    `json:"players"`
		}
		if !decode(w, r, &in) {
			return
		}
		answerGame(w, r, userID, func(ctx context.Context) (games.Game, error) {
			return d.Create(ctx, userID, r.Header.Get("Idempotency-Key"), games.New{Name: in.Name, DeckID: in.DeckID, Profile: in.Profile, Mode: in.Mode, Players: in.Players})
		})
	}
}

func joinGame(d Games) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		var in struct {
			Code   string `json:"code"`
			Name   string `json:"name"`
			DeckID string `json:"deck_id"`
		}
		if !decode(w, r, &in) {
			return
		}
		answerGame(w, r, userID, func(ctx context.Context) (games.Game, error) {
			return d.Join(ctx, userID, in.Code, in.Name, in.DeckID)
		})
	}
}

func getGame(d Games) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		answerGame(w, r, userID, func(ctx context.Context) (games.Game, error) { return d.Get(ctx, userID, r.PathValue("id")) })
	}
}

func cancelGame(d Games) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		if err := d.Cancel(ctx, userID, r.PathValue("id")); err != nil {
			fail(w, r, err)
			return
		}
		w.WriteHeader(http.StatusNoContent)
	}
}

func connectGame(d Games) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		if err := d.Connect(w, r, userID, r.PathValue("id")); err != nil {
			fail(w, r, err)
		}
	}
}

var mulligans = map[pb.Mulligan]string{
	pb.Mulligan_MULLIGAN_LONDON: "london", pb.Mulligan_MULLIGAN_VANCOUVER: "vancouver",
	pb.Mulligan_MULLIGAN_PARIS: "paris", pb.Mulligan_MULLIGAN_FIRST: "first",
}

func listProfiles(w http.ResponseWriter, _ *http.Request) {
	type profileJSON struct {
		ID       string   `json:"id"`
		Name     string   `json:"name"`
		Released *string  `json:"released_at"`
		Mulligan string   `json:"mulligan"`
		Notes    []string `json:"notes"`
	}
	out := make([]profileJSON, 0, len(games.Profiles))
	for _, p := range games.Profiles {
		j := profileJSON{ID: p.ID, Name: p.Name, Mulligan: mulligans[p.Mulligan], Notes: append([]string{}, p.Notes...)}
		if p.Released != "" {
			j.Released = &p.Released
		}
		out = append(out, j)
	}
	writeJSON(w, http.StatusOK, map[string]any{"profiles": out})
}
