//go:build integration

package auth_test

import (
	"context"
	"errors"
	"os"
	"testing"
	"time"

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
	if err := s.SetPassword(ctx, "a@example.com", "h2"); err != nil {
		t.Fatal(err)
	}
	if u, err := s.UserByEmail(ctx, "a@example.com"); err != nil || u.PasswordHash != "h2" || u.ID != made.ID {
		t.Errorf("after the change: got %+v, %v", u, err)
	}
	if err := s.SetPassword(ctx, "b@example.com", "h2"); !errors.Is(err, auth.ErrUserNotFound) {
		t.Errorf("password of an unknown user: got %v", err)
	}

	if err := s.SetReset(ctx, "b@example.com", "c", start); !errors.Is(err, auth.ErrUserNotFound) {
		t.Errorf("code of an unknown user: got %v", err)
	}
	give := func() {
		if err := s.SetReset(ctx, "a@example.com", "c", start); err != nil {
			t.Fatal(err)
		}
	}
	give()
	before := start.Add(-time.Second)
	for name, err := range map[string]error{
		"wrong":  func() error { _, err := s.UseReset(ctx, "a@example.com", "d", "h3", before); return err }(),
		"late":   func() error { _, err := s.UseReset(ctx, "a@example.com", "c", "h3", start); return err }(),
		"nobody": func() error { _, err := s.UseReset(ctx, "b@example.com", "c", "h3", before); return err }(),
	} {
		if !errors.Is(err, auth.ErrResetCode) {
			t.Errorf("%s: got %v", name, err)
		}
	}
	if u, err := s.UseReset(ctx, "a@example.com", "c", "h3", before); err != nil || u.ID != made.ID || u.PasswordHash != "h3" {
		t.Errorf("got %+v, %v", u, err)
	}
	if _, err := s.UseReset(ctx, "a@example.com", "c", "h4", before); !errors.Is(err, auth.ErrResetCode) {
		t.Errorf("used twice: %v", err)
	}
	// Another way to change the password cancels the code.
	give()
	if err := s.SetPassword(ctx, "a@example.com", "h5"); err != nil {
		t.Fatal(err)
	}
	if _, err := s.UseReset(ctx, "a@example.com", "c", "h6", before); !errors.Is(err, auth.ErrResetCode) {
		t.Errorf("after a change: %v", err)
	}
}
