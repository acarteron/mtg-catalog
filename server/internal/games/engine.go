package games

import (
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"sync"
	"time"

	"github.com/acarteron/mtg/server/internal/enginepb"
	"google.golang.org/protobuf/proto"
)

const maxFrame = 16 << 20

// Engine asks the Rust process. It holds nothing between two questions, so a question can be asked
// again to another process when the first one dies.
type Engine struct {
	path string
	mu   sync.Mutex
	idle []net.Conn
}

// NewEngine speaks to the engine that listens on the given socket, which may come up later.
func NewEngine(path string) *Engine { return &Engine{path: path} }

func (e *Engine) Do(ctx context.Context, req *enginepb.Request) (*enginepb.Response, error) {
	if e.path == "" {
		return nil, fmt.Errorf("%w: ENGINE_SOCKET is not set", ErrEngine)
	}
	data, err := proto.Marshal(req)
	if err != nil {
		return nil, err
	}
	if len(data) > maxFrame {
		return nil, errors.New("the request is too big for the engine")
	}
	// An idle connection may belong to an engine that is gone.
	for {
		c := e.take()
		if c == nil {
			break
		}
		if res, err := e.ask(ctx, c, data); err == nil {
			return res, nil
		}
	}
	// The engine may be starting again.
	for {
		c, err := (&net.Dialer{}).DialContext(ctx, "unix", e.path)
		if err == nil {
			var res *enginepb.Response
			if res, err = e.ask(ctx, c, data); err == nil {
				return res, nil
			}
		}
		select {
		case <-ctx.Done():
			return nil, fmt.Errorf("%w: %v", ErrEngine, err)
		case <-time.After(100 * time.Millisecond):
		}
	}
}

func (e *Engine) take() net.Conn {
	e.mu.Lock()
	defer e.mu.Unlock()
	if len(e.idle) == 0 {
		return nil
	}
	c := e.idle[len(e.idle)-1]
	e.idle = e.idle[:len(e.idle)-1]
	return c
}

func (e *Engine) ask(ctx context.Context, c net.Conn, data []byte) (*enginepb.Response, error) {
	res, err := exchange(ctx, c, data)
	e.mu.Lock()
	keep := err == nil && len(e.idle) < 8
	if keep {
		e.idle = append(e.idle, c)
	}
	e.mu.Unlock()
	if !keep {
		_ = c.Close()
	}
	return res, err
}

func exchange(ctx context.Context, c net.Conn, data []byte) (*enginepb.Response, error) {
	deadline, _ := ctx.Deadline() // None: the zero time, no limit.
	if err := c.SetDeadline(deadline); err != nil {
		return nil, err
	}
	if _, err := c.Write(append(binary.BigEndian.AppendUint32(nil, uint32(len(data))), data...)); err != nil {
		return nil, err
	}
	var size [4]byte
	if _, err := io.ReadFull(c, size[:]); err != nil {
		return nil, err
	}
	n := binary.BigEndian.Uint32(size[:])
	if n > maxFrame {
		return nil, fmt.Errorf("a frame of %d bytes from the engine", n)
	}
	answer := make([]byte, n)
	if _, err := io.ReadFull(c, answer); err != nil {
		return nil, err
	}
	var res enginepb.Response
	return &res, proto.Unmarshal(answer, &res)
}

// Close drops the idle connections.
func (e *Engine) Close() {
	for c := e.take(); c != nil; c = e.take() {
		_ = c.Close()
	}
}
