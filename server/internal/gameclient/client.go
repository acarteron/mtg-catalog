// Package gameclient is the smallest client of a game: it follows the state and sends commands. The
// tests use it, and it shows what a real client has to do.
package gameclient

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"net/http"
	"slices"

	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"github.com/coder/websocket"
	"google.golang.org/protobuf/proto"
)

type Client struct {
	Seat      uint32
	Seq       uint64
	View      *pb.View
	Connected []uint32
	// Raw holds every frame received.
	Raw [][]byte

	conn *websocket.Conn
}

// Dial connects to the socket of a game, such as wss://host/api/games/ID/socket.
func Dial(ctx context.Context, url, token string) (*Client, error) {
	c := &Client{}
	return c, c.connect(ctx, url, token)
}

func (c *Client) connect(ctx context.Context, url, token string) error {
	conn, _, err := websocket.Dial(ctx, url, &websocket.DialOptions{HTTPHeader: http.Header{"Authorization": {"Bearer " + token}}})
	if err != nil {
		return err
	}
	conn.SetReadLimit(16 << 20)
	c.conn = conn
	return c.write(ctx, &pb.ClientMessage{Kind: &pb.ClientMessage_Hello{Hello: &pb.Hello{LastSeq: c.Seq}}})
}

// Reconnect opens a new connection and asks for what was missed.
func (c *Client) Reconnect(ctx context.Context, url, token string) error {
	c.Close()
	return c.connect(ctx, url, token)
}

func (c *Client) Close() {
	if c.conn != nil {
		_ = c.conn.CloseNow()
	}
}

func (c *Client) write(ctx context.Context, m *pb.ClientMessage) error {
	data, err := proto.Marshal(m)
	if err != nil {
		return err
	}
	return c.conn.Write(ctx, websocket.MessageBinary, data)
}

// Next waits for a message, and applies it.
func (c *Client) Next(ctx context.Context) (*pb.ServerMessage, error) {
	_, data, err := c.conn.Read(ctx)
	if err != nil {
		return nil, err
	}
	c.Raw = append(c.Raw, data)
	var m pb.ServerMessage
	if err := proto.Unmarshal(data, &m); err != nil {
		return nil, err
	}
	switch k := m.Kind.(type) {
	case *pb.ServerMessage_Snapshot:
		c.Seat, c.Seq, c.View = k.Snapshot.You, k.Snapshot.Seq, k.Snapshot.View
	case *pb.ServerMessage_Event:
		if k.Event.Seq != c.Seq+1 {
			return nil, fmt.Errorf("event %d after %d", k.Event.Seq, c.Seq)
		}
		c.Seq = k.Event.Seq
		Follow(c.View, k.Event)
	case *pb.ServerMessage_Presence:
		c.Connected = k.Presence.Connected
	}
	return &m, nil
}

// Until reads until something is true.
func (c *Client) Until(ctx context.Context, ok func() bool) error {
	for !ok() {
		if _, err := c.Next(ctx); err != nil {
			return err
		}
	}
	return nil
}

// Refused is the answer to a command that was not applied.
type Refused struct {
	Code    pb.ErrorCode
	Message string
}

func (r Refused) Error() string { return r.Code.String() + ": " + r.Message }

// Send sends a command without waiting. Without an id, the command gets one.
func (c *Client) Send(ctx context.Context, command *pb.Command) error {
	if command.ClientCmdId == "" {
		command.ClientCmdId = rand.Text()
	}
	return c.write(ctx, &pb.ClientMessage{Kind: &pb.ClientMessage_Command{Command: command}})
}

// Do sends a command and waits for its answer.
func (c *Client) Do(ctx context.Context, command *pb.Command) error {
	if err := c.Send(ctx, command); err != nil {
		return err
	}
	for {
		m, err := c.Next(ctx)
		if err != nil {
			return err
		}
		if a := m.GetAck(); a != nil && a.ClientCmdId == command.ClientCmdId {
			return nil
		}
		if e := m.GetError(); e != nil && (e.ClientCmdId == command.ClientCmdId || e.ClientCmdId == "") {
			return Refused{e.Code, e.Message}
		}
	}
}

// Follow applies an event to a view.
func Follow(v *pb.View, e *pb.Event) {
	v.Objects = slices.DeleteFunc(v.Objects, func(o *pb.Object) bool { return slices.Contains(e.Gone, o.Id) })
	for _, o := range e.Objects {
		i, found := slices.BinarySearchFunc(v.Objects, o.Id, func(o *pb.Object, id uint32) int { return int(o.Id) - int(id) })
		if found {
			v.Objects[i] = o
		} else {
			v.Objects = slices.Insert(v.Objects, i, o)
		}
	}
	for _, z := range e.Zones {
		i := slices.IndexFunc(v.Zones, func(old *pb.ZoneView) bool { return old.Seat == z.Seat && old.Zone == z.Zone })
		v.Zones[i] = z
	}
	for _, p := range e.Players {
		v.Players[p.Seat-1] = p
	}
	if e.Turn != nil {
		v.Turn = e.Turn
	}
	if e.Outcome != nil {
		v.Outcome = e.Outcome
	}
}

// Zone returns the cards of a zone the reader sees, and how many there are.
func (c *Client) Zone(seat uint32, zone pb.Zone) ([]uint32, int) {
	if zone == pb.Zone_ZONE_BATTLEFIELD || zone == pb.Zone_ZONE_STACK {
		seat = 0
	}
	for _, z := range c.View.Zones {
		if z.Seat == seat && z.Zone == zone {
			return slices.DeleteFunc(slices.Clone(z.Ids), func(id uint32) bool { return id == 0 }), int(z.Count)
		}
	}
	return nil, 0
}

func (c *Client) Object(id uint32) *pb.Object {
	for _, o := range c.View.Objects {
		if o.Id == id {
			return o
		}
	}
	return nil
}

// Code returns the reason of a refusal, or 0.
func Code(err error) pb.ErrorCode {
	var r Refused
	if errors.As(err, &r) {
		return r.Code
	}
	return 0
}
