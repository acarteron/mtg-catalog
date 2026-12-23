package collection

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"
)

// Number of idempotency keys remembered per line.
const keptKeys = 50

type MongoStore struct{ lines *mongo.Collection }

func NewStore(database *mongo.Database) *MongoStore {
	return &MongoStore{lines: database.Collection("user_inventory")}
}

type lineDoc struct {
	ID         bson.ObjectID `bson:"_id"`
	UserID     string        `bson:"user_id"`
	ScryfallID string        `bson:"scryfall_id"`
	Finish     string        `bson:"finish"`
	Condition  string        `bson:"condition"`
	Language   string        `bson:"language"`
	Quantity   int           `bson:"quantity"`
	CreatedAt  time.Time     `bson:"created_at"`
	UpdatedAt  time.Time     `bson:"updated_at"`
	AppliedOps []string      `bson:"applied_ops"`
}

func (d lineDoc) line() Line {
	return Line{
		ID: d.ID.Hex(), UserID: d.UserID, Quantity: d.Quantity,
		Variant:   Variant{ScryfallID: d.ScryfallID, Finish: d.Finish, Condition: d.Condition, Language: d.Language},
		CreatedAt: d.CreatedAt.UTC(), UpdatedAt: d.UpdatedAt.UTC(),
	}
}

func byVariant(userID string, v Variant) bson.D {
	return bson.D{
		{Key: "user_id", Value: userID}, {Key: "scryfall_id", Value: v.ScryfallID}, {Key: "finish", Value: v.Finish},
		{Key: "condition", Value: v.Condition}, {Key: "language", Value: v.Language},
	}
}

// Add increments the quantity and records the key in one atomic write.
func (s *MongoStore) Add(ctx context.Context, l Line, key string) (Line, error) {
	variant := byVariant(l.UserID, l.Variant)
	// A line that already has the key does not match, and the upsert then hits the unique index.
	unapplied := append(slices.Clone(variant), bson.E{Key: "applied_ops", Value: bson.D{{Key: "$ne", Value: key}}})
	update := bson.D{
		{Key: "$inc", Value: bson.D{{Key: "quantity", Value: l.Quantity}}},
		{Key: "$set", Value: bson.D{{Key: "updated_at", Value: l.UpdatedAt}}},
		{Key: "$setOnInsert", Value: bson.D{{Key: "created_at", Value: l.CreatedAt}}},
		{Key: "$push", Value: bson.D{{Key: "applied_ops", Value: bson.D{
			{Key: "$each", Value: bson.A{key}}, {Key: "$slice", Value: -keptKeys},
		}}}},
	}
	for range 5 {
		var d lineDoc
		err := s.lines.FindOneAndUpdate(ctx, unapplied, update,
			options.FindOneAndUpdate().SetUpsert(true).SetReturnDocument(options.After)).Decode(&d)
		if err == nil {
			return d.line(), nil
		}
		if !mongo.IsDuplicateKeyError(err) {
			return Line{}, err
		}
		// Either the key was applied, or another request has just created the line: try again then.
		err = s.lines.FindOne(ctx, variant).Decode(&d)
		if err == nil && slices.Contains(d.AppliedOps, key) {
			return d.line(), nil
		}
		if err != nil && !errors.Is(err, mongo.ErrNoDocuments) {
			return Line{}, err
		}
	}
	return Line{}, errors.New("collection: the line keeps changing")
}

func byID(userID, id string) (bson.D, error) {
	oid, err := bson.ObjectIDFromHex(id)
	if err != nil {
		return nil, ErrNotFound
	}
	return bson.D{{Key: "_id", Value: oid}, {Key: "user_id", Value: userID}}, nil
}

func (s *MongoStore) Get(ctx context.Context, userID, id string) (Line, error) {
	filter, err := byID(userID, id)
	if err != nil {
		return Line{}, err
	}
	return one(s.lines.FindOne(ctx, filter))
}

func (s *MongoStore) Update(ctx context.Context, l Line) (Line, error) {
	filter, err := byID(l.UserID, l.ID)
	if err != nil {
		return Line{}, err
	}
	updated, err := one(s.lines.FindOneAndUpdate(ctx, filter, bson.D{{Key: "$set", Value: bson.D{
		{Key: "quantity", Value: l.Quantity}, {Key: "finish", Value: l.Finish}, {Key: "condition", Value: l.Condition},
		{Key: "language", Value: l.Language}, {Key: "updated_at", Value: l.UpdatedAt},
	}}}, options.FindOneAndUpdate().SetReturnDocument(options.After)))
	if mongo.IsDuplicateKeyError(err) {
		other, err := one(s.lines.FindOne(ctx, byVariant(l.UserID, l.Variant)))
		if err != nil {
			return Line{}, fmt.Errorf("collection: find the existing variant: %w", err)
		}
		return Line{}, VariantExistsError{ID: other.ID}
	}
	return updated, err
}

func one(r *mongo.SingleResult) (Line, error) {
	var d lineDoc
	err := r.Decode(&d)
	if errors.Is(err, mongo.ErrNoDocuments) {
		return Line{}, ErrNotFound
	}
	if err != nil {
		return Line{}, err
	}
	return d.line(), nil
}

func (s *MongoStore) Delete(ctx context.Context, userID, id string) error {
	filter, err := byID(userID, id)
	if err != nil {
		return err
	}
	r, err := s.lines.DeleteOne(ctx, filter)
	if err != nil {
		return err
	}
	if r.DeletedCount == 0 {
		return ErrNotFound
	}
	return nil
}

func (s *MongoStore) List(ctx context.Context, userID string, limit int, after *Position) ([]Line, error) {
	filter := bson.D{{Key: "user_id", Value: userID}}
	if after != nil {
		id, err := bson.ObjectIDFromHex(after.ID)
		if err != nil {
			return nil, fmt.Errorf("%w: cursor", ErrInvalid)
		}
		filter = append(filter, bson.E{Key: "$or", Value: bson.A{
			bson.D{{Key: "updated_at", Value: bson.D{{Key: "$lt", Value: after.UpdatedAt}}}},
			bson.D{{Key: "updated_at", Value: after.UpdatedAt}, {Key: "_id", Value: bson.D{{Key: "$lt", Value: id}}}},
		}})
	}
	return s.find(ctx, filter, options.Find().SetLimit(int64(limit)).
		SetSort(bson.D{{Key: "updated_at", Value: -1}, {Key: "_id", Value: -1}}))
}

func (s *MongoStore) All(ctx context.Context, userID string) ([]Line, error) {
	return s.find(ctx, bson.D{{Key: "user_id", Value: userID}}, options.Find())
}

func (s *MongoStore) find(ctx context.Context, filter bson.D, opt *options.FindOptionsBuilder) ([]Line, error) {
	cur, err := s.lines.Find(ctx, filter, opt.SetProjection(bson.D{{Key: "applied_ops", Value: 0}}))
	if err != nil {
		return nil, err
	}
	var docs []lineDoc
	if err := cur.All(ctx, &docs); err != nil {
		return nil, err
	}
	out := make([]Line, len(docs))
	for i, d := range docs {
		out[i] = d.line()
	}
	return out, nil
}
