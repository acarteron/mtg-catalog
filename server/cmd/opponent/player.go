package main

import (
	"strconv"
	"strings"

	pb "github.com/acarteron/mtg/server/internal/gamepb"
)

// player decides what a very simple opponent does: a land, the creatures it can pay, and attack with
// everything. It never blocks, and ignores the text of the cards.
type player struct {
	seat uint32
	// Turns when these things were last done.
	drew, landed, attacked, hurt uint32
	// Creatures that were there when the turn started.
	turn  uint32
	ready map[uint32]bool
	// The other player has passed since the last change of phase.
	passed bool
	// Phase in which it last passed itself.
	saidPass pb.Phase
	// Card whose cost was just paid.
	paid uint32
}

func newPlayer(seat uint32) *player { return &player{seat: seat} }

func (p *player) see(e *pb.Event) {
	if e.Actor != p.seat && e.Happened.GetKind() == pb.Happened_KIND_PASS {
		p.passed = true
	}
}

func setPhase(phase pb.Phase) *pb.Command {
	return &pb.Command{Action: &pb.Command_SetPhase{SetPhase: &pb.SetPhase{Phase: phase}}}
}
func concede() *pb.Command { return &pb.Command{Action: &pb.Command_Concede{Concede: &pb.Concede{}}} }
func endTurn() *pb.Command { return &pb.Command{Action: &pb.Command_EndTurn{EndTurn: &pb.EndTurn{}}} }

// next is the next thing to do, or nil to wait for the other player.
func (p *player) next(v *pb.View) *pb.Command {
	if v.Outcome.GetFinished() {
		return nil
	}
	self := v.Players[p.seat-1]
	if self.Life <= 0 {
		return concede()
	}
	if !self.Kept {
		return &pb.Command{Action: &pb.Command_Keep{Keep: &pb.Keep{}}}
	}
	for _, other := range v.Players {
		if !other.Kept {
			return nil
		}
	}
	if p.turn != v.Turn.Number {
		// What is there when the turn starts may attack.
		p.turn, p.ready, p.passed, p.saidPass = v.Turn.Number, map[uint32]bool{}, false, 0
		for _, o := range p.mine(v, pb.Zone_ZONE_BATTLEFIELD, "Creature") {
			p.ready[o.Id] = true
		}
	}
	if v.Turn.Active != p.seat {
		return p.defend(v)
	}
	return p.play(v)
}

func (p *player) defend(v *pb.View) *pb.Command {
	phase := v.Turn.Phase
	if phase != pb.Phase_PHASE_BLOCKERS && phase != pb.Phase_PHASE_DAMAGE {
		return nil
	}
	if phase == pb.Phase_PHASE_DAMAGE && p.hurt != p.turn {
		p.hurt = p.turn
		if damage := p.damage(v); damage > 0 {
			return &pb.Command{Action: &pb.Command_ChangeLife{ChangeLife: &pb.ChangeLife{Delta: -damage}}}
		}
	}
	if p.saidPass == phase {
		return nil
	}
	p.saidPass = phase
	return &pb.Command{Action: &pb.Command_Pass{Pass: &pb.Pass{}}}
}

// damage of the attackers nobody blocks.
func (p *player) damage(v *pb.View) (total int32) {
	blocked := map[uint32]bool{}
	for _, o := range v.Objects {
		blocked[o.Blocking] = true
	}
	for _, o := range v.Objects {
		if o.Attacking == p.seat && !blocked[o.Id] {
			total += power(o)
		}
	}
	return total
}

func (p *player) play(v *pb.View) *pb.Command {
	switch v.Turn.Phase {
	case pb.Phase_PHASE_UNTAP, pb.Phase_PHASE_UPKEEP:
		for _, o := range p.mine(v, pb.Zone_ZONE_BATTLEFIELD, "") {
			if o.Tapped {
				return &pb.Command{Action: &pb.Command_UntapAll{UntapAll: &pb.UntapAll{}}}
			}
		}
		return setPhase(pb.Phase_PHASE_DRAW)
	case pb.Phase_PHASE_DRAW:
		if p.drew == p.turn || p.turn == 1 {
			return setPhase(pb.Phase_PHASE_MAIN_1)
		}
		for _, z := range v.Zones {
			if z.Seat == p.seat && z.Zone == pb.Zone_ZONE_LIBRARY && z.Count == 0 {
				return concede()
			}
		}
		p.drew = p.turn
		return &pb.Command{Action: &pb.Command_Draw{Draw: &pb.Draw{Count: 1}}}
	case pb.Phase_PHASE_MAIN_1:
		if c := p.playCard(v); c != nil {
			return c
		}
		return setPhase(pb.Phase_PHASE_ATTACKERS)
	case pb.Phase_PHASE_ATTACKERS:
		return p.attack(v)
	case pb.Phase_PHASE_BLOCKERS:
		if !p.passed {
			return nil
		}
		p.passed = false
		return setPhase(pb.Phase_PHASE_DAMAGE)
	case pb.Phase_PHASE_DAMAGE:
		if !p.passed {
			return nil
		}
		p.passed = false
		return setPhase(pb.Phase_PHASE_END)
	default:
		if cards := p.mine(v, pb.Zone_ZONE_HAND, ""); len(cards) > 7 {
			return move(cards[0].Id, pb.Zone_ZONE_GRAVEYARD, 0, 0)
		}
		return endTurn()
	}
}

