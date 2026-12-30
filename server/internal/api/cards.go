package api

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net/http"
	"strconv"
	"time"
	"unicode/utf8"

	"github.com/acarteron/mtg/server/internal/auth"
	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/collection"
	"github.com/acarteron/mtg/server/internal/decks"
	"github.com/acarteron/mtg/server/internal/games"
)

type Catalog interface {
	Resolve(ctx context.Context, set, number, lang string) (cards.Resolved, error)
	Search(ctx context.Context, q string, limit int) ([]cards.NameEntry, error)
	Printings(ctx context.Context, oracleID, lang string) ([]cards.Resolved, error)
	Recognize(ctx context.Context, lines []cards.Line, hint string) (cards.Recognition, error)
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
	PrintedType     string      `json:"printed_type_line,omitempty"`
	PrintedText     string      `json:"printed_text,omitempty"`
	Power           string      `json:"power,omitempty"`
	Toughness       string      `json:"toughness,omitempty"`
	Loyalty         string      `json:"loyalty,omitempty"`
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
	PrintedType string      `json:"printed_type_line,omitempty"`
	PrintedText string      `json:"printed_text,omitempty"`
	Power       string      `json:"power,omitempty"`
	Toughness   string      `json:"toughness,omitempty"`
	Loyalty     string      `json:"loyalty,omitempty"`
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
		PrintedType: c.PrintedType, PrintedText: c.PrintedText,
		Power: c.Power, Toughness: c.Toughness, Loyalty: c.Loyalty,
		Images: (*imagesJSON)(c.Images), Faces: []faceJSON{}, Prices: []priceJSON{},
		PricesUpdatedAt: c.UpdatedAt.UTC(),
	}
	for _, f := range c.Faces {
		out.Faces = append(out.Faces, faceJSON{
			Name: f.Name, PrintedName: f.PrintedName, TypeLine: f.TypeLine, ManaCost: f.ManaCost,
			OracleText: f.OracleText, PrintedType: f.PrintedType, PrintedText: f.PrintedText,
			Power: f.Power, Toughness: f.Toughness, Loyalty: f.Loyalty, Images: (*imagesJSON)(f.Images),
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

const maxLines, maxLineLength = 200, 500

func recognizeCard(catalog Catalog) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var in struct {
			Lines []struct {
				Text string  `json:"text"`
				Top  float64 `json:"top"`
			} `json:"lines"`
			Lang string `json:"lang"`
		}
		if !decode(w, r, &in) {
			return
		}
		if in.Lines == nil || len(in.Lines) > maxLines {
			writeError(w, http.StatusBadRequest, "invalid_request", fmt.Sprintf("lines must hold at most %d lines", maxLines))
			return
		}
		lines := make([]cards.Line, len(in.Lines))
		for i, l := range in.Lines {
			if utf8.RuneCountInString(l.Text) > maxLineLength {
				writeError(w, http.StatusBadRequest, "invalid_request", "a line is too long")
				return
			}
			lines[i] = cards.Line{Text: l.Text, Top: l.Top}
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		found, err := catalog.Recognize(ctx, lines, in.Lang)
		if err != nil {
			fail(w, r, err)
			return
		}
		type read struct {
			Set    string `json:"set"`
			Number string `json:"collector_number"`
			Lang   string `json:"lang"`
		}
		out := struct {
			By         cards.Match `json:"matched_by"`
			Read       read        `json:"read"`
			Candidates []cardJSON  `json:"candidates"`
		}{found.By, read(found.Read), make([]cardJSON, 0, len(found.Candidates))}
		for _, c := range found.Candidates {
			out.Candidates = append(out.Candidates, toCard(c))
		}
		writeJSON(w, http.StatusOK, out)
	}
}

func searchCards(catalog Catalog) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		q := r.URL.Query()
		limit, ok := readLimit(w, r, 20, 50)
		if !ok {
			return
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

func listPrintings(catalog Catalog) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		found, err := catalog.Printings(ctx, r.PathValue("oracle_id"), r.URL.Query().Get("lang"))
		if err != nil {
			fail(w, r, err)
			return
		}
		printings := make([]cardJSON, 0, len(found))
		for _, p := range found {
			printings = append(printings, toCard(p))
		}
		writeJSON(w, http.StatusOK, map[string]any{"printings": printings})
	}
}

// readLimit reads the page size, or answers 400.
func readLimit(w http.ResponseWriter, r *http.Request, def, most int) (int, bool) {
	s := r.URL.Query().Get("limit")
	if s == "" {
		return def, true
	}
	n, err := strconv.Atoi(s)
	if err != nil || n < 1 || n > most {
		writeError(w, http.StatusBadRequest, "invalid_request", fmt.Sprintf("limit must be between 1 and %d", most))
		return 0, false
	}
	return n, true
}

// fail answers with the error, and keeps the details of an unexpected one in the log.
func fail(w http.ResponseWriter, r *http.Request, err error) {
	var exists collection.VariantExistsError
	var refused games.NotAllowedError
	switch {
	case errors.As(err, &exists):
		writeJSON(w, http.StatusConflict, map[string]any{"error": map[string]string{
			"code": "variant_exists", "message": err.Error(), "existing_id": exists.ID,
		}})
	case errors.As(err, &refused):
		writeJSON(w, http.StatusBadRequest, map[string]any{"error": map[string]any{
			"code": "cards_not_allowed", "message": err.Error(), "cards": refused.Cards,
		}})
	case errors.Is(err, games.ErrNotFound):
		writeError(w, http.StatusNotFound, "game_not_found", err.Error())
	case errors.Is(err, games.ErrFull):
		writeError(w, http.StatusConflict, "game_full", err.Error())
	case errors.Is(err, games.ErrEngine):
		log.Printf("%s %s: %v", r.Method, r.URL.Path, err)
		writeError(w, http.StatusServiceUnavailable, "engine_unavailable", "the game engine does not answer")
	case errors.Is(err, decks.ErrChanged):
		writeError(w, http.StatusConflict, "deck_changed", err.Error())
	case errors.Is(err, decks.ErrNotFound):
		writeError(w, http.StatusNotFound, "deck_not_found", err.Error())
	case errors.Is(err, collection.ErrNotFound):
		writeError(w, http.StatusNotFound, "item_not_found", err.Error())
	case errors.Is(err, cards.ErrNotFound):
		writeError(w, http.StatusNotFound, "card_not_found", "card not found")
	case errors.Is(err, auth.ErrClosed):
		writeError(w, http.StatusForbidden, "registration_closed", err.Error())
	case errors.Is(err, auth.ErrInvite):
		writeError(w, http.StatusForbidden, "invalid_invite", err.Error())
	case errors.Is(err, auth.ErrResetCode):
		writeError(w, http.StatusForbidden, "invalid_reset_code", err.Error())
	case errors.Is(err, auth.ErrEmailTaken):
		writeError(w, http.StatusConflict, "email_taken", err.Error())
	case errors.Is(err, auth.ErrCredentials):
		writeError(w, http.StatusUnauthorized, "invalid_credentials", err.Error())
	case errors.Is(err, cards.ErrInvalid), errors.Is(err, auth.ErrInvalid), errors.Is(err, collection.ErrInvalid), errors.Is(err, decks.ErrInvalid),
		errors.Is(err, games.ErrInvalid):
		writeError(w, http.StatusBadRequest, "invalid_request", err.Error())
	default:
		log.Printf("%s %s: %v", r.Method, r.URL.Path, err)
		writeError(w, http.StatusInternalServerError, "internal", "internal error")
	}
}

// decode reads the body into dst, or answers 400.
func decode(w http.ResponseWriter, r *http.Request, dst any) bool {
	return decodeUpTo(w, r, dst, 64<<10)
}

func decodeUpTo(w http.ResponseWriter, r *http.Request, dst any, size int64) bool {
	if err := readJSON(w, r, dst, size); err != nil {
		writeError(w, http.StatusBadRequest, "invalid_request", "invalid JSON body: "+err.Error())
		return false
	}
	return true
}

// readJSON reads exactly one JSON value, without unknown fields.
func readJSON(w http.ResponseWriter, r *http.Request, dst any, size int64) error {
	dec := json.NewDecoder(http.MaxBytesReader(w, r.Body, size))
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
