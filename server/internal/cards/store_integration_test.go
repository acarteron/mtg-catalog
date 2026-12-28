//go:build integration

package cards_test

import (
	"context"
	"os"
	"strings"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/db"
	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
)

func testDatabase(t *testing.T, name string) *mongo.Database {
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
	database := client.Database(name)
	t.Cleanup(func() {
		_ = database.Drop(ctx)
		_ = client.Disconnect(ctx)
	})
	if err := db.EnsureIndexes(ctx, database); err != nil {
		t.Fatal(err)
	}
	return database
}

func TestStore_UpsertsAndRemembersTheImport(t *testing.T) {
	ctx := context.Background()
	database := testDatabase(t, "mtg_test_cards")
	store := cards.NewStore(database)
	if s, err := store.ImportState(ctx); err != nil || !s.CheckedAt.IsZero() {
		t.Fatalf("first state: %+v, %v", s, err)
	}

	card, err := cards.FromScryfall([]byte(bolt))
	if err != nil {
		t.Fatal(err)
	}
	card.UpdatedAt = source
	other := card
	other.ScryfallID, other.Prices = "s9", cards.Prices{}
	if err := store.UpsertCards(ctx, []cards.Card{card, other}); err != nil {
		t.Fatal(err)
	}
	card.Prices = cards.Prices{EUR: cents(999)}
	if err := store.UpsertCards(ctx, []cards.Card{card}); err != nil {
		t.Fatal(err)
	}

	coll := database.Collection("cards_cache")
	if n, _ := coll.CountDocuments(ctx, bson.M{}); n != 2 {
		t.Fatalf("%d cards, want 2", n)
	}
	var raw bson.M
	if err := coll.FindOne(ctx, bson.M{"set": "2x2", "collector_number": "117", "lang": "fr", "scryfall_id": "s1"}).Decode(&raw); err != nil {
		t.Fatal(err)
	}
	var got cards.Card
	if err := coll.FindOne(ctx, bson.M{"scryfall_id": "s1"}).Decode(&got); err != nil {
		t.Fatal(err)
	}
	if *got.Prices.EUR != 999 || got.Prices.USD != nil || !got.UpdatedAt.Equal(source) {
		t.Fatalf("got %+v", got)
	}

	found, err := store.Printings(ctx, "2x2", []string{"117", "0117"})
	if err != nil || len(found) != 2 {
		t.Fatalf("printings: %d, %v", len(found), err)
	}

	if got, err := store.CardsByID(ctx, []string{"s1", "nope"}); err != nil || len(got) != 1 {
		t.Fatalf("by id: %d, %v", len(got), err)
	}
	if got, err := store.CardsByOracle(ctx, "o1"); err != nil || len(got) != 2 {
		t.Fatalf("by oracle id: %d, %v", len(got), err)
	}
	english := card
	english.ScryfallID, english.Lang = "s-en", "en"
	if err := store.UpsertCards(ctx, []cards.Card{english}); err != nil {
		t.Fatal(err)
	}
	keys := []cards.PrintKey{{Set: "2x2", Number: "117"}, {Set: "2x2", Number: "1"}}
	if got, err := store.EnglishPrintings(ctx, keys); err != nil || len(got) != 1 || got[0].ScryfallID != "s-en" {
		t.Fatalf("english: %+v, %v", got, err)
	}
	if got, err := store.EnglishPrintings(ctx, nil); err != nil || len(got) != 0 {
		t.Fatalf("english of nothing: %+v, %v", got, err)
	}

	want := cards.ImportState{CheckedAt: source.Add(time.Hour), SourceUpdatedAt: source, Imported: 2}
	if err := store.SaveImportState(ctx, want); err != nil {
		t.Fatal(err)
	}
	s, err := store.ImportState(ctx)
	if err != nil || !s.CheckedAt.Equal(want.CheckedAt) || !s.SourceUpdatedAt.Equal(source) || s.Imported != 2 {
		t.Fatalf("state: %+v, %v", s, err)
	}
}

