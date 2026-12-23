package main

import (
	"context"
	"errors"
	"fmt"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"sync"
	"syscall"
	"time"

	"github.com/acarteron/mtg/server/internal/api"
	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/config"
	"github.com/acarteron/mtg/server/internal/db"
	"github.com/acarteron/mtg/server/internal/scryfall"
	"go.mongodb.org/mongo-driver/v2/mongo/readpref"
)

func main() {
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	if err := run(ctx); err != nil {
		log.Fatal(err)
	}
}

func run(ctx context.Context) error {
	cfg, err := config.Load(os.Getenv)
	if err != nil {
		return err
	}
	ln, err := net.Listen("tcp", cfg.Addr)
	if err != nil {
		return err
	}
	return serve(ctx, cfg, ln)
}

// serve prepares the database, then answers on ln until ctx ends. It closes ln.
func serve(ctx context.Context, cfg config.Config, ln net.Listener) error {
	defer ln.Close()

	client, err := db.Connect(ctx, cfg.MongoURI)
	if err != nil {
		return fmt.Errorf("mongo connect: %w", err)
	}
	defer func() {
		closeCtx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancel()
		_ = client.Disconnect(closeCtx)
	}()
	if err := db.EnsureIndexes(ctx, client.Database(cfg.MongoDB)); err != nil {
		return fmt.Errorf("mongo indexes: %w", err)
	}

	store := cards.NewStore(client.Database(cfg.MongoDB))
	if cfg.ScryfallAgent == "" {
		log.Print("cards sync is off: no Scryfall agent")
	} else {
		syncer := cards.Syncer{
			Bulk:  scryfall.New(scryfall.BaseURL, cfg.ScryfallAgent),
			Store: store,
			Now:   time.Now,
		}
		syncCtx, stopSync := context.WithCancel(ctx)
		var running sync.WaitGroup
		running.Go(func() { syncer.Run(syncCtx) })
		// Before the Mongo client closes.
		defer func() {
			stopSync()
			running.Wait()
		}()
	}

	ping := func(ctx context.Context) error { return client.Ping(ctx, readpref.Primary()) }
	srv := &http.Server{Handler: api.NewHandler(ping, cards.Catalog{Reader: store}), ReadHeaderTimeout: 5 * time.Second}
	failed := make(chan error, 1)
	go func() { failed <- srv.Serve(ln) }()
	log.Printf("api listening on %s", ln.Addr())

	select {
	case err := <-failed:
		return fmt.Errorf("http serve: %w", err)
	case <-ctx.Done():
	}
	shutdownCtx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	if err := srv.Shutdown(shutdownCtx); err != nil && !errors.Is(err, http.ErrServerClosed) {
		return fmt.Errorf("http shutdown: %w", err)
	}
	return nil
}
