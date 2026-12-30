package robot

import (
	"testing"

	pb "github.com/acarteron/mtg/server/internal/gamepb"
)

const me, other = 1, 2

// board is a game where it is the turn of `active`, both hands kept.
func board(active uint32, phase pb.Phase, objects ...*pb.Object) *pb.View {
	v := &pb.View{
		Players: []*pb.Player{{Seat: me, Life: 20, Kept: true}, {Seat: other, Life: 20, Kept: true}},
		Turn:    &pb.Turn{Number: 5, Active: active, Phase: phase}, Outcome: &pb.Outcome{}, Objects: objects,
	}
	v.Zones = []*pb.ZoneView{{Seat: me, Zone: pb.Zone_ZONE_LIBRARY, Count: 30}}
	return v
}

func card(id, seat uint32, zone pb.Zone, kind, cost, power string) *pb.Object {
	return &pb.Object{Id: id, Owner: seat, Controller: seat, Zone: zone, Card: &pb.Card{TypeLine: kind, ManaCost: cost, Power: power}}
}

const hand, field = pb.Zone_ZONE_HAND, pb.Zone_ZONE_BATTLEFIELD

func TestPlayer_KeepsThenWaitsForTheOther(t *testing.T) {
	p, v := New(me), board(me, pb.Phase_PHASE_UNTAP)
	v.Players[0].Kept, v.Players[1].Kept = false, false
	if p.Next(v).GetKeep() == nil {
		t.Fatal("did not keep")
	}
	v.Players[0].Kept = true
	if c := p.Next(v); c != nil {
		t.Fatalf("did not wait: %v", c)
	}
}

func TestPlayer_PlaysALandThenWhatItCanPay(t *testing.T) {
	land := card(1, me, hand, "Basic Land Forest", "", "")
	bear := card(2, me, hand, "Creature Bear", "{1}{G}", "2")
	old := card(3, me, field, "Basic Land Forest", "", "")
	p, v := New(me), board(me, pb.Phase_PHASE_MAIN_1, land, bear, old)
	if m := p.Next(v).GetMove(); m == nil || m.Ids[0] != 1 || m.To != field {
		t.Fatalf("no land first: %v", m)
	}
	land.Zone = field
	if tap := p.Next(v).GetTap(); tap == nil || len(tap.Ids) != 2 {
		t.Fatalf("did not pay: %v", tap)
	}
	land.Tapped, old.Tapped = true, true
	if m := p.Next(v).GetMove(); m == nil || m.Ids[0] != 2 {
		t.Fatalf("did not play what was paid: %v", m)
	}
	bear.Zone = field
	if s := p.Next(v).GetSetPhase(); s == nil || s.Phase != pb.Phase_PHASE_ATTACKERS {
		t.Fatalf("stayed in the main phase: %v", s)
	}
}

func TestPlayer_AttacksOnlyWithCreaturesThatWereThere(t *testing.T) {
	fresh, old := card(1, me, hand, "Creature", "", "2"), card(2, me, field, "Creature", "{G}", "3")
	p, v := New(me), board(me, pb.Phase_PHASE_MAIN_1, fresh, old)
	if p.Next(v).GetMove() == nil {
		t.Fatal("a free creature was not played")
	}
	fresh.Zone, v.Turn.Phase, fresh.Id = field, pb.Phase_PHASE_ATTACKERS, 9
	a := p.Next(v).GetDeclareAttackers()
	if a == nil || len(a.Attackers) != 1 || a.Attackers[0].Id != 2 || a.Attackers[0].Seat != other {
		t.Fatalf("attackers: %v", a)
	}
}

func TestPlayer_WaitsForTheOtherDuringCombat(t *testing.T) {
	bear := card(2, me, field, "Creature", "", "3")
	bear.Attacking = other
	p, v := New(me), board(me, pb.Phase_PHASE_BLOCKERS, bear)
	if c := p.Next(v); c != nil {
		t.Fatalf("left no time to block: %v", c)
	}
	p.See(&pb.Event{Actor: other, Happened: &pb.Happened{Kind: pb.Happened_KIND_PASS}})
	if s := p.Next(v).GetSetPhase(); s == nil || s.Phase != pb.Phase_PHASE_DAMAGE {
		t.Fatalf("after the pass: %v", s)
	}
	v.Turn.Phase = pb.Phase_PHASE_DAMAGE
	if c := p.Next(v); c != nil {
		t.Fatalf("one pass served twice: %v", c)
	}
}

func TestPlayer_LosesTheLifeOfUnblockedAttackersOnce(t *testing.T) {
	a, b := card(1, other, field, "Creature", "", "2"), card(2, other, field, "Creature", "", "3")
	mine := card(3, me, field, "Creature", "", "1")
	a.Attacking, b.Attacking, mine.Blocking = me, me, 1
	p, v := New(me), board(other, pb.Phase_PHASE_DAMAGE, a, b, mine)
	if l := p.Next(v).GetChangeLife(); l == nil || l.Delta != -3 {
		t.Fatalf("damage: %v", l)
	}
	if p.Next(v).GetPass() == nil {
		t.Fatal("did not pass")
	}
	if c := p.Next(v); c != nil {
		t.Fatalf("twice: %v", c)
	}
}

func TestPlayer_ConcedesWhenDead(t *testing.T) {
	p, v := New(me), board(other, pb.Phase_PHASE_MAIN_1)
	v.Players[0].Life = 0
	if p.Next(v).GetConcede() == nil {
		t.Fatal("still there at 0 life")
	}
	p, v = New(me), board(me, pb.Phase_PHASE_DRAW)
	v.Zones[0].Count = 0
	if p.Next(v).GetConcede() == nil {
		t.Fatal("still there without a library")
	}
}

func TestManaValue(t *testing.T) {
	for cost, want := range map[string]int{"": 0, "{1}{G}": 2, "{X}{R}{R}": 2, "{10}": 10, "{2/W}{G/U}": 3} {
		if got := manaValue(cost); got != want {
			t.Errorf("%q: got %d, want %d", cost, got, want)
		}
	}
}

func TestPlayer_AgainstAHorde(t *testing.T) {
	const horde = 3
	bear, spell := card(2, me, field, "Creature", "", "3"), card(8, horde, pb.Zone_ZONE_STACK, "Sorcery", "", "")
	v := board(horde, pb.Phase_PHASE_MAIN_1, bear, spell)
	v.Players = append(v.Players, &pb.Player{Seat: horde, Kept: true, Automatic: true})
	p := New(me)
	if p.Next(v).GetPass() == nil || p.Next(v) != nil {
		t.Fatal("its card must be let through, once")
	}
	v.Objects = v.Objects[:1]
	v.Turn = &pb.Turn{Number: 6, Active: me, Phase: pb.Phase_PHASE_ATTACKERS}
	if a := p.Next(v).GetDeclareAttackers(); a == nil || a.Attackers[0].Seat != horde {
		t.Fatalf("attackers: %v", a)
	}
	// Both the partner and the horde are waited for, not one who left.
	v.Turn.Phase = pb.Phase_PHASE_BLOCKERS
	p.See(&pb.Event{Actor: horde, Happened: &pb.Happened{Kind: pb.Happened_KIND_PASS}})
	if c := p.Next(v); c != nil {
		t.Fatalf("did not wait for the partner: %v", c)
	}
	v.Players[1].Conceded = true
	if p.Next(v).GetSetPhase() == nil {
		t.Fatal("waits for one who left")
	}
	v.Players[0].Conceded = true
	if c := p.Next(v); c != nil {
		t.Fatalf("still plays: %v", c)
	}
}