// Checks the mapping against a real bulk file: BULK_FILE=/path/to/cards.jsonl.gz
func TestImport_RealFile(t *testing.T) {
	path := os.Getenv("BULK_FILE")
	if path == "" {
		t.Skip("set BULK_FILE to run this test")
	}
	f, err := os.Open(path)
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	database := testDatabase(t, "mtg_test_bulk")
	start := time.Now()
	r, err := cards.Import(context.Background(), f, source, cards.NewStore(database))
	if err != nil {
		t.Fatal(err)
	}
	var stats struct {
		DataSize    float64 `bson:"dataSize"`
		StorageSize float64 `bson:"storageSize"`
		IndexSize   float64 `bson:"indexSize"`
	}
	if err := database.RunCommand(context.Background(), bson.M{"dbStats": 1}).Decode(&stats); err != nil {
		t.Fatal(err)
	}
	t.Logf("%+v in %v, sizes in MB: data %.0f, storage %.0f, indexes %.0f",
		r, time.Since(start), stats.DataSize/1e6, stats.StorageSize/1e6, stats.IndexSize/1e6)
	if r.Invalid != 0 {
		t.Errorf("%d cards refused", r.Invalid)
	}
}

func TestStore_SearchNames(t *testing.T) {
	ctx := context.Background()
	store := cards.NewStore(testDatabase(t, "mtg_test_names"))
	entry := func(name string, rank int, terms ...string) cards.NameEntry {
		return cards.NameEntry{OracleID: name, Name: name, Rank: rank, Terms: terms}
	}
	if err := store.ReplaceNames(ctx, []cards.NameEntry{entry("Gone", 1, "gone")}); err != nil {
		t.Fatal(err)
	}
	if err := store.ReplaceNames(ctx, []cards.NameEntry{
		entry("Boltwing", 1, "boltwing"),
		entry("Lightning Bolt", 9, "bolt", "foudre", "lightning bolt"),
		entry("Bolt Bend", 5, "bend", "bolt bend"),
	}); err != nil {
		t.Fatal(err)
	}
	for q, want := range map[string]string{
		"bolt":        "Lightning Bolt,Boltwing,Bolt Bend", // a whole word first, then popularity
		"lightning b": "Lightning Bolt",
		"foud":        "Lightning Bolt",
		"olt":         "",
		"gone":        "",
	} {
		hits, err := store.SearchNames(ctx, q, 10)
		if err != nil {
			t.Fatal(err)
		}
		var names []string
		for _, h := range hits {
			names = append(names, h.Name)
		}
		if got := strings.Join(names, ","); got != want {
			t.Errorf("%q: got %q want %q", q, got, want)
		}
	}
	if hits, err := store.SearchNames(ctx, "bo", 1); err != nil || len(hits) != 1 {
		t.Errorf("limit: %d, %v", len(hits), err)
	}
}

func TestStore_CardsNamed(t *testing.T) {
	ctx := context.Background()
	store := cards.NewStore(testDatabase(t, "mtg_test_named"))
	if err := store.ReplaceNames(ctx, []cards.NameEntry{
		{OracleID: "rare", Rank: 9, Terms: []string{"foret"}, Whole: []string{"forest", "foret"}},
		{OracleID: "played", Rank: 1, Whole: []string{"foret"}},
		{OracleID: "elves", Rank: 1, Terms: []string{"elfes de la foret", "foret"}, Whole: []string{"elfes de la foret"}},
	}); err != nil {
		t.Fatal(err)
	}
	found, err := store.CardsNamed(ctx, "foret")
	if err != nil || len(found) != 2 || found[0].OracleID != "played" || found[1].OracleID != "rare" {
		t.Fatalf("got %+v, %v", found, err)
	}
}

func TestStore_FirstReleasesOnPaper(t *testing.T) {
	ctx := context.Background()
	store := cards.NewStore(testDatabase(t, "mtg_test_releases"))
	printed := func(id, oracle, day string, digital bool) cards.Card {
		return cards.Card{ScryfallID: id, OracleID: oracle, ReleasedAt: day, Digital: digital}
	}
	if err := store.UpsertCards(ctx, []cards.Card{
		printed("1", "elves", "2025-01-01", false), printed("2", "elves", "1993-08-05", false), printed("3", "elves", "1990-01-01", true),
		printed("4", "arena", "2020-01-01", true), printed("5", "other", "2000-01-01", false),
	}); err != nil {
		t.Fatal(err)
	}
	got, err := store.FirstReleases(ctx, []string{"elves", "arena", "none"})
	if err != nil || len(got) != 1 || got["elves"] != "1993-08-05" {
		t.Errorf("got %v, %v", got, err)
	}
}
