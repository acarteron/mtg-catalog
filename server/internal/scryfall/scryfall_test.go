package scryfall_test

import (
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/acarteron/mtg/server/internal/scryfall"
)

const agent = "mtg-test/1.0 (contact: tests)"

func TestAllCards_ReadsDescriptionAndIdentifiesItself(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/bulk-data/all-cards" {
			t.Errorf("path %q", r.URL.Path)
		}
		if r.Header.Get("User-Agent") != agent || r.Header.Get("Accept") == "" {
			t.Errorf("headers %v", r.Header)
		}
		_, _ = io.WriteString(w, `{"updated_at":"2026-12-22T22:20:33.128+00:00","jsonl_download_uri":"https://x/y.gz"}`)
	}))
	defer srv.Close()

	b, err := scryfall.New(srv.URL, agent).AllCards(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	if b.DownloadURI != "https://x/y.gz" || b.UpdatedAt.Day() != 22 {
		t.Fatalf("got %+v", b)
	}
}

func TestAllCards_BadAnswers_Fail(t *testing.T) {
	for name, h := range map[string]http.HandlerFunc{
		"server error": func(w http.ResponseWriter, _ *http.Request) { w.WriteHeader(503) },
		"not json":     func(w http.ResponseWriter, _ *http.Request) { _, _ = io.WriteString(w, "<html>") },
		"no link":      func(w http.ResponseWriter, _ *http.Request) { _, _ = io.WriteString(w, `{}`) },
	} {
		srv := httptest.NewServer(h)
		if _, err := scryfall.New(srv.URL, agent).AllCards(context.Background()); err == nil {
			t.Errorf("%s: expected error", name)
		}
		srv.Close()
	}
}

func TestDownload_CopiesBodyAndRefusesErrors(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("User-Agent") != agent {
			t.Errorf("headers %v", r.Header)
		}
		switch r.URL.Path {
		case "/ok":
			_, _ = io.WriteString(w, "data")
		case "/short":
			w.Header().Set("Content-Length", "100")
			_, _ = io.WriteString(w, "data")
		default:
			w.WriteHeader(404)
		}
	}))
	defer srv.Close()
	c := scryfall.New(srv.URL, agent)

	var out strings.Builder
	if err := c.Download(context.Background(), srv.URL+"/ok", &out); err != nil || out.String() != "data" {
		t.Fatalf("got %q, %v", out.String(), err)
	}
	for _, p := range []string{"/short", "/missing"} {
		if err := c.Download(context.Background(), srv.URL+p, io.Discard); err == nil {
			t.Errorf("%s: expected error", p)
		}
	}
}
