package db

import (
	"context"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"
)

func EnsureIndexes(ctx context.Context, database *mongo.Database) error {
	ctx, cancel := context.WithTimeout(ctx, 30*time.Second)
	defer cancel()

	if _, err := database.Collection("users").Indexes().CreateMany(ctx, []mongo.IndexModel{
		{
			Keys:    bson.D{{Key: "email", Value: 1}},
			Options: options.Index().SetUnique(true).SetName("uniq_email"),
		},
	}); err != nil {
		return err
	}

	if _, err := database.Collection("cards_cache").Indexes().CreateMany(ctx, []mongo.IndexModel{
		{
			Keys:    bson.D{{Key: "scryfall_id", Value: 1}},
			Options: options.Index().SetUnique(true).SetName("uniq_scryfall_id"),
		},
		{
			Keys:    bson.D{{Key: "set", Value: 1}, {Key: "collector_number", Value: 1}, {Key: "lang", Value: 1}},
			Options: options.Index().SetName("lookup_set_number_lang"),
		},
		{
			Keys:    bson.D{{Key: "oracle_id", Value: 1}},
			Options: options.Index().SetName("oracle_id"),
		},
	}); err != nil {
		return err
	}

	if _, err := database.Collection("user_inventory").Indexes().CreateMany(ctx, []mongo.IndexModel{
		{
			Keys: bson.D{
				{Key: "user_id", Value: 1},
				{Key: "scryfall_id", Value: 1},
				{Key: "finish", Value: 1},
				{Key: "condition", Value: 1},
				{Key: "language", Value: 1},
			},
			Options: options.Index().SetUnique(true).SetName("uniq_user_variant"),
		},
		{
			Keys:    bson.D{{Key: "user_id", Value: 1}, {Key: "updated_at", Value: -1}},
			Options: options.Index().SetName("user_updated"),
		},
	}); err != nil {
		return err
	}

	if _, err := database.Collection("decks").Indexes().CreateMany(ctx, []mongo.IndexModel{
		{
			Keys:    bson.D{{Key: "user_id", Value: 1}, {Key: "updated_at", Value: -1}},
			Options: options.Index().SetName("user_updated"),
		},
		{
			// A creation sent twice makes one deck.
			Keys:    bson.D{{Key: "user_id", Value: 1}, {Key: "create_key", Value: 1}},
			Options: options.Index().SetUnique(true).SetName("uniq_user_create_key"),
		},
	}); err != nil {
		return err
	}

	if _, err := database.Collection("game_events").Indexes().CreateMany(ctx, []mongo.IndexModel{
		{
			Keys:    bson.D{{Key: "game_id", Value: 1}, {Key: "seq", Value: 1}},
			Options: options.Index().SetUnique(true).SetName("uniq_game_seq"),
		},
		{
			Keys:    bson.D{{Key: "game_id", Value: 1}, {Key: "event_id", Value: 1}},
			Options: options.Index().SetUnique(true).SetName("uniq_game_event"),
		},
		{
			// A command sent twice is stored once. Events the server creates have no command.
			Keys: bson.D{{Key: "game_id", Value: 1}, {Key: "actor_id", Value: 1}, {Key: "client_cmd_id", Value: 1}},
			Options: options.Index().SetUnique(true).SetName("uniq_game_command").
				SetPartialFilterExpression(bson.D{{Key: "client_cmd_id", Value: bson.D{{Key: "$exists", Value: true}}}}),
		},
	}); err != nil {
		return err
	}

	if _, err := database.Collection("games").Indexes().CreateMany(ctx, []mongo.IndexModel{
		{
			Keys:    bson.D{{Key: "players.user_id", Value: 1}, {Key: "updated_at", Value: -1}},
			Options: options.Index().SetName("player_updated"),
		},
		{
			Keys:    bson.D{{Key: "code", Value: 1}},
			Options: options.Index().SetUnique(true).SetName("uniq_code"),
		},
		{
			// A creation sent twice makes one game.
			Keys:    bson.D{{Key: "creator", Value: 1}, {Key: "create_key", Value: 1}},
			Options: options.Index().SetUnique(true).SetName("uniq_creator_create_key"),
		},
	}); err != nil {
		return err
	}

	_, err := database.Collection("game_snapshots").Indexes().CreateMany(ctx, []mongo.IndexModel{
		{
			Keys:    bson.D{{Key: "game_id", Value: 1}, {Key: "seq", Value: -1}},
			Options: options.Index().SetName("game_seq_desc"),
		},
	})
	return err
}
