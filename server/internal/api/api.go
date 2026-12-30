// Package api holds the HTTP routes.
package api

import (
	"context"
	"log"
	"net/http"
	"time"
)

// Ping reports whether the database answers.
type Ping func(context.Context) error

type Deps struct {
	Ping       Ping
	Catalog    Catalog
	Auth       Auth
	Collection Collection
	Decks      Decks
	Games      Games
	// Origins of the web pages allowed to call the API.
	Origins []string
	// Now is time.Now unless set.
	Now func() time.Time
}

func NewHandler(d Deps) http.Handler {
	if d.Now == nil {
		d.Now = time.Now
	}
	attempts := &limiter{now: d.Now, clients: map[string]window{}}
	mux := http.NewServeMux()
	mux.HandleFunc("POST /api/auth/register", attempts.guard(register(d.Auth)))
	mux.HandleFunc("POST /api/auth/login", attempts.guard(login(d.Auth)))
	mux.HandleFunc("POST /api/auth/password", attempts.guard(changePassword(d.Auth)))
	mux.HandleFunc("POST /api/auth/reset", attempts.guard(resetPassword(d.Auth)))
	mux.HandleFunc("POST /api/cards/resolve", signedIn(d.Auth, anyUser(resolveCard(d.Catalog))))
	mux.HandleFunc("POST /api/cards/recognize", signedIn(d.Auth, anyUser(recognizeCard(d.Catalog))))
	mux.HandleFunc("GET /api/cards/search", signedIn(d.Auth, anyUser(searchCards(d.Catalog))))
	mux.HandleFunc("GET /api/cards/{oracle_id}/printings", signedIn(d.Auth, anyUser(listPrintings(d.Catalog))))
	mux.HandleFunc("GET /api/collection", signedIn(d.Auth, listCollection(d.Collection)))
	mux.HandleFunc("POST /api/collection", signedIn(d.Auth, addToCollection(d.Collection)))
	mux.HandleFunc("GET /api/collection/value", signedIn(d.Auth, collectionValue(d.Collection)))
	mux.HandleFunc("PATCH /api/collection/{id}", signedIn(d.Auth, updateItem(d.Collection)))
	mux.HandleFunc("DELETE /api/collection/{id}", signedIn(d.Auth, deleteItem(d.Collection)))
	mux.HandleFunc("GET /api/decks", signedIn(d.Auth, listDecks(d.Decks)))
	mux.HandleFunc("POST /api/decks", signedIn(d.Auth, createDeck(d.Decks)))
	mux.HandleFunc("POST /api/decks/import", signedIn(d.Auth, anyUser(importDeck(d.Decks))))
	mux.HandleFunc("GET /api/decks/{id}", signedIn(d.Auth, getDeck(d.Decks)))
	mux.HandleFunc("PUT /api/decks/{id}", signedIn(d.Auth, updateDeck(d.Decks)))
	mux.HandleFunc("DELETE /api/decks/{id}", signedIn(d.Auth, deleteDeck(d.Decks)))
	mux.HandleFunc("GET /api/decks/{id}/export", signedIn(d.Auth, exportDeck(d.Decks)))
	mux.HandleFunc("GET /api/games", signedIn(d.Auth, listGames(d.Games)))
	mux.HandleFunc("POST /api/games", signedIn(d.Auth, createGame(d.Games)))
	mux.HandleFunc("POST /api/games/join", signedIn(d.Auth, joinGame(d.Games)))
	mux.HandleFunc("GET /api/games/profiles", signedIn(d.Auth, anyUser(listProfiles)))
	mux.HandleFunc("GET /api/games/{id}", signedIn(d.Auth, getGame(d.Games)))
	mux.HandleFunc("DELETE /api/games/{id}", signedIn(d.Auth, cancelGame(d.Games)))
	mux.HandleFunc("GET /api/games/{id}/socket", signedIn(d.Auth, connectGame(d.Games)))
	mux.HandleFunc("GET /healthz", func(w http.ResponseWriter, r *http.Request) {
		// Shorter than the container healthcheck timeout.
		ctx, cancel := context.WithTimeout(r.Context(), 2*time.Second)
		defer cancel()

		if err := d.Ping(ctx); err != nil {
			log.Printf("healthz: mongo: %v", err)
			writeJSON(w, http.StatusServiceUnavailable, map[string]bool{"ok": false})
			return
		}
		writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
	})
	return cors(d.Origins, mux)
}
