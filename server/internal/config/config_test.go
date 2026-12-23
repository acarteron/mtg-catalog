package config_test

import (
	"testing"

	"github.com/acarteron/mtg/server/internal/config"
)

const secret = "a-long-random-secret-for-tests-only"

func load(vars map[string]string) (config.Config, error) {
	return config.Load(func(k string) string { return vars[k] })
}

func TestLoad_Defaults(t *testing.T) {
	c, err := load(map[string]string{"JWT_SECRET": secret})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	want := config.Config{
		Addr:          ":8080",
		MongoURI:      "mongodb://localhost:27017",
		MongoDB:       "mtg",
		JWTSecret:     secret,
		ScryfallAgent: config.DefaultScryfallAgent,
	}
	if c != want {
		t.Fatalf("got %+v want %+v", c, want)
	}
}

func TestLoad_ReadsEnvironment(t *testing.T) {
	c, err := load(map[string]string{
		"API_ADDR": ":9", "MONGO_URI": "mongodb://m", "MONGO_DB": "d", "JWT_SECRET": secret,
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	want := config.Config{Addr: ":9", MongoURI: "mongodb://m", MongoDB: "d", JWTSecret: secret, ScryfallAgent: config.DefaultScryfallAgent}
	if c != want {
		t.Fatalf("got %+v want %+v", c, want)
	}
}

func TestLoad_RefusesMissingOrExampleSecret(t *testing.T) {
	for _, v := range []string{"", "   ", "dev-change-me", "change-me", " change-me "} {
		if _, err := load(map[string]string{"JWT_SECRET": v}); err == nil {
			t.Errorf("secret %q: expected error", v)
		}
	}
}

func TestLoad_ScryfallAgent_NamesTheAppByDefault(t *testing.T) {
	for v, want := range map[string]string{
		"":           config.DefaultScryfallAgent,
		"my-app/2.0": "my-app/2.0",
		// The example of older .env files names nobody.
		"mtg-app/0.1 (self-hosted; contact: you@example.com)": config.DefaultScryfallAgent,
	} {
		c, err := load(map[string]string{"JWT_SECRET": secret, "SCRYFALL_USER_AGENT": v})
		if err != nil || c.ScryfallAgent != want {
			t.Errorf("%q: got %q, %v", v, c.ScryfallAgent, err)
		}
	}
}
