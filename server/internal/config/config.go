// Package config reads the API settings from the environment.
package config

import (
	"errors"
	"strconv"
	"strings"
)

var (
	ErrInsecureSecret = errors.New("JWT_SECRET is missing or shorter than 32 characters: set a random one")
	ErrOrigin         = errors.New("CORS_ORIGINS: give exact origins such as https://app.example, not *")
)

// DefaultScryfallAgent names the application, which is what Scryfall asks of the User-Agent.
const DefaultScryfallAgent = "mtg-catalog/0.1"

type Config struct {
	Addr      string
	MongoURI  string
	MongoDB   string
	JWTSecret string
	// InviteCode is asked to register. Empty: registration is closed.
	InviteCode string
	// Origins of the web pages allowed to call the API.
	Origins []string
	// ScryfallAgent identifies this server to Scryfall. Empty: no call is made to Scryfall.
	ScryfallAgent string
	// CardsSyncDays is the number of days between two card imports.
	CardsSyncDays int
	// EngineSocket is where the game engine listens. Empty: no game can be played.
	EngineSocket string
	// HordeSocket is where the horde listens. Empty: that mode is not available.
	HordeSocket string
}

// Load reads the settings through getenv. Everything has a default except the secret.
func Load(getenv func(string) string) (Config, error) {
	get := func(key, def string) string {
		if v := getenv(key); v != "" {
			return v
		}
		return def
	}
	c := Config{
		Addr:         get("API_ADDR", ":8080"),
		MongoURI:     get("MONGO_URI", "mongodb://localhost:27017"),
		MongoDB:      get("MONGO_DB", "mtg"),
		JWTSecret:    strings.TrimSpace(getenv("JWT_SECRET")),
		EngineSocket: getenv("ENGINE_SOCKET"),
		HordeSocket:  getenv("HORDE_SOCKET"),
	}
	c.CardsSyncDays = 7
	if n, err := strconv.Atoi(getenv("CARDS_SYNC_DAYS")); err == nil && n > 0 {
		c.CardsSyncDays = n
	}
	c.ScryfallAgent = strings.TrimSpace(getenv("SCRYFALL_USER_AGENT"))
	// Older .env files hold an example contact that names nobody.
	if c.ScryfallAgent == "" || strings.Contains(c.ScryfallAgent, "you@example.com") {
		c.ScryfallAgent = DefaultScryfallAgent
	}
	if len(c.JWTSecret) < 32 {
		return Config{}, ErrInsecureSecret
	}
	c.InviteCode = strings.TrimSpace(getenv("REGISTRATION_INVITE_CODE"))
	for o := range strings.SplitSeq(getenv("CORS_ORIGINS"), ",") {
		if o = strings.TrimSuffix(strings.TrimSpace(o), "/"); o != "" {
			if strings.Contains(o, "*") {
				return Config{}, ErrOrigin
			}
			c.Origins = append(c.Origins, o)
		}
	}
	return c, nil
}
