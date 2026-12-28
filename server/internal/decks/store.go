package decks

import (
	"context"
	"errors"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"
)

type MongoStore struct{ decks *mongo.Collection }

func NewStore(database *mongo.Database) *MongoStore {
	return &MongoStore{decks: database.Collection("decks")}
}

type deckDoc struct {
	ID        bson.ObjectID `bson:"_id,omitempty"`
	UserID    string        `bson:"user_id"`
	CreateKey string        `bson:"create_key"`
	Version   int           `bson:"version"`
	Name      string        `bson:"name"`
	Format    string        `bson:"format"`
	Cards     []entryDoc    `bson:"cards"`
	CreatedAt time.Time     `bson:"created_at"`
	UpdatedAt time.Time     `bson:"updated_at"`
}

type entryDoc struct {
	ScryfallID string `bson:"scryfall_id"`
	Quantity   int    `bson:"qty"`
	Board      string `bson:"board"`
}

func toDocs(entries []Entry) []entryDoc {
	out := make([]entryDoc, len(entries))
	for i, e := range entries {
		out[i] = entryDoc(e)
	}
	return out
}

func (d deckDoc) deck() Deck {
	entries := make([]Entry, len(d.Cards))
	for i, e := range d.Cards {
		entries[i] = Entry(e)
	}
	return Deck{
		ID: d.ID.Hex(), UserID: d.UserID, Version: d.Version,
		Content:   Content{Name: d.Name, Format: d.Format, Entries: entries},
		CreatedAt: d.CreatedAt.UTC(), UpdatedAt: d.UpdatedAt.UTC(),
	}
}

func (s *MongoStore) Create(ctx context.Context, d Deck, key string) (Deck, error) {
	doc := deckDoc{
		ID: bson.NewObjectID(), UserID: d.UserID, CreateKey: key, Version: d.Version, Name: d.Name, Format: d.Format,
		Cards: toDocs(d.Entries), CreatedAt: d.CreatedAt, UpdatedAt: d.UpdatedAt,
	}
	_, err := s.decks.InsertOne(ctx, doc)
	if mongo.IsDuplicateKeyError(err) {
		return one(s.decks.FindOne(ctx, bson.D{{Key: "user_id", Value: d.UserID}, {Key: "create_key", Value: key}}))
	}
	if err != nil {
		return Deck{}, err
	}
	return doc.deck(), nil
}

func byID(userID, id string) (bson.D, error) {
	oid, err := bson.ObjectIDFromHex(id)
	if err != nil {
		return nil, ErrNotFound
	}
	return bson.D{{Key: "_id", Value: oid}, {Key: "user_id", Value: userID}}, nil
}

func (s *MongoStore) Get(ctx context.Context, userID, id string) (Deck, error) {
	filter, err := byID(userID, id)
	if err != nil {
		return Deck{}, err
	}
	return one(s.decks.FindOne(ctx, filter))
}

func (s *MongoStore) Replace(ctx context.Context, d Deck) (Deck, error) {
	filter, err := byID(d.UserID, d.ID)
	if err != nil {
		return Deck{}, err
	}
	next, err := one(s.decks.FindOneAndUpdate(ctx, append(filter, bson.E{Key: "version", Value: d.Version}), bson.D{
		{Key: "$set", Value: bson.D{
			{Key: "name", Value: d.Name}, {Key: "format", Value: d.Format}, {Key: "cards", Value: toDocs(d.Entries)},
			{Key: "updated_at", Value: d.UpdatedAt},
		}},
		{Key: "$inc", Value: bson.D{{Key: "version", Value: 1}}},
	}, options.FindOneAndUpdate().SetReturnDocument(options.After)))
	if errors.Is(err, ErrNotFound) {
		// Another version, or no deck any more.
		if _, err := s.Get(ctx, d.UserID, d.ID); err != nil {
			return Deck{}, err
		}
		return Deck{}, ErrChanged
	}
	return next, err
}

func (s *MongoStore) Delete(ctx context.Context, userID, id string) error {
	filter, err := byID(userID, id)
	if err != nil {
		return err
	}
	r, err := s.decks.DeleteOne(ctx, filter)
	if err != nil {
		return err
	}
	if r.DeletedCount == 0 {
		return ErrNotFound
	}
	return nil
}

func (s *MongoStore) List(ctx context.Context, userID string) ([]Deck, error) {
	cur, err := s.decks.Find(ctx, bson.D{{Key: "user_id", Value: userID}},
		options.Find().SetSort(bson.D{{Key: "updated_at", Value: -1}, {Key: "_id", Value: -1}}))
	if err != nil {
		return nil, err
	}
	var docs []deckDoc
	if err := cur.All(ctx, &docs); err != nil {
		return nil, err
	}
	out := make([]Deck, len(docs))
	for i, d := range docs {
		out[i] = d.deck()
	}
	return out, nil
}

func one(r *mongo.SingleResult) (Deck, error) {
	var d deckDoc
	err := r.Decode(&d)
	if errors.Is(err, mongo.ErrNoDocuments) {
		return Deck{}, ErrNotFound
	}
	if err != nil {
		return Deck{}, err
	}
	return d.deck(), nil
}
