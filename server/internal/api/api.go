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
	Ping    Ping
	Catalog Catalog
	Auth    Auth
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
	mux.HandleFunc("POST /api/cards/resolve", signedIn(d.Auth, resolveCard(d.Catalog)))
	mux.HandleFunc("GET /api/cards/search", signedIn(d.Auth, searchCards(d.Catalog)))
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
