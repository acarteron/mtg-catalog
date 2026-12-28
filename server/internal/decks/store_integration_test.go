//go:build integration

package decks_test

import (
	"context"
	"errors"
	"os"
	"reflect"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/db"
	"github.com/acarteron/mtg/server/internal/decks"
)

func testStore(t *testing.T) *decks.MongoStore {
	t.Helper()
	uri := os.Getenv("MONGO_URI")
	if uri == "" {
		t.Skip("set MONGO_URI to run this integration test")
	}
	ctx := context.Background()
	client, err := db.Connect(ctx, uri)
	if err != nil {
		t.Fatal(err)
	}
	database := client.Database("mtg_test_" + t.Name())
	t.Cleanup(func() {
		_ = database.Drop(ctx)
		_ = client.Disconnect(ctx)
	})
	if err := db.EnsureIndexes(ctx, database); err != nil {
		t.Fatal(err)
	}
	return decks.NewStore(database)
}

func deck(user, name string, sec int64) decks.Deck {
	at := time.Unix(sec, 0).UTC()
	return decks.Deck{UserID: user, Version: 1, CreatedAt: at, UpdatedAt: at,
		Content: decks.Content{Name: name, Format: "modern", Entries: []decks.Entry{entry("bolt", 4, "main"), entry("forest", 2, "side")}}}
}

func TestStore_CreateOncePerKeyAndUser(t *testing.T) {
	s, ctx := testStore(t), context.Background()
	var wg sync.WaitGroup
	for range 10 {
		wg.Go(func() {
			if _, err := s.Create(ctx, deck("u", "a", 1), "key"); err != nil {
				t.Error(err)
			}
		})
	}
	wg.Wait()
	if _, err := s.Create(ctx, deck("other", "b", 1), "key"); err != nil {
		t.Fatal(err)
	}
	all, err := s.List(ctx, "u")
	if err != nil || len(all) != 1 || !reflect.DeepEqual(all[0].Content, deck("u", "a", 1).Content) {
		t.Fatalf("got %+v, %v", all, err)
	}
}

func TestStore_OnlyOneOfTwoChangesOfTheSameVersionWins(t *testing.T) {
	s, ctx := testStore(t), context.Background()
	d, err := s.Create(ctx, deck("u", "a", 1), "key")
	if err != nil {
		t.Fatal(err)
	}
	var won, lost atomic.Int32
	var wg sync.WaitGroup
	for range 10 {
		wg.Go(func() {
			switch next, err := s.Replace(ctx, d); {
			case err == nil && next.Version == 2:
				won.Add(1)
			case errors.Is(err, decks.ErrChanged):
				lost.Add(1)
			default:
				t.Errorf("got %+v, %v", next, err)
			}
		})
	}
	wg.Wait()
	if won.Load() != 1 || lost.Load() != 9 {
		t.Fatalf("%d won, %d lost", won.Load(), lost.Load())
	}
}

func TestStore_KeepsUsersApart_LastChangedFirst(t *testing.T) {
	s, ctx := testStore(t), context.Background()
	first, _ := s.Create(ctx, deck("u", "first", 1), "k1")
	if _, err := s.Create(ctx, deck("u", "second", 2), "k2"); err != nil {
		t.Fatal(err)
	}
	stolen := first
	stolen.UserID = "thief"
	for name, err := range map[string]error{
		"get":     func() error { _, err := s.Get(ctx, "thief", first.ID); return err }(),
		"replace": func() error { _, err := s.Replace(ctx, stolen); return err }(),
		"delete":  s.Delete(ctx, "thief", first.ID),
		"bad id":  s.Delete(ctx, "u", "nope"),
	} {
		if !errors.Is(err, decks.ErrNotFound) {
			t.Errorf("%s: got %v", name, err)
		}
	}
	first.UpdatedAt = time.Unix(3, 0).UTC()
	if _, err := s.Replace(ctx, first); err != nil {
		t.Fatal(err)
	}
	all, _ := s.List(ctx, "u")
	if len(all) != 2 || all[0].Name != "first" {
		t.Fatalf("got %+v", all)
	}
	if err := s.Delete(ctx, "u", first.ID); err != nil {
		t.Fatal(err)
	}
}
