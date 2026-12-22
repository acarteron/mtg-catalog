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

func NewHandler(ping Ping) http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /healthz", func(w http.ResponseWriter, r *http.Request) {
		// Shorter than the container healthcheck timeout.
		ctx, cancel := context.WithTimeout(r.Context(), 2*time.Second)
		defer cancel()

		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		if err := ping(ctx); err != nil {
			log.Printf("healthz: mongo: %v", err)
			w.WriteHeader(http.StatusServiceUnavailable)
			_, _ = w.Write([]byte(`{"ok":false}`))
			return
		}
		_, _ = w.Write([]byte(`{"ok":true}`))
	})
	return mux
}
