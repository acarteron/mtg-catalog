package games

import (
	"cmp"
	"context"
	"errors"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"
	"go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"
)

type MongoStore struct{ games, events, snapshots *mongo.Collection }

func NewStore(database *mongo.Database) *MongoStore {
	return &MongoStore{database.Collection("games"), database.Collection("game_events"), database.Collection("game_snapshots")}
}

type gameDoc struct {
	ID        bson.ObjectID `bson:"_id"`
	Code      string        `bson:"code"`
	Creator   string        `bson:"creator"`
	CreateKey string        `bson:"create_key"`
	Mode      string        `bson:"mode"`
	Profile   string        `bson:"rules_profile"`
	Status    string        `bson:"status"`
	Life      int           `bson:"life"`
	// Size is absent from the games made before the horde: two players.
	Size      int         `bson:"size,omitempty"`
	Players   []playerDoc `bson:"players"`
	Start     []byte      `bson:"start,omitempty"`
	Winner    int         `bson:"winner,omitempty"`
	CreatedAt time.Time   `bson:"created_at"`
	UpdatedAt time.Time   `bson:"updated_at"`
}

type playerDoc struct {
	UserID   string `bson:"user_id"`
	Name     string `bson:"name"`
	DeckName string `bson:"deck_name"`
	Seat     int    `bson:"seat"`
	Deck     []byte `bson:"deck"`
}

func (d gameDoc) game() Game {
	g := Game{
		ID: d.ID.Hex(), Code: d.Code, Mode: d.Mode, Profile: d.Profile, Status: d.Status, Life: d.Life, Size: cmp.Or(d.Size, 2), Winner: d.Winner,
		CreatedAt: d.CreatedAt.UTC(), UpdatedAt: d.UpdatedAt.UTC(), Start: d.Start,
	}
	for _, p := range d.Players {
		g.Players = append(g.Players, Player(p))
	}
	return g
}

func (s *MongoStore) Create(ctx context.Context, g Game, key string) (Game, error) {
	doc := gameDoc{
		ID: bson.NewObjectID(), Code: g.Code, Creator: g.Players[0].UserID, CreateKey: key, Mode: g.Mode, Profile: g.Profile,
		Status: g.Status, Life: g.Life, Size: g.Size, Players: playerDocs(g.Players), Start: g.Start, CreatedAt: g.CreatedAt, UpdatedAt: g.UpdatedAt,
	}
	_, err := s.games.InsertOne(ctx, doc)
	if mongo.IsDuplicateKeyError(err) {
		// Or the code is taken, once in millions: the search then finds nothing, and one tries again.
		return one(s.games.FindOne(ctx, bson.D{{Key: "creator", Value: doc.Creator}, {Key: "create_key", Value: key}}))
	}
	if err != nil {
		return Game{}, err
	}
	return doc.game(), nil
}

func playerDocs(players []Player) []playerDoc {
	out := make([]playerDoc, len(players))
	for i, p := range players {
		out[i] = playerDoc(p)
	}
	return out
}

func one(r *mongo.SingleResult) (Game, error) {
	var doc gameDoc
	err := r.Decode(&doc)
	if errors.Is(err, mongo.ErrNoDocuments) {
		return Game{}, ErrNotFound
	}
	return doc.game(), err
}

func (s *MongoStore) Get(ctx context.Context, id string) (Game, error) {
	oid, err := bson.ObjectIDFromHex(id)
	if err != nil {
		return Game{}, ErrNotFound
	}
	return one(s.games.FindOne(ctx, bson.D{{Key: "_id", Value: oid}}))
}

func (s *MongoStore) ByCode(ctx context.Context, code string) (Game, error) {
	return one(s.games.FindOne(ctx, bson.D{{Key: "code", Value: code}}))
}

func waiting(id string) (bson.D, error) {
	oid, err := bson.ObjectIDFromHex(id)
	if err != nil {
		return nil, ErrNotFound
	}
	return bson.D{{Key: "_id", Value: oid}, {Key: "status", Value: Waiting}}, nil
}

func (s *MongoStore) Add(ctx context.Context, id string, players []Player, start []byte, at time.Time) (Game, error) {
	filter, err := waiting(id)
	if err != nil {
		return Game{}, err
	}
	filter = append(filter, bson.E{Key: "players", Value: bson.D{{Key: "$size", Value: players[0].Seat - 1}}},
		bson.E{Key: "players.user_id", Value: bson.D{{Key: "$ne", Value: players[0].UserID}}})
	set := bson.D{{Key: "updated_at", Value: at}}
	if start != nil {
		set = append(set, bson.E{Key: "status", Value: Active}, bson.E{Key: "start", Value: start})
	}
	g, err := one(s.games.FindOneAndUpdate(ctx, filter, bson.D{
		{Key: "$push", Value: bson.D{{Key: "players", Value: bson.D{{Key: "$each", Value: playerDocs(players)}}}}},
		{Key: "$set", Value: set},
	}, options.FindOneAndUpdate().SetReturnDocument(options.After)))
	if !errors.Is(err, ErrNotFound) {
		return g, err
	}
	// Another player was faster, or this one asked twice at the same time.
	g, err = s.Get(ctx, id)
	switch {
	case err != nil || g.SeatOf(players[0].UserID) != 0:
		return g, err
	case g.Status != Waiting:
		return Game{}, ErrFull
	}
	return g, ErrConflict
}

