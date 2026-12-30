//go:build integration

package games_test

import (
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"slices"
	"sync"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/enginepb"
	"github.com/acarteron/mtg/server/internal/gameclient"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"github.com/acarteron/mtg/server/internal/games"
	"github.com/acarteron/mtg/server/internal/robot"
	"google.golang.org/protobuf/proto"
)

// zombies finds any card: a 2/2.
type zombies struct{}

func (zombies) ByName(_ context.Context, name, _ string) (cards.Resolved, error) {
	return cards.Resolved{Card: cards.Card{Name: name, OracleID: name, TypeLine: "Creature", Power: "2", Toughness: "2"}}, nil
}

// newHorde is a table with the horde program, which must be built: it is optional.
func newHorde(t *testing.T) *table {
	t.Helper()
	if os.Getenv("HORDE_BIN") == "" {
		t.Skip("set HORDE_BIN to run this integration test")
	}
	tb := newTable(t)
	tb.stop()
	tb.horde = tb.socket + ".horde"
	tb.startHorde()
	t.Cleanup(tb.stopHorde)
	tb.start()
	return tb
}

func (t *table) startHorde() {
	t.hordeCmd = exec.Command(os.Getenv("HORDE_BIN"))
	t.hordeCmd.Env = []string{"HORDE_SOCKET=" + t.horde}
	t.must(t.hordeCmd.Start())
}
func (t *table) stopHorde() {
	_ = t.hordeCmd.Process.Kill()
	_ = t.hordeCmd.Wait()
}

func (t *table) against(players int) games.Game {
	t.Helper()
	g, err := t.s.Create(t.ctx, "ann", "key-of-ann", games.New{Name: "Ann", DeckID: "d", Profile: games.Current, Mode: games.Horde, Players: players})
	t.must(err)
	return g
}

// play lets a robot play until the game is over, or `stop` says so.
func (t *table) play(g games.Game, user string, c *gameclient.Client, p *robot.Player, stop func() bool) error {
	for !c.View.Outcome.GetFinished() && !stop() {
		if command := p.Next(c.View); command != nil {
			if err := c.Send(t.ctx, command); err != nil {
				return err
			}
			for {
				m, err := c.Next(t.ctx)
				if err != nil {
					return err
				}
				p.See(m.GetEvent())
				if e := m.GetError(); e != nil {
					return fmt.Errorf("%s: %v refused: %s", user, command, e.Message)
				}
				if m.GetAck().GetClientCmdId() == command.ClientCmdId {
					break
				}
			}
			continue
		}
		m, err := c.Next(t.ctx)
		if err != nil {
			return err
		}
		p.See(m.GetEvent())
	}
	return nil
}

func never() bool { return false }

func TestHorde_AWholeGameAndTheSameAgain(t0 *testing.T) {
	t := newHorde(t0)
	g := t.against(1)
	ann, p := t.sit(g, "ann"), robot.New(1)
	if !slices.Equal(ann.Connected, []uint32{1, 2}) || !ann.View.Players[1].Automatic {
		t.Fatalf("the horde is not there: %v", ann.Connected)
	}
	// Everything stops in the middle of a turn of the horde, then starts again.
	t.must(t.play(g, "ann", ann, p, func() bool { return ann.View.Turn.Number >= 6 && ann.View.Turn.Active == 2 }))
	t.stop()
	t.stopHorde()
	t.startHorde()
	t.start()
	t.must(ann.Reconnect(t.ctx, t.url(g), "ann"))
	t.must(t.play(g, "ann", ann, p, never))

	g, err := t.s.Get(t.ctx, "ann", g.ID)
	t.must(err)
	if g.Status != games.Finished || g.Winner != int(ann.View.Outcome.Winner) || g.Winner == 0 {
		t.Fatalf("%s, winner %d", g.Status, g.Winner)
	}

	// To make proto/golden/horde.frames: every message received, then a new snapshot.
	if file := os.Getenv("RECORD"); file != "" {
		ann.Seq = 0
		t.must(ann.Reconnect(t.ctx, t.url(g), "ann"))
		_, err := ann.Next(t.ctx)
		t.must(err)
		var out []byte
		for _, frame := range ann.Raw {
			out = append(binary.BigEndian.AppendUint32(out, uint32(len(frame))), frame...)
		}
		t.must(os.WriteFile(file, out, 0o644))
	}

	// Played again from the start, the horde does the same things for the same reasons.
	entries, err := t.store.After(t.ctx, g.ID, 0)
	t.must(err)
	engine, horde := games.NewEngine(t.socket), games.NewEngine(t.horde)
	defer engine.Close()
	defer horde.Close()
	state := g.Start
	res, err := engine.Do(t.ctx, &enginepb.Request{Kind: &enginepb.Request_Views{Views: &enginepb.Views{State: state}}})
	t.must(err)
	thought, err := horde.Think(t.ctx, &enginepb.Think{Seat: 2, View: res.Views[1]})
	t.must(err)
	acted, reasons := 0, map[string]bool{}
	for _, e := range entries {
		var apply enginepb.Apply
		t.must(proto.Unmarshal(e.Command, &apply))
		if apply.Seat == 2 {
			acted++
			if !proto.Equal(apply.Command, thought.Command) {
				t.Fatalf("command %d: %v, then %v", e.Seq, apply.Command, thought.Command)
			}
			if a := apply.Command.GetAnnounce(); a != nil {
				reasons[a.Text] = true
			}
		}
		apply.State, apply.View = state, 2
		res, err := engine.Do(t.ctx, &enginepb.Request{Kind: &enginepb.Request_Apply{Apply: &apply}})
		t.must(err)
		state = res.State
		thought, err = horde.Think(t.ctx, &enginepb.Think{Seat: 2, View: res.Views[0], Event: res.Events[1], Memory: thought.Memory})
		t.must(err)
		if string(thought.Memory) != string(e.Memory) {
			t.Fatalf("after %d, it remembers something else", e.Seq)
		}
	}
	if acted < 30 || !reasons["wait"] || len(reasons) < 3 {
		t.Errorf("the horde did %d things, for %v", acted, reasons)
	}
	t.Logf("%d commands, %d turns, won by %d, %v", len(entries), ann.View.Turn.Number, g.Winner, reasons)
}