func (p *player) playCard(v *pb.View) *pb.Command {
	lands := p.mine(v, pb.Zone_ZONE_BATTLEFIELD, "Land")
	if hand := p.mine(v, pb.Zone_ZONE_HAND, "Land"); len(hand) > 0 && p.landed != p.turn {
		p.landed = p.turn
		return move(hand[0].Id, pb.Zone_ZONE_BATTLEFIELD, place(len(lands)), 800)
	}
	var free []uint32
	for _, o := range lands {
		if !o.Tapped {
			free = append(free, o.Id)
		}
	}
	for _, o := range p.mine(v, pb.Zone_ZONE_HAND, "Creature") {
		cost := manaValue(o.Card.ManaCost)
		if cost > 0 && p.paid != o.Id {
			if cost > len(free) {
				continue
			}
			p.paid = o.Id
			return &pb.Command{Action: &pb.Command_Tap{Tap: &pb.Tap{Ids: free[:cost], Tapped: true}}}
		}
		return move(o.Id, pb.Zone_ZONE_BATTLEFIELD, place(len(p.mine(v, pb.Zone_ZONE_BATTLEFIELD, "Creature"))), 300)
	}
	return nil
}

func (p *player) attack(v *pb.View) *pb.Command {
	var attackers []*pb.Attacker
	var untapped []uint32
	for _, o := range p.mine(v, pb.Zone_ZONE_BATTLEFIELD, "Creature") {
		if o.Attacking != 0 && !o.Tapped {
			untapped = append(untapped, o.Id)
		}
		if p.ready[o.Id] && !o.Tapped && power(o) > 0 {
			attackers = append(attackers, &pb.Attacker{Id: o.Id, Seat: 3 - p.seat})
		}
	}
	if p.attacked != p.turn {
		p.attacked = p.turn
		if len(attackers) == 0 {
			return setPhase(pb.Phase_PHASE_END)
		}
		return &pb.Command{Action: &pb.Command_DeclareAttackers{DeclareAttackers: &pb.DeclareAttackers{Attackers: attackers}}}
	}
	if len(untapped) > 0 {
		return &pb.Command{Action: &pb.Command_Tap{Tap: &pb.Tap{Ids: untapped, Tapped: true}}}
	}
	p.passed = false
	return setPhase(pb.Phase_PHASE_BLOCKERS)
}

// mine lists the cards of a zone whose type contains `kind`.
func (p *player) mine(v *pb.View, zone pb.Zone, kind string) (out []*pb.Object) {
	for _, o := range v.Objects {
		if o.Controller == p.seat && o.Zone == zone && o.Card != nil && strings.Contains(o.Card.TypeLine, kind) {
			out = append(out, o)
		}
	}
	return out
}

func move(id uint32, to pb.Zone, x, y uint32) *pb.Command {
	return &pb.Command{Action: &pb.Command_Move{Move: &pb.Move{Ids: []uint32{id}, To: to, X: x, Y: y}}}
}

// place spreads the cards of a row.
func place(n int) uint32 { return uint32(60 + n*90%900) }

func power(o *pb.Object) int32 {
	n, _ := strconv.Atoi(o.Card.GetPower())
	return int32(max(n, 0))
}

// manaValue counts X as 0 and a choice as its most expensive side.
func manaValue(cost string) (total int) {
	for symbol := range strings.SplitSeq(strings.Trim(cost, "{}"), "}{") {
		first, _, _ := strings.Cut(symbol, "/")
		if n, err := strconv.Atoi(first); err == nil {
			total += n
		} else if first != "" && first != "X" {
			total++
		}
	}
	return total
}
