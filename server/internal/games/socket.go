package games

import (
	"context"
	"errors"
	"net/http"
	"time"

	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"github.com/coder/websocket"
	"google.golang.org/protobuf/proto"
)

const (
	helloLimit = 10 * time.Second
	maxMessage = 64 << 10
)

// Connect opens the WebSocket of a player and serves it until it ends. An error comes before the
// opening, so it can still be answered in HTTP.
func (s *Service) Connect(w http.ResponseWriter, r *http.Request, userID, gameID string) error {
	loadCtx, cancel := context.WithTimeout(r.Context(), 20*time.Second)
	defer cancel()
	g, err := s.Get(loadCtx, userID, gameID)
	if err != nil {
		return err
	}
	if g.Status == Waiting {
		return ErrNotFound
	}
	if _, err := s.room(loadCtx, g); err != nil {
		return err
	}
	// Pages of other sites are refused by the check of the origin.
	c, err := websocket.Accept(w, r, nil)
	if err != nil {
		return nil // Already answered.
	}
	defer c.CloseNow()
	c.SetReadLimit(maxMessage)
	s.serve(r.Context(), c, g, userID)
	return nil
}

func (s *Service) serve(parent context.Context, c *websocket.Conn, g Game, userID string) {
	ctx, leave := context.WithCancel(parent)
	defer leave()
	helloCtx, cancel := context.WithTimeout(ctx, helloLimit)
	defer cancel()
	first, err := read(helloCtx, c)
	if err != nil || first.GetHello() == nil {
		_ = c.Close(websocket.StatusPolicyViolation, "say hello first")
		return
	}

	p := &player{seat: g.SeatOf(userID), userID: userID, out: make(chan []byte, maxWaiting), leave: leave}
	r, err := s.enter(ctx, g, p, first.GetHello().LastSeq)
	if err != nil {
		_ = c.Close(websocket.StatusTryAgainLater, "try again")
		return
	}
	defer r.quit(p)

	written := make(chan struct{})
	go func() {
		defer close(written)
		defer leave()
		write(ctx, c, p.out, s.PingEvery)
	}()
	for {
		m, err := read(ctx, c)
		if errors.Is(err, errMalformed) {
			r.mu.Lock()
			if r.players[p] {
				r.refuse(p, "", pb.ErrorCode_ERROR_CODE_MALFORMED, "unreadable message")
			}
			r.mu.Unlock()
			continue
		}
		if err != nil {
			break
		}
		if command := m.GetCommand(); command != nil {
			r.command(p, command)
		}
	}
	leave()
	<-written
}

// enter finds the room, which may close just before the player comes in.
func (s *Service) enter(ctx context.Context, g Game, p *player, lastSeq uint64) (*room, error) {
	for {
		r, err := s.room(ctx, g)
		if err != nil {
			return nil, err
		}
		if err := r.join(ctx, p, lastSeq); !errors.Is(err, errClosed) {
			return r, err
		}
		s.forget(r)
	}
}

var errMalformed = errors.New("malformed message")

func read(ctx context.Context, c *websocket.Conn) (*pb.ClientMessage, error) {
	kind, data, err := c.Read(ctx)
	if err != nil {
		return nil, err
	}
	var m pb.ClientMessage
	if kind != websocket.MessageBinary || proto.Unmarshal(data, &m) != nil || m.Kind == nil {
		return nil, errMalformed
	}
	return &m, nil
}

// write sends the messages of the queue until it is closed, and checks that the other side is alive.
func write(ctx context.Context, c *websocket.Conn, out <-chan []byte, pingEvery time.Duration) {
	ping := time.NewTicker(pingEvery)
	defer ping.Stop()
	for {
		var err error
		select {
		case <-ctx.Done():
			return
		case data, open := <-out:
			if !open {
				_ = c.Close(websocket.StatusTryAgainLater, "connect again")
				return
			}
			err = within(ctx, writeLimit, func(ctx context.Context) error { return c.Write(ctx, websocket.MessageBinary, data) })
		case <-ping.C:
			err = within(ctx, pingEvery, c.Ping)
		}
		if err != nil {
			return
		}
	}
}

func within(ctx context.Context, limit time.Duration, do func(context.Context) error) error {
	ctx, cancel := context.WithTimeout(ctx, limit)
	defer cancel()
	return do(ctx)
}
