package api

import (
	"context"
	"net/http"
	"time"

	"github.com/acarteron/mtg/server/internal/collection"
)

type Collection interface {
	Add(ctx context.Context, userID, key string, a collection.Addition) (collection.Item, error)
	Update(ctx context.Context, userID, id string, c collection.Change) (collection.Item, error)
	Delete(ctx context.Context, userID, id string) error
	List(ctx context.Context, userID string, limit int, cursor string) ([]collection.Item, string, error)
	Value(ctx context.Context, userID string) (collection.Value, error)
}

type itemJSON struct {
	ID         string    `json:"id"`
	ScryfallID string    `json:"scryfall_id"`
	Quantity   int       `json:"quantity"`
	Condition  string    `json:"condition"`
	Finish     string    `json:"finish"`
	Language   string    `json:"language"`
	Price      priceJSON `json:"price"`
	Card       *cardJSON `json:"card"`
	CreatedAt  time.Time `json:"created_at"`
	UpdatedAt  time.Time `json:"updated_at"`
}

func toItem(i collection.Item) itemJSON {
	out := itemJSON{
		ID: i.ID, ScryfallID: i.ScryfallID, Quantity: i.Quantity,
		Condition: i.Condition, Finish: i.Finish, Language: i.Language,
		Price:     priceJSON{Finish: i.Price.Finish, EURCents: i.Price.EUR, Estimated: i.Price.Estimated},
		CreatedAt: i.CreatedAt, UpdatedAt: i.UpdatedAt,
	}
	if i.Card != nil {
		c := toCard(*i.Card)
		out.Card = &c
	}
	return out
}

func listCollection(c Collection) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		limit, ok := readLimit(w, r, 50, 200)
		if !ok {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 10*time.Second)
		defer cancel()
		found, next, err := c.List(ctx, userID, limit, r.URL.Query().Get("cursor"))
		if err != nil {
			fail(w, r, err)
			return
		}
		out := struct {
			Items []itemJSON `json:"items"`
			Next  *string    `json:"next_cursor"`
		}{Items: make([]itemJSON, 0, len(found))}
		for _, i := range found {
			out.Items = append(out.Items, toItem(i))
		}
		if next != "" {
			out.Next = &next
		}
		writeJSON(w, http.StatusOK, out)
	}
}

func addToCollection(c Collection) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		var in struct {
			ScryfallID string `json:"scryfall_id"`
			Quantity   int    `json:"quantity"`
			Condition  string `json:"condition"`
			Finish     string `json:"finish"`
			Language   string `json:"language"`
		}
		if !decode(w, r, &in) {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		item, err := c.Add(ctx, userID, r.Header.Get("Idempotency-Key"), collection.Addition(in))
		if err != nil {
			fail(w, r, err)
			return
		}
		writeJSON(w, http.StatusOK, toItem(item))
	}
}

func updateItem(c Collection) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		var in struct {
			Quantity  *int    `json:"quantity"`
			Condition *string `json:"condition"`
			Finish    *string `json:"finish"`
			Language  *string `json:"language"`
		}
		if !decode(w, r, &in) {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		item, err := c.Update(ctx, userID, r.PathValue("id"), collection.Change(in))
		if err != nil {
			fail(w, r, err)
			return
		}
		writeJSON(w, http.StatusOK, toItem(item))
	}
}

func deleteItem(c Collection) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		if err := c.Delete(ctx, userID, r.PathValue("id")); err != nil {
			fail(w, r, err)
			return
		}
		w.WriteHeader(http.StatusNoContent)
	}
}

func collectionValue(c Collection) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		ctx, cancel := context.WithTimeout(r.Context(), 20*time.Second)
		defer cancel()
		v, err := c.Value(ctx, userID)
		if err != nil {
			fail(w, r, err)
			return
		}
		writeJSON(w, http.StatusOK, struct {
			Total     int64 `json:"total_eur_cents"`
			Copies    int   `json:"copies"`
			Estimated int   `json:"estimated_copies"`
			Unpriced  int   `json:"unpriced_copies"`
		}{v.TotalEUR, v.Copies, v.Estimated, v.Unpriced})
	}
}