func TestHorde_ThreePlayersTogether(t0 *testing.T) {
	t := newHorde(t0)
	g := t.against(3)
	if g.Status != games.Waiting {
		t.Fatal("started alone")
	}
	// Two seats for five people.
	var all sync.WaitGroup
	var mu sync.Mutex
	users, full := []string{"ann"}, 0
	for i := range 5 {
		user := fmt.Sprintf("user%d", i)
		all.Go(func() {
			_, err := t.s.Join(t.ctx, user, g.Code, user, "d")
			mu.Lock()
			defer mu.Unlock()
			if err == nil {
				users = append(users, user)
			} else if errors.Is(err, games.ErrFull) {
				full++
			}
		})
	}
	all.Wait()
	g, err := t.s.Get(t.ctx, "ann", g.ID)
	t.must(err)
	if len(users) != 3 || full != 3 || g.Status != games.Active || len(g.Players) != 4 {
		t.Fatalf("%v joined, %d refused, %s", users, full, g.Status)
	}
	for i, p := range g.Players {
		if p.Seat != i+1 {
			t.Fatalf("seats: %+v", g.Players)
		}
	}
	for _, user := range users {
		c := t.sit(g, user)
		all.Go(func() {
			if err := t.play(g, user, c, robot.New(c.Seat), never); err != nil {
				t.Errorf("%s: %v", user, err)
			}
		})
	}
	all.Wait()
	if g, err = t.s.Get(t.ctx, "ann", g.ID); err != nil || g.Status != games.Finished {
		t.Errorf("%s, %v", g.Status, err)
	}
}

func TestHorde_WaitingGame(t0 *testing.T) {
	t := newHorde(t0)
	g := t.against(3)
	if g, err := t.s.Join(t.ctx, "bob", g.Code, "Bob", "d"); err != nil || g.Status != games.Waiting || g.SeatOf("bob") != 2 {
		t.Fatalf("%+v, %v", g.Status, err)
	}
	if err := t.s.Cancel(t.ctx, "bob", g.ID); !errors.Is(err, games.ErrInvalid) {
		t.Errorf("bob removed the game of ann: %v", err)
	}
	t.must(t.s.Cancel(t.ctx, "ann", g.ID))
}

func TestHorde_WithoutItNothingHappens(t0 *testing.T) {
	t := newHorde(t0)
	g := t.against(1)
	ann := t.sit(g, "ann")
	t.stopHorde()
	keep := &pb.Command{ClientCmdId: "keep", Action: &pb.Command_Keep{Keep: &pb.Keep{}}}
	if err := ann.Do(t.ctx, keep); gameclient.Code(err) != pb.ErrorCode_ERROR_CODE_UNAVAILABLE {
		t.Fatalf("got %v", err)
	}
	if entries, err := t.store.After(t.ctx, g.ID, 0); err != nil || len(entries) != 0 {
		t.Fatalf("%d entries, %v", len(entries), err)
	}
	t.startHorde()
	t.must(ann.Do(t.ctx, keep))
	// It plays by itself when its turn comes, but not when nobody watches.
	t.must(ann.Do(t.ctx, &pb.Command{Action: &pb.Command_EndTurn{EndTurn: &pb.EndTurn{}}}))
	t.must(ann.Until(t.ctx, func() bool { return ann.View.Turn.Number == 3 }))
	t.stop()
	t.delay = 300 * time.Millisecond
	t.start()
	t.must(ann.Reconnect(t.ctx, t.url(g), "ann"))
	t.must(ann.Do(t.ctx, &pb.Command{Action: &pb.Command_EndTurn{EndTurn: &pb.EndTurn{}}}))
	ann.Close()
	time.Sleep(time.Second)
	entries, err := t.store.After(t.ctx, g.ID, 0)
	t.must(err)
	last := entries[len(entries)-1]
	if last.Type != "end_turn" || last.ActorID != "ann" {
		t.Errorf("it played alone: %s", last.Type)
	}
}
