// Command opponent is a very simple player, to try a game client alone. It needs its own account:
//
//	PASSWORD=... go run ./cmd/opponent -url https://localhost -email bot@example.com -code K7PQ2M
//
// Without -code it creates a game, says its code and waits. With -players 1, it plays alone against the
// horde.
package main

import (
	"bytes"
	"context"
	"crypto/rand"
	"encoding/binary"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"log"
	"net/http"
	"os"
	"os/signal"
	"strings"
	"time"

	"github.com/acarteron/mtg/server/internal/gameclient"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"github.com/acarteron/mtg/server/internal/robot"
)

const deckName = "Opponent"

// Creatures without surprises, that exist since the first editions.
const deckList = `24 Forest
4 Llanowar Elves
4 Grizzly Bears
4 Elvish Archers
4 Scryb Sprites
4 Ironroot Treefolk
4 Craw Wurm
4 Giant Spider
4 War Mammoth
4 Gaea's Liege`

func main() {
	url := flag.String("url", "http://localhost:8080", "address of the server")
	email := flag.String("email", "", "account of the opponent")
	code := flag.String("code", "", "game to join; none: create one")
	profile := flag.String("rules", "current", "rules version of a game created")
	players := flag.Int("players", 0, "create a game against the horde, for so many players")
	delay := flag.Duration("delay", time.Second, "time between two actions")
	record := flag.String("record", "", "file to write every message received to, then a new snapshot")
	flag.Parse()
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt)
	defer stop()
	if err := run(ctx, strings.TrimRight(*url, "/"), *email, os.Getenv("PASSWORD"), *code, *profile, *record, *players, *delay); err != nil {
		log.Fatal(err)
	}
}

type api struct{ url, token string }

func (a *api) call(ctx context.Context, method, path string, in, out any) error {
	body, err := json.Marshal(in)
	if err != nil {
		return err
	}
	if in == nil {
		body = nil
	}
	r, err := http.NewRequestWithContext(ctx, method, a.url+path, bytes.NewReader(body))
	if err != nil {
		return err
	}
	r.Header.Set("Content-Type", "application/json")
	r.Header.Set("Authorization", "Bearer "+a.token)
	r.Header.Set("Idempotency-Key", rand.Text())
	res, err := http.DefaultClient.Do(r)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	data, err := io.ReadAll(res.Body)
	if err != nil {
		return err
	}
	if res.StatusCode != http.StatusOK {
		return fmt.Errorf("%s %s: %s %s", method, path, res.Status, data)
	}
	return json.Unmarshal(data, out)
}

func run(ctx context.Context, url, email, password, code, profile, record string, players int, delay time.Duration) error {
	a := &api{url: url}
	var session struct{ Token string }
	if err := a.call(ctx, "POST", "/api/auth/login", map[string]string{"email": email, "password": password}, &session); err != nil {
		return err
	}
	a.token = session.Token
	deck, err := a.deck(ctx)
	if err != nil {
		return err
	}
	var game struct{ ID, Code, Status string }
	if code != "" {
		err = a.call(ctx, "POST", "/api/games/join", map[string]string{"code": code, "name": deckName, "deck_id": deck}, &game)
	} else {
		in := map[string]any{"name": deckName, "deck_id": deck, "rules_profile": profile}
		if players > 0 {
			in["mode"], in["players"] = "horde", players
		}
		err = a.call(ctx, "POST", "/api/games", in, &game)
	}
	if err != nil {
		return err
	}
	fmt.Println("game", game.Code)
	for game.Status == "waiting" {
		if err := sleep(ctx, 2*time.Second); err != nil {
			return err
		}
		if err := a.call(ctx, "GET", "/api/games/"+game.ID, nil, &game); err != nil {
			return err
		}
	}
	return play(ctx, "ws"+strings.TrimPrefix(url, "http")+"/api/games/"+game.ID+"/socket", a.token, record, delay)
}

// deck finds the deck of the opponent, or makes it.
func (a *api) deck(ctx context.Context) (string, error) {
	var found struct{ Decks []struct{ ID, Name string } }
	if err := a.call(ctx, "GET", "/api/decks", nil, &found); err != nil {
		return "", err
	}
	for _, d := range found.Decks {
		if d.Name == deckName {
			return d.ID, nil
		}
	}
	type entry struct {
		ScryfallID string `json:"scryfall_id"`
		Quantity   int    `json:"quantity"`
		Board      string `json:"board"`
	}
	var list struct {
		Cards   []entry
		Unknown []string
	}
	if err := a.call(ctx, "POST", "/api/decks/import", map[string]string{"text": deckList}, &list); err != nil {
		return "", err
	}
	if len(list.Unknown) > 0 {
		return "", fmt.Errorf("the server does not know %q: is its catalogue imported?", list.Unknown)
	}
	var made struct{ ID string }
	err := a.call(ctx, "POST", "/api/decks", map[string]any{"name": deckName, "format": "casual", "cards": list.Cards}, &made)
	return made.ID, err
}

func play(ctx context.Context, url, token, record string, delay time.Duration) error {
	c, err := gameclient.Dial(ctx, url, token)
	if err != nil {
		return err
	}
	defer func() { c.Close() }()
	var p *robot.Player
	// Sent, and not answered yet. After a cut it is sent again: the server applies it once.
	var pending *pb.Command
	for {
		m, err := c.Next(ctx)
		if err != nil {
			if ctx.Err() != nil {
				return nil
			}
			log.Printf("connection lost, trying again: %v", err)
			for err != nil {
				if sleep(ctx, 2*time.Second) != nil {
					return nil
				}
				if err = c.Reconnect(ctx, url, token); err == nil && pending != nil {
					err = c.Send(ctx, pending)
				}
			}
			continue
		}
		if record == "" {
			c.Raw = nil
		}
		if e := m.GetError(); e != nil {
			return fmt.Errorf("refused: %s %s", e.Code, e.Message)
		}
		if p == nil && c.Seat != 0 {
			p = robot.New(c.Seat)
		}
		if e := m.GetEvent(); e != nil {
			p.See(e)
		}
		if c.View.GetOutcome().GetFinished() {
			fmt.Printf("over at turn %d, won by seat %d\n", c.View.Turn.Number, c.View.Outcome.Winner)
			return save(ctx, c, url, token, record)
		}
		if a := m.GetAck(); a != nil && a.ClientCmdId == pending.GetClientCmdId() {
			pending = nil
		}
		if p == nil || pending != nil {
			continue
		}
		if pending = p.Next(c.View); pending == nil {
			continue
		}
		if sleep(ctx, delay) != nil {
			return nil
		}
		// When it fails, the next read fails too and connects again.
		_ = c.Send(ctx, pending)
	}
}

// save writes each message after its length in 4 bytes, big end first.
func save(ctx context.Context, c *gameclient.Client, url, token, file string) error {
	if file == "" {
		return nil
	}
	c.Seq = 0
	if err := c.Reconnect(ctx, url, token); err != nil {
		return err
	}
	for {
		m, err := c.Next(ctx)
		if err != nil {
			return err
		}
		if m.GetSnapshot() != nil {
			break
		}
	}
	var out []byte
	for _, frame := range c.Raw {
		out = append(binary.BigEndian.AppendUint32(out, uint32(len(frame))), frame...)
	}
	return os.WriteFile(file, out, 0o644)
}

func sleep(ctx context.Context, d time.Duration) error {
	select {
	case <-ctx.Done():
		return ctx.Err()
	case <-time.After(d):
		return nil
	}
}
