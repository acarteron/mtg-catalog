// Package cards holds the card catalogue and its import from Scryfall.
package cards

import (
	"encoding/json"
	"fmt"
	"strconv"
	"strings"
	"time"
)

// Card is one printing in one language, as stored in cards_cache.
type Card struct {
	ScryfallID      string  `bson:"scryfall_id"`
	OracleID        string  `bson:"oracle_id"`
	Name            string  `bson:"name"`
	PrintedName     string  `bson:"printed_name,omitempty"`
	Set             string  `bson:"set"`
	SetName         string  `bson:"set_name"`
	Rarity          string  `bson:"rarity"`
	Layout          string  `bson:"layout"`
	ReleasedAt      string  `bson:"released_at"` // 2006-01-02
	Digital         bool    `bson:"digital,omitempty"`
	Rank            *int    `bson:"edhrec_rank,omitempty"` // popularity, 1 is the most played
	CollectorNumber string  `bson:"collector_number"`
	Lang            string  `bson:"lang"`
	ManaValue       float64 `bson:"cmc"`
	ManaCost        string  `bson:"mana_cost,omitempty"`
	TypeLine        string  `bson:"type_line"`
	OracleText      string  `bson:"oracle_text,omitempty"`
	// Type and text as written on this printing. Empty in English: the current wording is above.
	PrintedType   string   `bson:"printed_type_line,omitempty"`
	PrintedText   string   `bson:"printed_text,omitempty"`
	Power         string   `bson:"power,omitempty"`
	Toughness     string   `bson:"toughness,omitempty"`
	Loyalty       string   `bson:"loyalty,omitempty"`
	Colors        []string `bson:"colors,omitempty"`
	ColorIdentity []string `bson:"color_identity"`
	Keywords      []string `bson:"keywords"`
	Finishes      []string `bson:"finishes"`
	// Formats where the card is legal, restricted or banned. Any other format: not legal.
	Legalities map[string]string `bson:"legalities"`
	// Nil when each face has its own images.
	Images *Images `bson:"image_uris,omitempty"`
	Faces  []Face  `bson:"card_faces,omitempty"`
	Prices Prices  `bson:"prices"`
	// Date of the Scryfall file: how fresh the prices are.
	UpdatedAt time.Time `bson:"updated_at"`
}

type Face struct {
	Name        string   `bson:"name" json:"name"`
	PrintedName string   `bson:"printed_name,omitempty" json:"printed_name"`
	TypeLine    string   `bson:"type_line,omitempty" json:"type_line"`
	ManaCost    string   `bson:"mana_cost,omitempty" json:"mana_cost"`
	OracleText  string   `bson:"oracle_text,omitempty" json:"oracle_text"`
	PrintedType string   `bson:"printed_type_line,omitempty" json:"printed_type_line"`
	PrintedText string   `bson:"printed_text,omitempty" json:"printed_text"`
	Power       string   `bson:"power,omitempty" json:"power"`
	Toughness   string   `bson:"toughness,omitempty" json:"toughness"`
	Loyalty     string   `bson:"loyalty,omitempty" json:"loyalty"`
	Colors      []string `bson:"colors,omitempty" json:"colors"`
	Images      *Images  `bson:"image_uris,omitempty" json:"image_uris"`
}

type Images struct {
	Small  string `bson:"small,omitempty" json:"small"`
	Normal string `bson:"normal,omitempty" json:"normal"`
	Large  string `bson:"large,omitempty" json:"large"`
}

// Prices are in cents. Nil: Scryfall has no price.
type Prices struct {
	EUR       *int64 `bson:"eur"`
	EURFoil   *int64 `bson:"eur_foil"`
	USD       *int64 `bson:"usd"`
	USDFoil   *int64 `bson:"usd_foil"`
	USDEtched *int64 `bson:"usd_etched"`
}

