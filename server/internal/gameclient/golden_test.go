package gameclient_test

import (
	"bytes"
	"os"
	"testing"

	"github.com/acarteron/mtg/server/internal/gameclient"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"google.golang.org/protobuf/proto"
)

// golden reads a message of proto/golden, which Rust and C# read too, and checks it is written back the same.
func golden[M proto.Message](t *testing.T, name string, m M) M {
	t.Helper()
	data, err := os.ReadFile("../../../proto/golden/" + name + ".bin")
	if err != nil {
		t.Fatal(err)
	}
	if err := proto.Unmarshal(data, m); err != nil {
		t.Fatal(err)
	}
	if len(m.ProtoReflect().GetUnknown()) > 0 {
		t.Error("unknown fields")
	}
	again, err := proto.MarshalOptions{Deterministic: true}.Marshal(m)
	if err != nil || !bytes.Equal(again, data) {
		t.Errorf("%s: written differently (%v)", name, err)
	}
	return m
}

func TestGolden(t *testing.T) {
	c := golden(t, "command", &pb.ClientMessage{}).GetCommand()
	if m := c.GetMove(); c.GetClientCmdId() != "c-1" || m.GetTo() != pb.Zone_ZONE_BATTLEFIELD || m.GetIds()[1] != 40000 || !m.GetTapped() {
		t.Errorf("command: %v", c)
	}
	if e := golden(t, "error", &pb.ServerMessage{}).GetError(); e.GetCode() != pb.ErrorCode_ERROR_CODE_NOT_YOURS {
		t.Errorf("error: %v", e)
	}
	s := golden(t, "snapshot", &pb.ServerMessage{}).GetSnapshot()
	if p := s.GetView().GetPlayers()[0]; p.Name != "Zoé" || p.Life != -3 || p.Counters["poison"] != 2 {
		t.Errorf("player: %v", p)
	}
	gameclient.Follow(s.View, golden(t, "event", &pb.ServerMessage{}).GetEvent())
	c2 := &gameclient.Client{View: s.View}
	if ids, n := c2.Zone(1, pb.Zone_ZONE_BATTLEFIELD); n != 2 || ids[1] != 12 || c2.Object(9) != nil || !c2.Object(12).Tapped {
		t.Errorf("after the event: %v", s.View)
	}
}
