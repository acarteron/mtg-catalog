package auth

import (
	"context"
	"errors"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
)

type MongoStore struct{ users *mongo.Collection }

func NewStore(database *mongo.Database) *MongoStore {
	return &MongoStore{users: database.Collection("users")}
}

type userDoc struct {
	ID           bson.ObjectID `bson:"_id"`
	Email        string        `bson:"email"`
	PasswordHash string        `bson:"password_hash"`
	CreatedAt    time.Time     `bson:"created_at"`
}

func (s *MongoStore) CreateUser(ctx context.Context, u User) (User, error) {
	id := bson.NewObjectID()
	_, err := s.users.InsertOne(ctx, userDoc{id, u.Email, u.PasswordHash, u.CreatedAt})
	if mongo.IsDuplicateKeyError(err) {
		return User{}, ErrEmailTaken
	}
	if err != nil {
		return User{}, err
	}
	u.ID = id.Hex()
	return u, nil
}

func (s *MongoStore) UserByEmail(ctx context.Context, email string) (User, error) {
	var d userDoc
	err := s.users.FindOne(ctx, bson.D{{Key: "email", Value: email}}).Decode(&d)
	if errors.Is(err, mongo.ErrNoDocuments) {
		return User{}, ErrUserNotFound
	}
	if err != nil {
		return User{}, err
	}
	return User{ID: d.ID.Hex(), Email: d.Email, PasswordHash: d.PasswordHash, CreatedAt: d.CreatedAt}, nil
}

func (s *MongoStore) SetPassword(ctx context.Context, email, hash string) error {
	r, err := s.users.UpdateOne(ctx, bson.D{{Key: "email", Value: email}},
		bson.D{{Key: "$set", Value: bson.D{{Key: "password_hash", Value: hash}}}})
	if err != nil {
		return err
	}
	if r.MatchedCount == 0 {
		return ErrUserNotFound
	}
	return nil
}
