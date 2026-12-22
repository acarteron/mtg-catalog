//go:build integration

package main

import (
	"context"
	"net"
	"net/http"
	"os"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/config"
	"github.com/acarteron/mtg/server/internal/db"
)

func listen(t *testing.T) net.Listener {
	t.Helper()
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	return ln
}

func TestServe_CreatesIndexesThenAnswersAndStops(t *testing.T) {
	uri := os.Getenv("MONGO_URI")
	if uri == "" {
		t.Skip("set MONGO_URI to run this integration test")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	client, err := db.Connect(ctx, uri)
	if err != nil {
		t.Fatalf("connect: %v", err)
	}
	database := client.Database("mtg_test_serve")
	t.Cleanup(func() {
		_ = database.Drop(context.Background())
		_ = client.Disconnect(context.Background())
	})

	ln := listen(t)
	serveCtx, stop := context.WithCancel(ctx)
	done := make(chan error, 1)
	go func() { done <- serve(serveCtx, config.Config{MongoURI: uri, MongoDB: database.Name()}, ln) }()

	// The listener is open before serve starts: the request waits until the API is ready.
	req, _ := http.NewRequestWithContext(ctx, http.MethodGet, "http://"+ln.Addr().String()+"/healthz", nil)
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatalf("GET /healthz: %v", err)
	}
	_ = res.Body.Close()
	if res.StatusCode != http.StatusOK {
		t.Fatalf("got %d want 200", res.StatusCode)
	}
	specs, err := database.Collection("users").Indexes().ListSpecifications(ctx)
	if err != nil || len(specs) != 2 {
		t.Fatalf("users should have _id and email indexes, got %d (%v)", len(specs), err)
	}

	stop()
	if err := <-done; err != nil {
		t.Fatalf("clean stop returned %v", err)
	}
}

func TestServe_MongoUnreachable_Fails(t *testing.T) {
	cfg := config.Config{MongoURI: "mongodb://127.0.0.1:1", MongoDB: "x"}
	if err := serve(context.Background(), cfg, listen(t)); err == nil {
		t.Fatal("expected an error")
	}
}
