package cards

import (
	"context"
	"errors"

	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"
)

type MongoStore struct {
	cards   *mongo.Collection
	imports *mongo.Collection
}

func NewStore(database *mongo.Database) *MongoStore {
	return &MongoStore{cards: database.Collection("cards_cache"), imports: database.Collection("imports")}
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