// FromScryfall reads a Scryfall card object. A card that could not be identified later is refused.
func FromScryfall(data []byte) (Card, error) {
	var in struct {
		ID              string             `json:"id"`
		OracleID        string             `json:"oracle_id"`
		Name            string             `json:"name"`
		PrintedName     string             `json:"printed_name"`
		Set             string             `json:"set"`
		SetName         string             `json:"set_name"`
		Rarity          string             `json:"rarity"`
		Layout          string             `json:"layout"`
		ReleasedAt      string             `json:"released_at"`
		Digital         bool               `json:"digital"`
		Rank            *int               `json:"edhrec_rank"`
		CollectorNumber string             `json:"collector_number"`
		Lang            string             `json:"lang"`
		CMC             float64            `json:"cmc"`
		ManaCost        string             `json:"mana_cost"`
		TypeLine        string             `json:"type_line"`
		OracleText      string             `json:"oracle_text"`
		PrintedType     string             `json:"printed_type_line"`
		PrintedText     string             `json:"printed_text"`
		Power           string             `json:"power"`
		Toughness       string             `json:"toughness"`
		Loyalty         string             `json:"loyalty"`
		Colors          []string           `json:"colors"`
		ColorIdentity   []string           `json:"color_identity"`
		Keywords        []string           `json:"keywords"`
		Finishes        []string           `json:"finishes"`
		Legalities      map[string]string  `json:"legalities"`
		Images          *Images            `json:"image_uris"`
		Prices          map[string]*string `json:"prices"`
		Faces           []struct {
			Face
			OracleID string  `json:"oracle_id"`
			CMC      float64 `json:"cmc"`
		} `json:"card_faces"`
	}
	if err := json.Unmarshal(data, &in); err != nil {
		return Card{}, err
	}
	c := Card{
		ScryfallID: in.ID, OracleID: in.OracleID, Name: in.Name, PrintedName: in.PrintedName,
		Set: strings.ToLower(in.Set), CollectorNumber: in.CollectorNumber, Lang: strings.ToLower(in.Lang),
		SetName: in.SetName, Rarity: in.Rarity, Layout: in.Layout, ReleasedAt: in.ReleasedAt, Digital: in.Digital, Rank: in.Rank,
		ManaValue: in.CMC, ManaCost: in.ManaCost, TypeLine: in.TypeLine, OracleText: in.OracleText,
		PrintedType: in.PrintedType, PrintedText: in.PrintedText,
		Power: in.Power, Toughness: in.Toughness, Loyalty: in.Loyalty,
		Colors: in.Colors, ColorIdentity: in.ColorIdentity, Keywords: in.Keywords, Finishes: in.Finishes,
		Legalities: map[string]string{}, Images: in.Images,
	}
	for _, f := range in.Faces {
		c.Faces = append(c.Faces, f.Face)
	}
	// Reversible cards carry these on their faces only.
	if c.OracleID == "" && len(in.Faces) > 0 {
		c.OracleID = in.Faces[0].OracleID
		c.ManaValue = in.Faces[0].CMC
		if c.TypeLine == "" {
			c.TypeLine = in.Faces[0].TypeLine
		}
	}
	for _, f := range []struct{ name, value string }{
		{"id", c.ScryfallID}, {"oracle_id", c.OracleID}, {"name", c.Name},
		{"set", c.Set}, {"collector_number", c.CollectorNumber}, {"lang", c.Lang},
	} {
		if f.value == "" {
			return Card{}, fmt.Errorf("card %q: no %s", in.ID, f.name)
		}
	}
	for format, status := range in.Legalities {
		if status != "not_legal" {
			c.Legalities[format] = status
		}
	}
	for key, dst := range map[string]**int64{
		"eur": &c.Prices.EUR, "eur_foil": &c.Prices.EURFoil,
		"usd": &c.Prices.USD, "usd_foil": &c.Prices.USDFoil, "usd_etched": &c.Prices.USDEtched,
	} {
		if s := in.Prices[key]; s != nil {
			n, err := ParseCents(*s)
			if err != nil {
				return Card{}, fmt.Errorf("card %q: price %s: %w", in.ID, key, err)
			}
			*dst = &n
		}
	}
	return c, nil
}

// ParseCents reads a decimal amount exactly: "1.7" is 170.
func ParseCents(s string) (int64, error) {
	units, decimals, dot := strings.Cut(s, ".")
	if units == "" || len(decimals) > 2 || (dot && decimals == "") {
		return 0, fmt.Errorf("invalid amount %q", s)
	}
	n, err := strconv.ParseUint(units+(decimals + "00")[:2], 10, 63)
	if err != nil {
		return 0, fmt.Errorf("invalid amount %q", s)
	}
	return int64(n), nil
}
