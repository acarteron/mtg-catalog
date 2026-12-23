//go:build integration

package collection_test

import (
	"context"
	"errors"
	"fmt"
	"os"
	"sync"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/collection"
	"github.com/acarteron/mtg/server/internal/db"
)

func testStore(t *testing.T) *collection.MongoStore {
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
	return collection.NewStore(database)
}

func at(l collection.Line, sec int64) collection.Line {
	l.UpdatedAt = time.Unix(sec, 0).UTC()
	l.CreatedAt = l.UpdatedAt
	return l
}

func TestAdd_SameKeyInParallel_CountsOnce(t *testing.T) {
	s, ctx := testStore(t), context.Background()
	var wg sync.WaitGroup
	for range 20 {
		wg.Go(func() {
			if _, err := s.Add(ctx, at(line("", "c", "foil", 2), 1), "same-key"); err != nil {
				t.Error(err)
			}
		})
	}
	wg.Wait()
	all, err := s.All(ctx, "u")
	if err != nil || len(all) != 1 || all[0].Quantity != 2 {
		t.Fatalf("got %+v, %v", all, err)
	}
}

func TestAdd_DifferentKeysInParallel_AllCount(t *testing.T) {
	s, ctx := testStore(t), context.Background()
	var wg sync.WaitGroup
	for i := range 20 {
		wg.Go(func() {
			if _, err := s.Add(ctx, at(line("", "c", "foil", 1), 1), fmt.Sprintf("key-%d", i)); err != nil {
				t.Error(err)
			}
		})
	}
	wg.Wait()
	all, err := s.All(ctx, "u")
	if err != nil || len(all) != 1 || all[0].Quantity != 20 {
		t.Fatalf("got %+v, %v", all, err)
	}
}

func TestUpdateDelete_StayWithinTheUser(t *testing.T) {
	s, ctx := testStore(t), context.Background()
	foil, err := s.Add(ctx, at(line("", "c", "foil", 1), 1), "k1")
	if err != nil {
		t.Fatal(err)
	}
	plain, err := s.Add(ctx, at(line("", "c", "nonfoil", 4), 2), "k2")
	if err != nil {
		t.Fatal(err)
	}

	change := at(plain, 9)
	change.Finish = "foil"
	var exists collection.VariantExistsError
	if _, err := s.Update(ctx, change); !errors.As(err, &exists) || exists.ID != foil.ID {
		t.Fatalf("got %v", err)
	}
	if got, _ := s.Get(ctx, "u", plain.ID); got.Finish != "nonfoil" || got.Quantity != 4 {
		t.Fatalf("a refused change was written: %+v", got)
	}
	change.Finish, change.Quantity = "etched", 7
	got, err := s.Update(ctx, change)
	if err != nil || got.Finish != "etched" || got.Quantity != 7 || !got.CreatedAt.Equal(time.Unix(2, 0)) || !got.UpdatedAt.Equal(time.Unix(9, 0)) {
		t.Fatalf("got %+v, %v", got, err)
	}

	theirs := change
	theirs.UserID = "other"
	if _, err := s.Update(ctx, theirs); !errors.Is(err, collection.ErrNotFound) {
		t.Errorf("update by another user: %v", err)
	}
	if _, err := s.Get(ctx, "other", foil.ID); !errors.Is(err, collection.ErrNotFound) {
		t.Errorf("get by another user: %v", err)
	}
	for _, id := range []string{foil.ID, "not-an-id"} {
		if err := s.Delete(ctx, "other", id); !errors.Is(err, collection.ErrNotFound) {
			t.Errorf("delete %s by another user: %v", id, err)
		}
	}
	if err := s.Delete(ctx, "u", foil.ID); err != nil {
		t.Fatal(err)
	}
	if all, _ := s.All(ctx, "u"); len(all) != 1 {
		t.Fatalf("%d lines left", len(all))
	}
}

func TestList_PagesWithoutGapsOnEqualDates(t *testing.T) {
	s, ctx := testStore(t), context.Background()
	for i := range 7 {
		if _, err := s.Add(ctx, at(line("", fmt.Sprintf("c%d", i), "foil", 1), int64(i/3)), "key"); err != nil {
			t.Fatal(err)
		}
	}
	seen := map[string]bool{}
	var after *collection.Position
	last := time.Unix(1000, 0)
	for {
		page, err := s.List(ctx, "u", 2, after)
		if err != nil {
			t.Fatal(err)
		}
		if len(page) == 0 {
			break
		}
		for _, l := range page {
			if seen[l.ID] || l.UpdatedAt.After(last) {
				t.Fatalf("repeated or out of order: %+v", l)
			}
			seen[l.ID], last = true, l.UpdatedAt
		}
		end := page[len(page)-1]
		after = &collection.Position{UpdatedAt: end.UpdatedAt, ID: end.ID}
	}
	if len(seen) != 7 {
		t.Fatalf("saw %d of 7", len(seen))
	}
}
