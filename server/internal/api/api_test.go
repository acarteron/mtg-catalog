package api_test

import (
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/acarteron/mtg/server/internal/api"
)

func healthz(ping api.Ping) *httptest.ResponseRecorder {
	rec := httptest.NewRecorder()
	api.NewHandler(api.Deps{Ping: ping}).ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/healthz", nil))
	return rec
}

func TestHealthz_MongoReachable_OK(t *testing.T) {
	rec := healthz(func(context.Context) error { return nil })
	if rec.Code != http.StatusOK || strings.TrimSpace(rec.Body.String()) != `{"ok":true}` {
		t.Fatalf("got %d %q", rec.Code, rec.Body)
	}
}

func TestHealthz_MongoDown_UnavailableWithoutDetails(t *testing.T) {
	rec := healthz(func(context.Context) error { return errors.New("dial mongo:27017 refused") })
	if rec.Code != http.StatusServiceUnavailable {
		t.Fatalf("got %d want 503", rec.Code)
	}
	if strings.TrimSpace(rec.Body.String()) != `{"ok":false}` {
		t.Fatalf("the public body must not carry the cause: %q", rec.Body)
	}
}

func TestHealthz_PingIsBounded(t *testing.T) {
	healthz(func(ctx context.Context) error {
		if _, ok := ctx.Deadline(); !ok {
			t.Error("ping has no deadline")
		}
		return nil
	})
}
