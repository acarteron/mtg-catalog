package config_test

import (
	"reflect"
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
		CardsSyncDays: 7,
	}
	if !reflect.DeepEqual(c, want) {
		t.Fatalf("got %+v want %+v", c, want)
	}
}

func TestLoad_ReadsEnvironment(t *testing.T) {
	c, err := load(map[string]string{
		"API_ADDR": ":9", "MONGO_URI": "mongodb://m", "MONGO_DB": "d", "JWT_SECRET": secret,
		"ENGINE_SOCKET": "/s", "HORDE_SOCKET": "/h",
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	want := config.Config{Addr: ":9", MongoURI: "mongodb://m", MongoDB: "d", EngineSocket: "/s", HordeSocket: "/h", JWTSecret: secret, ScryfallAgent: config.DefaultScryfallAgent, CardsSyncDays: 7}
	if !reflect.DeepEqual(c, want) {
		t.Fatalf("got %+v want %+v", c, want)
	}
}

func TestLoad_RefusesMissingOrExampleSecret(t *testing.T) {
	for _, v := range []string{"", "   ", "dev-change-me", "change-me", " change-me ", "too-short-to-be-random"} {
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

func TestLoad_CardsSyncDays_InvalidValuesFallBack(t *testing.T) {
	for v, want := range map[string]int{"1": 1, "30": 30, "0": 7, "-1": 7, "x": 7, "": 7} {
		c, err := load(map[string]string{"JWT_SECRET": secret, "CARDS_SYNC_DAYS": v})
		if err != nil || c.CardsSyncDays != want {
			t.Errorf("%q: got %d, %v", v, c.CardsSyncDays, err)
		}
	}
}

func TestLoad_AccountsAndOrigins(t *testing.T) {
	c, err := load(map[string]string{
		"JWT_SECRET": secret, "REGISTRATION_INVITE_CODE": " code ", "CORS_ORIGINS": "https://a.example, https://b.example/,",
	})
	if err != nil {
		t.Fatal(err)
	}
	if c.InviteCode != "code" || !reflect.DeepEqual(c.Origins, []string{"https://a.example", "https://b.example"}) {
		t.Fatalf("got %+v", c)
	}
	if _, err := load(map[string]string{"JWT_SECRET": secret, "CORS_ORIGINS": "*"}); err == nil {
		t.Fatal("a wildcard origin must be refused")
	}
}
