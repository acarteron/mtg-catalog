package cards

import (
	"context"
	"errors"
	"regexp"
	"slices"

	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"
)

type MongoStore struct {
	db      *mongo.Database
	cards   *mongo.Collection
	imports *mongo.Collection
}

func NewStore(database *mongo.Database) *MongoStore {
	return &MongoStore{db: database, cards: database.Collection("cards_cache"), imports: database.Collection("imports")}
}

// UpsertCards writes each card whole, replacing the one with the same scryfall_id.
func (s *MongoStore) UpsertCards(ctx context.Context, batch []Card) error {
	models := make([]mongo.WriteModel, len(batch))
	for i := range batch {
		models[i] = mongo.NewReplaceOneModel().
			SetFilter(bson.D{{Key: "scryfall_id", Value: batch[i].ScryfallID}}).
			SetReplacement(batch[i]).
			SetUpsert(true)
	}
	_, err := s.cards.BulkWrite(ctx, models, options.BulkWrite().SetOrdered(false))
	return err
}

const namesColl, namesNext = "card_names", "card_names_next"

// ReplaceNames swaps the whole search collection at once: readers see the old one or the new one.
func (s *MongoStore) ReplaceNames(ctx context.Context, names []NameEntry) error {
	next := s.db.Collection(namesNext)
	if err := next.Drop(ctx); err != nil {
		return err
	}
	if _, err := next.Indexes().CreateMany(ctx, []mongo.IndexModel{
		{Keys: bson.D{{Key: "terms", Value: 1}}, Options: options.Index().SetName("terms")},
		{Keys: bson.D{{Key: "whole", Value: 1}}, Options: options.Index().SetName("whole")},
	}); err != nil {
		return err
	}
	for batch := range slices.Chunk(names, BatchSize) {
		if _, err := next.InsertMany(ctx, batch, options.InsertMany().SetOrdered(false)); err != nil {
			return err
		}
	}
	return s.db.Client().Database("admin").RunCommand(ctx, bson.D{
		{Key: "renameCollection", Value: s.db.Name() + "." + namesNext},
		{Key: "to", Value: s.db.Name() + "." + namesColl},
		{Key: "dropTarget", Value: true},
	}).Err()
}

// SearchNames returns the entries with a term that starts with folded: exact terms first, then the
// most played cards.
func (s *MongoStore) SearchNames(ctx context.Context, folded string, limit int) ([]NameEntry, error) {
	cur, err := s.db.Collection(namesColl).Aggregate(ctx, mongo.Pipeline{
		{{Key: "$match", Value: bson.D{{Key: "terms", Value: bson.Regex{Pattern: "^" + regexp.QuoteMeta(folded)}}}}},
		{{Key: "$set", Value: bson.D{{Key: "exact", Value: bson.D{{Key: "$in", Value: bson.A{folded, "$terms"}}}}}}},
		{{Key: "$sort", Value: bson.D{{Key: "exact", Value: -1}, {Key: "rank", Value: 1}, {Key: "name", Value: 1}, {Key: "_id", Value: 1}}}},
		{{Key: "$limit", Value: limit}},
		{{Key: "$unset", Value: bson.A{"terms", "whole", "exact"}}},
	})
	if err != nil {
		return nil, err
	}
	var out []NameEntry
	err = cur.All(ctx, &out)
	return out, err
}

// CardsNamed returns the cards with exactly this folded name in any language, most played first.
func (s *MongoStore) CardsNamed(ctx context.Context, folded string) ([]NameEntry, error) {
	cur, err := s.db.Collection(namesColl).Find(ctx, bson.D{{Key: "whole", Value: folded}}, options.Find().
		SetSort(bson.D{{Key: "rank", Value: 1}, {Key: "_id", Value: 1}}).SetProjection(bson.D{{Key: "terms", Value: 0}, {Key: "whole", Value: 0}}))
	if err != nil {
		return nil, err
	}
	var out []NameEntry
	err = cur.All(ctx, &out)
	return out, err
}

func (s *MongoStore) Printings(ctx context.Context, set string, numbers []string) ([]Card, error) {
	return s.find(ctx, bson.D{
		{Key: "set", Value: set},
		{Key: "collector_number", Value: bson.D{{Key: "$in", Value: numbers}}},
	})
}

func (s *MongoStore) CardsByID(ctx context.Context, ids []string) ([]Card, error) {
	var out []Card
	for some := range slices.Chunk(ids, BatchSize) {
		found, err := s.find(ctx, bson.D{{Key: "scryfall_id", Value: bson.D{{Key: "$in", Value: some}}}})
		if err != nil {
			return nil, err
		}
		out = append(out, found...)
	}
	return out, nil
}

func (s *MongoStore) CardsByOracle(ctx context.Context, oracleID string) ([]Card, error) {
	return s.find(ctx, bson.D{{Key: "oracle_id", Value: oracleID}})
}

func (s *MongoStore) EnglishPrintings(ctx context.Context, keys []PrintKey) ([]Card, error) {
	// By set, so that each set is one range of the index.
	numbers := map[string][]string{}
	for _, k := range keys {
		numbers[k.Set] = append(numbers[k.Set], k.Number)
	}
	var out []Card
	for set, list := range numbers {
		found, err := s.find(ctx, bson.D{
			{Key: "set", Value: set},
			{Key: "collector_number", Value: bson.D{{Key: "$in", Value: list}}},
			{Key: "lang", Value: "en"},
		})
		if err != nil {
			return nil, err
		}
		out = append(out, found...)
	}
	return out, nil
}

func (s *MongoStore) find(ctx context.Context, filter bson.D) ([]Card, error) {
	cur, err := s.cards.Find(ctx, filter)
	if err != nil {
		return nil, err
	}
	var out []Card
	err = cur.All(ctx, &out)
	return out, err
}

const allCards = "all_cards"

// ImportState is zero before the first import.
func (s *MongoStore) ImportState(ctx context.Context) (ImportState, error) {
	var st ImportState
	err := s.imports.FindOne(ctx, bson.D{{Key: "_id", Value: allCards}}).Decode(&st)
	if errors.Is(err, mongo.ErrNoDocuments) {
		return ImportState{}, nil
	}
	return st, err
}

func (s *MongoStore) SaveImportState(ctx context.Context, st ImportState) error {
	_, err := s.imports.ReplaceOne(ctx, bson.D{{Key: "_id", Value: allCards}}, st, options.Replace().SetUpsert(true))
	return err
}

// FirstReleases gives the day of the first paper printing of each card that has one, by oracle id.
func (s *MongoStore) FirstReleases(ctx context.Context, oracleIDs []string) (map[string]string, error) {
	cur, err := s.db.Collection("cards_cache").Aggregate(ctx, mongo.Pipeline{
		{{Key: "$match", Value: bson.D{{Key: "oracle_id", Value: bson.D{{Key: "$in", Value: oracleIDs}}}, {Key: "digital", Value: bson.D{{Key: "$ne", Value: true}}}}}},
		{{Key: "$group", Value: bson.D{{Key: "_id", Value: "$oracle_id"}, {Key: "day", Value: bson.D{{Key: "$min", Value: "$released_at"}}}}}},
	})
	if err != nil {
		return nil, err
	}
	var rows []struct {
		ID  string `bson:"_id"`
		Day string `bson:"day"`
	}
	err = cur.All(ctx, &rows)
	out := make(map[string]string, len(rows))
	for _, r := range rows {
		out[r.ID] = r.Day
	}
	return out, err
}
