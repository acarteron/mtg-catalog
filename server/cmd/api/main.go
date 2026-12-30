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
	"slices"
	"sync"
	"syscall"
	"time"

	"github.com/acarteron/mtg/server/internal/api"
	"github.com/acarteron/mtg/server/internal/auth"
	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/collection"
	"github.com/acarteron/mtg/server/internal/config"
	"github.com/acarteron/mtg/server/internal/db"
	"github.com/acarteron/mtg/server/internal/decks"
	"github.com/acarteron/mtg/server/internal/games"
	"github.com/acarteron/mtg/server/internal/scryfall"
	"go.mongodb.org/mongo-driver/v2/mongo/readpref"
)

// A phone app stays logged in for a month.
const tokenLife = 30 * 24 * time.Hour

func main() {
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	start, err := command(os.Args[1:])
	if err != nil {
		log.Fatal(err)
	}
	if err := start(ctx); err != nil {
		log.Fatal(err)
	}
}

func command(args []string) (func(context.Context) error, error) {
	switch {
	case len(args) == 0:
		return run, nil
	case len(args) == 1 && args[0] == "sync":
		return syncNow, nil
	case len(args) == 3 && args[0] == "user" && slices.Contains([]string{"add", "password", "reset"}, args[1]):
		return user(args[1], args[2]), nil
	}
	return nil, errors.New("usage: api [sync | user add EMAIL | user password EMAIL | user reset EMAIL]")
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

// syncNow imports the cards without waiting for the next sync, then exits.
func syncNow(ctx context.Context) error {
	cfg, err := config.Load(os.Getenv)
	if err != nil {
		return err
	}
	client, err := db.Connect(ctx, cfg.MongoURI)
	if err != nil {
		return fmt.Errorf("mongo connect: %w", err)
	}
	defer func() { _ = client.Disconnect(context.Background()) }()
	s := newSyncer(cfg, cards.NewStore(client.Database(cfg.MongoDB)))
	s.Force = true
	return s.Sync(ctx)
}

func newSyncer(cfg config.Config, store cards.Store) cards.Syncer {
	return cards.Syncer{
		Bulk:  scryfall.New(scryfall.BaseURL, cfg.ScryfallAgent),
		Store: store,
		Now:   time.Now,
		Every: time.Duration(cfg.CardsSyncDays) * 24 * time.Hour,
	}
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
		syncer := newSyncer(cfg, store)
		syncCtx, stopSync := context.WithCancel(ctx)
		var running sync.WaitGroup
		running.Go(func() { syncer.Run(syncCtx) })
		// Before the Mongo client closes.
		defer func() {
			stopSync()
			running.Wait()
		}()
	}

	catalog := cards.Catalog{Reader: store}
	accounts := auth.New(auth.NewStore(client.Database(cfg.MongoDB)), auth.Options{
		Secret: cfg.JWTSecret, InviteCode: cfg.InviteCode, TokenLife: tokenLife, Now: time.Now,
	})
	deckbox := decks.Service{Store: decks.NewStore(client.Database(cfg.MongoDB)), Cards: catalog, Now: time.Now}
	engine := games.NewEngine(cfg.EngineSocket)
	defer engine.Close()
	rooms := &games.Service{
		Store: games.NewStore(client.Database(cfg.MongoDB)), Engine: engine, Decks: deckbox, Releases: store,
		Now: time.Now, PingEvery: 15 * time.Second, IdleAfter: 5 * time.Minute,
		Names: catalog, HordeDelay: 800 * time.Millisecond,
	}
	if cfg.HordeSocket != "" {
		horde := games.NewEngine(cfg.HordeSocket)
		defer horde.Close()
		rooms.Horde = horde
	}
	// Before the Mongo client closes: the games under way are saved.
	defer rooms.Close()
	ping := func(ctx context.Context) error { return client.Ping(ctx, readpref.Primary()) }
	srv := &http.Server{Handler: api.NewHandler(api.Deps{
		Ping: ping, Catalog: catalog, Auth: accounts, Origins: cfg.Origins,
		Collection: collection.Service{
			Store: collection.NewStore(client.Database(cfg.MongoDB)), Cards: catalog, Now: time.Now,
		},
		Decks: deckbox, Games: rooms,
	}), ReadHeaderTimeout: 5 * time.Second}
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