func (s *MongoStore) List(ctx context.Context, userID string, limit int) ([]Game, error) {
	cur, err := s.games.Find(ctx, bson.D{{Key: "players.user_id", Value: userID}}, options.Find().
		SetSort(bson.D{{Key: "updated_at", Value: -1}, {Key: "_id", Value: -1}}).SetLimit(int64(limit)).
		SetProjection(bson.D{{Key: "start", Value: 0}, {Key: "players.deck", Value: 0}}))
	if err != nil {
		return nil, err
	}
	var docs []gameDoc
	if err := cur.All(ctx, &docs); err != nil {
		return nil, err
	}
	out := make([]Game, len(docs))
	for i, d := range docs {
		out[i] = d.game()
	}
	return out, nil
}

func (s *MongoStore) Cancel(ctx context.Context, id string) error {
	filter, err := waiting(id)
	if err != nil {
		return err
	}
	res, err := s.games.DeleteOne(ctx, filter)
	if err == nil && res.DeletedCount == 0 {
		return ErrFull
	}
	return err
}

func (s *MongoStore) Finish(ctx context.Context, id string, winner int, at time.Time) error {
	return s.set(ctx, id, bson.D{{Key: "status", Value: Finished}, {Key: "winner", Value: winner}, {Key: "updated_at", Value: at}})
}

func (s *MongoStore) set(ctx context.Context, id string, fields bson.D) error {
	oid, err := bson.ObjectIDFromHex(id)
	if err != nil {
		return ErrNotFound
	}
	_, err = s.games.UpdateOne(ctx, bson.D{{Key: "_id", Value: oid}}, bson.D{{Key: "$set", Value: fields}})
	return err
}

type entryDoc struct {
	GameID      string    `bson:"game_id"`
	Seq         int64     `bson:"seq"`
	EventID     string    `bson:"event_id"`
	ActorID     string    `bson:"actor_id"`
	ClientCmdID string    `bson:"client_cmd_id"`
	Type        string    `bson:"type"`
	Payload     []byte    `bson:"payload"`
	Digest      string    `bson:"digest"`
	At          time.Time `bson:"ts"`
	Memory      []byte    `bson:"memory,omitempty"`
}

func (s *MongoStore) Append(ctx context.Context, gameID string, e Entry) error {
	_, err := s.events.InsertOne(ctx, entryDoc{
		gameID, int64(e.Seq), e.EventID, e.ActorID, e.ClientCmdID, e.Type, e.Command, e.Digest, e.At, e.Memory,
	})
	if mongo.IsDuplicateKeyError(err) {
		return ErrConflict
	}
	return err
}

func (s *MongoStore) After(ctx context.Context, gameID string, seq uint64) ([]Entry, error) {
	var docs []entryDoc
	err := s.find(ctx, s.events, bson.D{{Key: "game_id", Value: gameID}, {Key: "seq", Value: bson.D{{Key: "$gt", Value: int64(seq)}}}}, nil, &docs)
	out := make([]Entry, len(docs))
	for i, d := range docs {
		out[i] = Entry{uint64(d.Seq), d.EventID, d.ActorID, d.ClientCmdID, d.Type, d.Payload, d.Digest, d.At.UTC(), d.Memory}
	}
	return out, err
}

func (s *MongoStore) Commands(ctx context.Context, gameID string) (map[[2]string]uint64, error) {
	var docs []entryDoc
	err := s.find(ctx, s.events, bson.D{{Key: "game_id", Value: gameID}},
		bson.D{{Key: "seq", Value: 1}, {Key: "actor_id", Value: 1}, {Key: "client_cmd_id", Value: 1}}, &docs)
	out := make(map[[2]string]uint64, len(docs))
	for _, d := range docs {
		out[[2]string{d.ActorID, d.ClientCmdID}] = uint64(d.Seq)
	}
	return out, err
}

func (s *MongoStore) find(ctx context.Context, in *mongo.Collection, filter, fields bson.D, out any) error {
	o := options.Find().SetSort(bson.D{{Key: "seq", Value: 1}})
	if fields != nil {
		o.SetProjection(fields)
	}
	cur, err := in.Find(ctx, filter, o)
	if err != nil {
		return err
	}
	return cur.All(ctx, out)
}

type snapshotDoc struct {
	GameID string    `bson:"game_id"`
	Seq    int64     `bson:"seq"`
	State  []byte    `bson:"state"`
	At     time.Time `bson:"ts"`
	Memory []byte    `bson:"memory,omitempty"`
}

func (s *MongoStore) LastSnapshot(ctx context.Context, gameID string) (Snapshot, bool, error) {
	var doc snapshotDoc
	err := s.snapshots.FindOne(ctx, bson.D{{Key: "game_id", Value: gameID}}, options.FindOne().SetSort(bson.D{{Key: "seq", Value: -1}})).Decode(&doc)
	if errors.Is(err, mongo.ErrNoDocuments) {
		return Snapshot{}, false, nil
	}
	return Snapshot{uint64(doc.Seq), doc.State, doc.Memory}, err == nil, err
}

// SaveSnapshot also removes the older ones: the journal keeps the whole story.
func (s *MongoStore) SaveSnapshot(ctx context.Context, gameID string, snap Snapshot, at time.Time) error {
	if _, err := s.snapshots.InsertOne(ctx, snapshotDoc{gameID, int64(snap.Seq), snap.State, at, snap.Memory}); err != nil {
		return err
	}
	if _, err := s.snapshots.DeleteMany(ctx, bson.D{{Key: "game_id", Value: gameID}, {Key: "seq", Value: bson.D{{Key: "$lt", Value: int64(snap.Seq)}}}}); err != nil {
		return err
	}
	return s.set(ctx, gameID, bson.D{{Key: "updated_at", Value: at}})
}
