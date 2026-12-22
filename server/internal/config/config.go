// Package config reads the API settings from the environment.
package config

import (
	"errors"
	"strings"
)

var ErrInsecureSecret = errors.New("JWT_SECRET is missing or is an example value: set a random one")

type Config struct {
	Addr      string
	MongoURI  string
	MongoDB   string
	JWTSecret string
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
		Addr:      get("API_ADDR", ":8080"),
		MongoURI:  get("MONGO_URI", "mongodb://localhost:27017"),
		MongoDB:   get("MONGO_DB", "mtg"),
		JWTSecret: strings.TrimSpace(getenv("JWT_SECRET")),
	}
	switch c.JWTSecret {
	case "", "dev-change-me", "change-me":
		return Config{}, ErrInsecureSecret
	}
	return c, nil
}
