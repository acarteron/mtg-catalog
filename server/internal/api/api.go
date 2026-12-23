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

func NewHandler(ping Ping, catalog Catalog) http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("POST /api/cards/resolve", resolveCard(catalog))
	mux.HandleFunc("GET /api/cards/search", searchCards(catalog))
	mux.HandleFunc("GET /healthz", func(w http.ResponseWriter, r *http.Request) {
		// Shorter than the container healthcheck timeout.
		ctx, cancel := context.WithTimeout(r.Context(), 2*time.Second)
		defer cancel()

		if err := ping(ctx); err != nil {
			log.Printf("healthz: mongo: %v", err)
			writeJSON(w, http.StatusServiceUnavailable, map[string]bool{"ok": false})
			return
		}
		writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
	})
	return mux
}
