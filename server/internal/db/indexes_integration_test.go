//go:build integration

package db_test

import (
	"context"
	"fmt"
	"os"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/db"
	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"
)

func TestEnsureIndexes_CreatesExpectedIndexes(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	client := testMongoClient(t, ctx)
	database := client.Database("mtg_test_" + t.Name())
	t.Cleanup(func() {
		_ = database.Drop(context.Background())
		_ = client.Disconnect(context.Background())
	})

	if err := db.EnsureIndexes(ctx, database); err != nil {
		t.Fatalf("EnsureIndexes: %v", err)
	}

	assertIndexExists(t, ctx, database, "users", "uniq_email")
	assertIndexExists(t, ctx, database, "cards_cache", "uniq_scryfall_id")
	assertIndexExists(t, ctx, database, "cards_cache", "lookup_set_number_lang")
	assertIndexExists(t, ctx, database, "cards_cache", "oracle_id")
	assertIndexExists(t, ctx, database, "user_inventory", "uniq_user_variant")
	assertIndexExists(t, ctx, database, "user_inventory", "user_updated")
	assertIndexExists(t, ctx, database, "decks", "user_updated")
	assertIndexExists(t, ctx, database, "game_events", "uniq_game_seq")
	assertIndexExists(t, ctx, database, "game_events", "uniq_game_event")
	assertIndexExists(t, ctx, database, "game_events", "uniq_game_command")
	assertIndexExists(t, ctx, database, "game_snapshots", "game_seq_desc")
	assertIndexExists(t, ctx, database, "games", "player_updated")
	assertIndexExists(t, ctx, database, "games", "uniq_code")
	assertIndexExists(t, ctx, database, "games", "uniq_creator_create_key")
}

func TestEnsureIndexes_UniqueConstraints(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	client := testMongoClient(t, ctx)
	database := client.Database("mtg_test_" + t.Name())
	t.Cleanup(func() {
		_ = database.Drop(context.Background())
		_ = client.Disconnect(context.Background())
	})

	if err := db.EnsureIndexes(ctx, database); err != nil {
		t.Fatalf("EnsureIndexes: %v", err)
	}

	// users.email unique
	_, err := database.Collection("users").InsertOne(ctx, bson.M{"email": "a@example.com"})
	if err != nil {
		t.Fatalf("insert user: %v", err)
	}
	_, err = database.Collection("users").InsertOne(ctx, bson.M{"email": "a@example.com"})
	if !mongo.IsDuplicateKeyError(err) {
		t.Fatalf("expected duplicate key error for users.email, got: %v", err)
	}

	// cards_cache.scryfall_id unique
	_, err = database.Collection("cards_cache").InsertOne(ctx, bson.M{"scryfall_id": "s1", "set": "mom", "collector_number": "1", "lang": "en"})
	if err != nil {
		t.Fatalf("insert card: %v", err)
	}
	_, err = database.Collection("cards_cache").InsertOne(ctx, bson.M{"scryfall_id": "s1", "set": "mom", "collector_number": "1", "lang": "en"})
	if !mongo.IsDuplicateKeyError(err) {
		t.Fatalf("expected duplicate key error for cards_cache.scryfall_id, got: %v", err)
	}

	// user_inventory unique variant
	base := bson.M{
		"user_id":     "u1",
		"scryfall_id": "s1",
		"finish":      "nonfoil",
		"condition":   "NM",
		"language":    "en",
	}
	_, err = database.Collection("user_inventory").InsertOne(ctx, base)
	if err != nil {
		t.Fatalf("insert inventory: %v", err)
	}
	_, err = database.Collection("user_inventory").InsertOne(ctx, base)
	if !mongo.IsDuplicateKeyError(err) {
		t.Fatalf("expected duplicate key error for user_inventory variant, got: %v", err)
	}

	// game_events unique (game_id, seq) and (game_id, event_id)
	_, err = database.Collection("game_events").InsertOne(ctx, bson.M{"game_id": "g1", "seq": 1, "event_id": "e1"})
	if err != nil {
		t.Fatalf("insert event: %v", err)
	}
	_, err = database.Collection("game_events").InsertOne(ctx, bson.M{"game_id": "g1", "seq": 1, "event_id": "e2"})
	if !mongo.IsDuplicateKeyError(err) {
		t.Fatalf("expected duplicate key error for game_events seq, got: %v", err)
	}
	_, err = database.Collection("game_events").InsertOne(ctx, bson.M{"game_id": "g1", "seq": 2, "event_id": "e1"})
	if !mongo.IsDuplicateKeyError(err) {
		t.Fatalf("expected duplicate key error for game_events event_id, got: %v", err)
	}

	// The event e1 above has no client_cmd_id. Another one without it must be accepted too.
	events := database.Collection("game_events")
	insert := func(seq int, actor, cmd string) error {
		doc := bson.M{"game_id": "g1", "seq": seq, "event_id": fmt.Sprintf("cmd%d", seq), "actor_id": actor}
		if cmd != "" {
			doc["client_cmd_id"] = cmd
		}
		_, err := events.InsertOne(ctx, doc)
		return err
	}
	for _, e := range []struct {
		seq        int
		actor, cmd string
	}{{10, "u1", ""}, {11, "u1", ""}, {12, "u1", "c1"}, {13, "u2", "c1"}} {
		if err := insert(e.seq, e.actor, e.cmd); err != nil {
			t.Fatalf("event %+v should be accepted: %v", e, err)
		}
	}
	if err := insert(14, "u1", "c1"); !mongo.IsDuplicateKeyError(err) {
		t.Fatalf("expected duplicate key error for a command sent twice, got: %v", err)
	}
}

func testMongoClient(t *testing.T, ctx context.Context) *mongo.Client {
	t.Helper()
	uri := os.Getenv("MONGO_URI")
	uriFromEnv := uri != ""
	if uri == "" {
		uri = "mongodb://localhost:27017"
	}
	client, err := mongo.Connect(options.Client().ApplyURI(uri).SetServerSelectionTimeout(2 * time.Second))
	if err != nil {
		t.Fatalf("mongo connect: %v", err)
	}
	if err := client.Ping(ctx, nil); err != nil {
		if uriFromEnv {
			t.Fatalf("mongo not available at %s (MONGO_URI was set): %v", uri, err)
		}
		t.Skipf("mongo not available at %s: %v (set MONGO_URI to run this integration test)", uri, err)
	}
	return client
}

func assertIndexExists(t *testing.T, ctx context.Context, database *mongo.Database, coll, name string) {
	t.Helper()
	cur, err := database.Collection(coll).Indexes().List(ctx)
	if err != nil {
		t.Fatalf("list indexes %s: %v", coll, err)
	}
	defer cur.Close(ctx)
	for cur.Next(ctx) {
		var idx bson.M
		if err := cur.Decode(&idx); err != nil {
			t.Fatalf("decode index %s: %v", coll, err)
		}
		if idx["name"] == name {
			return
		}
	}
	if err := cur.Err(); err != nil {
		t.Fatalf("iterate indexes %s: %v", coll, err)
	}
	t.Fatalf("index %q not found on collection %q", name, coll)
}
