//go:build integration

package auth_test

import (
	"context"
	"errors"
	"os"
	"testing"

	"github.com/acarteron/mtg/server/internal/auth"
	"github.com/acarteron/mtg/server/internal/db"
)

func TestStore_CreateFindAndRefuseDuplicates(t *testing.T) {
	uri := os.Getenv("MONGO_URI")
	if uri == "" {
		t.Skip("set MONGO_URI to run this integration test")
	}
	ctx := context.Background()
	client, err := db.Connect(ctx, uri)
	if err != nil {
		t.Fatal(err)
	}
	database := client.Database("mtg_test_users")
	t.Cleanup(func() {
		_ = database.Drop(ctx)
		_ = client.Disconnect(ctx)
	})
	if err := db.EnsureIndexes(ctx, database); err != nil {
		t.Fatal(err)
	}
	s := auth.NewStore(database)
	made, err := s.CreateUser(ctx, auth.User{Email: "a@example.com", PasswordHash: "h", CreatedAt: start})
	if err != nil || len(made.ID) != 24 {
		t.Fatalf("got %+v, %v", made, err)
	}
	found, err := s.UserByEmail(ctx, "a@example.com")
	if err != nil || found.ID != made.ID || found.PasswordHash != "h" || !found.CreatedAt.Equal(start) {
		t.Fatalf("got %+v, %v", found, err)
	}
	if _, err := s.CreateUser(ctx, auth.User{Email: "a@example.com"}); !errors.Is(err, auth.ErrEmailTaken) {
		t.Errorf("duplicate: got %v", err)
	}
	if _, err := s.UserByEmail(ctx, "b@example.com"); !errors.Is(err, auth.ErrUserNotFound) {
		t.Errorf("unknown: got %v", err)
	}
}
