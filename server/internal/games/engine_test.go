package games

import (
	"context"
	"encoding/binary"
	"errors"
	"io"
	"net"
	"path/filepath"
	"sync/atomic"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/enginepb"
	"google.golang.org/protobuf/proto"
)

// answers listens like the engine and hangs up after `each` answers on a connection.
func answers(t *testing.T, path string, each int) (stop func(), connections *atomic.Int32) {
	t.Helper()
	ln, err := net.Listen("unix", path)
	if err != nil {
		t.Fatal(err)
	}
	connections = &atomic.Int32{}
	go func() {
		for {
			c, err := ln.Accept()
			if err != nil {
				return
			}
			connections.Add(1)
			go func() {
				defer c.Close()
				for range each {
					var size [4]byte
					if _, err := io.ReadFull(c, size[:]); err != nil {
						return
					}
					_, _ = io.CopyN(io.Discard, c, int64(binary.BigEndian.Uint32(size[:])))
					data, _ := proto.Marshal(&enginepb.Response{Seq: 7})
					_, _ = c.Write(append(binary.BigEndian.AppendUint32(nil, uint32(len(data))), data...))
				}
			}()
		}
	}()
	return func() { _ = ln.Close() }, connections
}

func TestEngine_ReusesConnectionsAndSurvivesARestart(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	path := filepath.Join(t.TempDir(), "engine.sock")
	e := NewEngine(path)
	defer e.Close()
	ask := func() {
		t.Helper()
		if res, err := e.Do(ctx, &enginepb.Request{}); err != nil || res.Seq != 7 {
			t.Fatalf("got %v, %v", res, err)
		}
	}
	// It starts after the first question.
	go func() {
		time.Sleep(150 * time.Millisecond)
		answers(t, path, 2)
	}()
	ask()
	ask()
	// The idle connection is dead by now.
	ask()
}

func TestEngine_Absent(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 200*time.Millisecond)
	defer cancel()
	for _, path := range []string{"", filepath.Join(t.TempDir(), "none.sock")} {
		if _, err := NewEngine(path).Do(ctx, &enginepb.Request{}); !errors.Is(err, ErrEngine) {
			t.Errorf("%q: %v", path, err)
		}
	}
}

func TestEngine_OneConnectionForQuestionsInARow(t *testing.T) {
	path := filepath.Join(t.TempDir(), "engine.sock")
	stop, connections := answers(t, path, 100)
	defer stop()
	e := NewEngine(path)
	defer e.Close()
	for range 20 {
		if _, err := e.Do(context.Background(), &enginepb.Request{}); err != nil {
			t.Fatal(err)
		}
	}
	if n := connections.Load(); n != 1 {
		t.Errorf("%d connections", n)
	}
}
