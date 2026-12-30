package games

import (
	"context"
	"errors"
	"fmt"
	"log"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/enginepb"
	pb "github.com/acarteron/mtg/server/internal/gamepb"
	"google.golang.org/protobuf/proto"
)

const (
	hordeID, hordeName = "horde", "Horde"
	// Cards of the library, which is the life of the horde: for one player, then for each other one.
	hordeCards, hordeCardsMore = 30, 15
	// Time before it tries again what could not be done.
	hordeRetry = time.Second
)

// hordeList is one pile after another until the library is full. The first ones have existed since 1993,
// for the oldest versions of the rules. None has a power to compute, such as *: the horde cannot.
var hordeList = []struct {
	name  string
	count uint32
}{
	{"Scathe Zombies", 4}, {"Zombie Master", 1}, {"Drudge Skeletons", 2}, {"Bad Moon", 1}, {"Bog Wraith", 2},
	{"Gravedigger", 2}, {"Lord of the Undead", 1}, {"Walking Corpse", 3}, {"Diregraf Ghoul", 2}, {"Undead Warchief", 1},
	{"Cemetery Reaper", 1}, {"Moan of the Unhallowed", 2}, {"Zombie Goliath", 2}, {"Gray Merchant of Asphodel", 1},
	{"Barter in Blood", 1}, {"Grave Titan", 1},
}

// horde makes the player nobody is, with the cards that exist in this version of the rules.
func (s *Service) horde(ctx context.Context, players int, rules Profile) (Player, error) {
	seat := &enginepb.Seat{Name: hordeName, Automatic: true}
	oracles := make([]string, 0, len(hordeList))
	var found []*enginepb.Pile
	for _, line := range hordeList {
		r, err := s.Names.ByName(ctx, line.name, "en")
		if errors.Is(err, cards.ErrNotFound) {
			continue
		}
		if err != nil {
			return Player{}, err
		}
		found = append(found, &enginepb.Pile{Card: cardOf(r.Card), Count: line.count, Zone: pb.Zone_ZONE_LIBRARY})
		oracles = append(oracles, r.Card.OracleID)
	}
	if rules.Released != "" {
		first, err := s.Releases.FirstReleases(ctx, oracles)
		if err != nil {
			return Player{}, err
		}
		var kept []*enginepb.Pile
		for i, pile := range found {
			if day, printed := first[oracles[i]]; printed && day <= rules.Released {
				kept = append(kept, pile)
			}
		}
		found = kept
	}
	if len(found) == 0 {
		return Player{}, fmt.Errorf("%w: the catalogue has no card for the horde", ErrInvalid)
	}
	left := uint32(hordeCards + hordeCardsMore*(players-1))
	for i := 0; left > 0; i++ {
		pile := proto.CloneOf(found[i%len(found)])
		pile.Count = min(pile.Count, left)
		left -= pile.Count
		seat.Piles = append(seat.Piles, pile)
	}
	data, err := proto.Marshal(seat)
	return Player{UserID: hordeID, Name: hordeName, DeckName: hordeName, Seat: players + 1, Deck: data}, err
}

// think asks the horde what to do in a state.
func (s *Service) think(ctx context.Context, state []byte, seat uint32, memory []byte) (*enginepb.Thought, error) {
	res, err := s.Engine.Do(ctx, &enginepb.Request{Kind: &enginepb.Request_Views{Views: &enginepb.Views{State: state}}})
	if err != nil {
		return nil, err
	}
	if res.Error != nil {
		return nil, errors.New(res.Error.Message)
	}
	return s.Horde.Think(ctx, &enginepb.Think{Seat: seat, View: res.Views[seat-1], Memory: memory})
}

// wake makes the horde act in a moment, if it has something to do and somebody is there to see it. A
// player who does many things does not hold it back.
func (r *room) wake(delay time.Duration) {
	if r.next == nil || r.waking || r.closed || len(r.players) == 0 {
		return
	}
	r.waking = true
	time.AfterFunc(delay, func() {
		r.mu.Lock()
		defer r.mu.Unlock()
		r.waking = false
		if r.next == nil || r.closed || len(r.players) == 0 {
			return
		}
		ctx, cancel := context.WithTimeout(context.Background(), commandLimit)
		defer cancel()
		_, refusal := r.do(ctx, hordeID, r.horde, fmt.Sprintf("h%d", r.seq+1), r.next)
		switch {
		case refusal == nil:
		case r.inDoubt:
			r.shut()
		case refusal.Code == pb.ErrorCode_ERROR_CODE_UNAVAILABLE:
			r.wake(hordeRetry)
		default:
			// It would be refused again. The next event may change its mind.
			log.Printf("game %s: the horde is refused %s: %s", r.id, typeOf(r.next), refusal.Message)
			r.next = nil
		}
	})
}
