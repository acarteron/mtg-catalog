package api

import (
	"context"
	"net/http"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/decks"
)

type Decks interface {
	Create(ctx context.Context, userID, key string, c decks.Content) (decks.View, error)
	Get(ctx context.Context, userID, id string) (decks.View, error)
	Update(ctx context.Context, userID, id string, version int, c decks.Content) (decks.View, error)
	Delete(ctx context.Context, userID, id string) error
	List(ctx context.Context, userID string) ([]decks.Deck, error)
	Import(ctx context.Context, text, lang string) (decks.Imported, error)
}

// Bigger than other bodies: a deck can hold a thousand cards.
const deckBody = 256 << 10

type entryJSON struct {
	ScryfallID string `json:"scryfall_id"`
	Quantity   int    `json:"quantity"`
	Board      string `json:"board"`
}

type deckCardJSON struct {
	entryJSON
	Card *cardJSON `json:"card"`
}

type deckSummaryJSON struct {
	ID        string    `json:"id"`
	Name      string    `json:"name"`
	Format    string    `json:"format"`
	Version   int       `json:"version"`
	Size      int       `json:"size"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

type problemJSON struct {
	Code       string `json:"code"`
	ScryfallID string `json:"scryfall_id,omitempty"`
	Count      int    `json:"count,omitempty"`
	Limit      int    `json:"limit,omitempty"`
}

type deckStatsJSON struct {
	Curve     [8]int         `json:"curve"`
	Types     map[string]int `json:"types"`
	Colors    map[string]int `json:"colors"`
	Total     int64          `json:"total_eur_cents"`
	Estimated int            `json:"estimated_copies"`
	Unpriced  int            `json:"unpriced_copies"`
}

type deckJSON struct {
	deckSummaryJSON
	Cards    []deckCardJSON `json:"cards"`
	Stats    deckStatsJSON  `json:"stats"`
	Problems []problemJSON  `json:"problems"`
}

func toSummary(d decks.Deck) deckSummaryJSON {
	return deckSummaryJSON{
		ID: d.ID, Name: d.Name, Format: d.Format, Version: d.Version, Size: d.Size(), CreatedAt: d.CreatedAt, UpdatedAt: d.UpdatedAt,
	}
}

func toDeckCard(e decks.Entry, card cards.Resolved, known bool) deckCardJSON {
	out := deckCardJSON{entryJSON: entryJSON(e)}
	if known {
		c := toCard(card)
		out.Card = &c
	}
	return out
}

func toDeck(v decks.View) deckJSON {
	s := v.Stats
	out := deckJSON{
		deckSummaryJSON: toSummary(v.Deck), Cards: make([]deckCardJSON, 0, len(v.Entries)), Problems: make([]problemJSON, 0, len(v.Problems)),
		Stats: deckStatsJSON{Curve: s.Curve, Types: s.Types, Colors: s.Colors, Total: s.TotalEUR, Estimated: s.Estimated, Unpriced: s.Unpriced},
	}
	for _, e := range v.Entries {
		card, known := v.Cards[e.ScryfallID]
		out.Cards = append(out.Cards, toDeckCard(e, card, known))
	}
	for _, p := range v.Problems {
		out.Problems = append(out.Problems, problemJSON(p))
	}
	return out
}

type contentJSON struct {
	Name   string      `json:"name"`
	Format string      `json:"format"`
	Cards  []entryJSON `json:"cards"`
}

func (c contentJSON) content() decks.Content {
	out := decks.Content{Name: c.Name, Format: c.Format}
	for _, e := range c.Cards {
		out.Entries = append(out.Entries, decks.Entry(e))
	}
	return out
}

func listDecks(d Decks) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		found, err := d.List(ctx, userID)
		if err != nil {
			fail(w, r, err)
			return
		}
		out := make([]deckSummaryJSON, 0, len(found))
		for _, deck := range found {
			out = append(out, toSummary(deck))
		}
		writeJSON(w, http.StatusOK, map[string]any{"decks": out})
	}
}

func createDeck(d Decks) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		var in contentJSON
		if !decodeUpTo(w, r, &in, deckBody) {
			return
		}
		answerDeck(w, r, func(ctx context.Context) (decks.View, error) {
			return d.Create(ctx, userID, r.Header.Get("Idempotency-Key"), in.content())
		})
	}
}

func getDeck(d Decks) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		answerDeck(w, r, func(ctx context.Context) (decks.View, error) { return d.Get(ctx, userID, r.PathValue("id")) })
	}
}

func updateDeck(d Decks) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		var in struct {
			Version *int `json:"version"`
			contentJSON
		}
		if !decodeUpTo(w, r, &in, deckBody) {
			return
		}
		if in.Version == nil {
			writeError(w, http.StatusBadRequest, "invalid_request", "version is missing")
			return
		}
		answerDeck(w, r, func(ctx context.Context) (decks.View, error) {
			return d.Update(ctx, userID, r.PathValue("id"), *in.Version, in.content())
		})
	}
}

func answerDeck(w http.ResponseWriter, r *http.Request, do func(context.Context) (decks.View, error)) {
	ctx, cancel := context.WithTimeout(r.Context(), 10*time.Second)
	defer cancel()
	v, err := do(ctx)
	if err != nil {
		fail(w, r, err)
		return
	}
	writeJSON(w, http.StatusOK, toDeck(v))
}

func deleteDeck(d Decks) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		if err := d.Delete(ctx, userID, r.PathValue("id")); err != nil {
			fail(w, r, err)
			return
		}
		w.WriteHeader(http.StatusNoContent)
	}
}

func exportDeck(d Decks) userHandler {
	return func(w http.ResponseWriter, r *http.Request, userID string) {
		ctx, cancel := context.WithTimeout(r.Context(), 10*time.Second)
		defer cancel()
		v, err := d.Get(ctx, userID, r.PathValue("id"))
		if err != nil {
			fail(w, r, err)
			return
		}
		writeJSON(w, http.StatusOK, map[string]string{"text": v.Arena()})
	}
}

func importDeck(d Decks) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var in struct {
			Text string `json:"text"`
			Lang string `json:"lang"`
		}
		if !decode(w, r, &in) {
			return
		}
		// Names in other languages than English take longer to find.
		ctx, cancel := context.WithTimeout(r.Context(), 20*time.Second)
		defer cancel()
		found, err := d.Import(ctx, in.Text, in.Lang)
		if err != nil {
			fail(w, r, err)
			return
		}
		rows := make([]deckCardJSON, 0, len(found.Rows))
		for _, row := range found.Rows {
			rows = append(rows, toDeckCard(row.Entry, row.Card, true))
		}
		writeJSON(w, http.StatusOK, map[string]any{"cards": rows, "unknown": append([]string{}, found.Unknown...)})
	}
}
