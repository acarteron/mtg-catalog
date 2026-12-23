package api

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"log"
	"net/http"
	"strconv"
	"time"

	"github.com/acarteron/mtg/server/internal/auth"
	"github.com/acarteron/mtg/server/internal/cards"
)

type Catalog interface {
	Resolve(ctx context.Context, set, number, lang string) (cards.Resolved, error)
	Search(ctx context.Context, q string, limit int) ([]cards.NameEntry, error)
}

// The JSON types below follow openapi.yaml, which is the contract.

type cardJSON struct {
	ScryfallID      string      `json:"scryfall_id"`
	OracleID        string      `json:"oracle_id"`
	Name            string      `json:"name"`
	PrintedName     string      `json:"printed_name,omitempty"`
	Set             string      `json:"set"`
	SetName         string      `json:"set_name"`
	CollectorNumber string      `json:"collector_number"`
	Lang            string      `json:"lang"`
	Rarity          string      `json:"rarity"`
	TypeLine        string      `json:"type_line"`
	ManaCost        string      `json:"mana_cost"`
	OracleText      string      `json:"oracle_text"`
	Images          *imagesJSON `json:"images"`
	Faces           []faceJSON  `json:"faces"`
	Prices          []priceJSON `json:"prices"`
	PricesUpdatedAt time.Time   `json:"prices_updated_at"`
}

type faceJSON struct {
	Name        string      `json:"name"`
	PrintedName string      `json:"printed_name,omitempty"`
	TypeLine    string      `json:"type_line"`
	ManaCost    string      `json:"mana_cost"`
	OracleText  string      `json:"oracle_text"`
	Images      *imagesJSON `json:"images"`
}

type imagesJSON struct {
	Small  string `json:"small"`
	Normal string `json:"normal"`
	Large  string `json:"large"`
}

type priceJSON struct {
	Finish    string `json:"finish"`
	EURCents  *int64 `json:"eur_cents"`
	Estimated bool   `json:"estimated"`
}

type nameJSON struct {
	OracleID   string `json:"oracle_id"`
	ScryfallID string `json:"scryfall_id"`
	Name       string `json:"name"`
	TypeLine   string `json:"type_line"`
	ManaCost   string `json:"mana_cost"`
	Image      string `json:"image"`
}

func toCard(r cards.Resolved) cardJSON {
	c := r.Card
	out := cardJSON{
		ScryfallID: c.ScryfallID, OracleID: c.OracleID, Name: c.Name, PrintedName: c.PrintedName,
		Set: c.Set, SetName: c.SetName, CollectorNumber: c.CollectorNumber, Lang: c.Lang, Rarity: c.Rarity,
		TypeLine: c.TypeLine, ManaCost: c.ManaCost, OracleText: c.OracleText,
		Images: (*imagesJSON)(c.Images), Faces: []faceJSON{}, Prices: []priceJSON{},
		PricesUpdatedAt: c.UpdatedAt.UTC(),
	}
	for _, f := range c.Faces {
		out.Faces = append(out.Faces, faceJSON{
			Name: f.Name, PrintedName: f.PrintedName, TypeLine: f.TypeLine, ManaCost: f.ManaCost,
			OracleText: f.OracleText, Images: (*imagesJSON)(f.Images),
		})
	}
	for _, p := range r.Prices {
		out.Prices = append(out.Prices, priceJSON{Finish: p.Finish, EURCents: p.EUR, Estimated: p.Estimated})
	}
	return out
}

func resolveCard(catalog Catalog) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var in struct {
			Set             string `json:"set"`
			CollectorNumber string `json:"collector_number"`
			Lang            string `json:"lang"`
		}
		if !decode(w, r, &in) {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		found, err := catalog.Resolve(ctx, in.Set, in.CollectorNumber, in.Lang)
		if err != nil {
			fail(w, r, err)
			return
		}
		writeJSON(w, http.StatusOK, struct {
			Card         cardJSON `json:"card"`
			LangFallback bool     `json:"lang_fallback"`
		}{toCard(found), found.LangFallback})
	}
}

func searchCards(catalog Catalog) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		q := r.URL.Query()
		limit := 20
		if s := q.Get("limit"); s != "" {
			n, err := strconv.Atoi(s)
			if err != nil || n < 1 || n > 50 {
				writeError(w, http.StatusBadRequest, "invalid_request", "limit must be between 1 and 50")
				return
			}
			limit = n
		}
		if len(q.Get("q")) > 800 {
			writeError(w, http.StatusBadRequest, "invalid_request", "q is too long")
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		found, err := catalog.Search(ctx, q.Get("q"), limit)
		if err != nil {
			fail(w, r, err)
			return
		}
		results := make([]nameJSON, 0, len(found))
		for _, n := range found {
			results = append(results, nameJSON{n.OracleID, n.ScryfallID, n.Name, n.TypeLine, n.ManaCost, n.Image})
		}
		writeJSON(w, http.StatusOK, map[string]any{"results": results})
	}
}

// fail answers with the error, and keeps the details of an unexpected one in the log.
func fail(w http.ResponseWriter, r *http.Request, err error) {
	switch {
	case errors.Is(err, cards.ErrNotFound):
		writeError(w, http.StatusNotFound, "card_not_found", "no card with this set and number")
	case errors.Is(err, auth.ErrClosed):
		writeError(w, http.StatusForbidden, "registration_closed", err.Error())
	case errors.Is(err, auth.ErrInvite):
		writeError(w, http.StatusForbidden, "invalid_invite", err.Error())
	case errors.Is(err, auth.ErrEmailTaken):
		writeError(w, http.StatusConflict, "email_taken", err.Error())
	case errors.Is(err, auth.ErrCredentials):
		writeError(w, http.StatusUnauthorized, "invalid_credentials", err.Error())
	case errors.Is(err, cards.ErrInvalid), errors.Is(err, auth.ErrInvalid):
		writeError(w, http.StatusBadRequest, "invalid_request", err.Error())
	default:
		log.Printf("%s %s: %v", r.Method, r.URL.Path, err)
		writeError(w, http.StatusInternalServerError, "internal", "internal error")
	}
}

// decode reads the body into dst, or answers 400.
func decode(w http.ResponseWriter, r *http.Request, dst any) bool {
	if err := readJSON(w, r, dst); err != nil {
		writeError(w, http.StatusBadRequest, "invalid_request", "invalid JSON body: "+err.Error())
		return false
	}
	return true
}

// readJSON reads exactly one JSON value, without unknown fields.
func readJSON(w http.ResponseWriter, r *http.Request, dst any) error {
	dec := json.NewDecoder(http.MaxBytesReader(w, r.Body, 64<<10))
	dec.DisallowUnknownFields()
	if err := dec.Decode(dst); err != nil {
		return err
	}
	if _, err := dec.Token(); !errors.Is(err, io.EOF) {
		return errors.New("one JSON value expected")
	}
	return nil
}

func writeJSON(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(v)
}

func writeError(w http.ResponseWriter, status int, code, message string) {
	writeJSON(w, status, map[string]any{"error": map[string]string{"code": code, "message": message}})
}
