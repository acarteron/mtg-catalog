package games

import pb "github.com/acarteron/mtg/server/internal/gamepb"

// Profile is a version of the rules. The sandbox applies its mulligan and its card pool, and recalls
// the rest to the players.
type Profile struct {
	ID, Name string
	// Released is the last day of the card pool. Empty: every card.
	Released string
	Mulligan pb.Mulligan
	Notes    []string
}

const (
	noStack       = "no_stack"        // before the 6th edition: batches and interrupts
	damageOnStack = "damage_on_stack" // 6th edition to Magic 2010
	manaBurn      = "mana_burn"       // until Magic 2010
	legendFirst   = "legend_first"    // until Kamigawa: the first one stays
	legendAll     = "legend_all"      // Kamigawa to Magic 2014: all go
	damageOrder   = "damage_order"    // Magic 2010 to Foundations: blockers are put in order
	Current       = "current"
)

// Profiles, from the present to the past. The dates are those of the paper cards in Scryfall.
var Profiles = []Profile{
	{Current, "Current rules", "", pb.Mulligan_MULLIGAN_LONDON, nil},
	{"fdn", "Foundations", "2024-11-15", pb.Mulligan_MULLIGAN_LONDON, nil},
	{"dmu", "Dominaria United", "2022-09-09", pb.Mulligan_MULLIGAN_LONDON, []string{damageOrder}},
	{"m20", "Core Set 2020", "2019-07-12", pb.Mulligan_MULLIGAN_LONDON, []string{damageOrder}},
	{"m19", "Core Set 2019", "2018-07-13", pb.Mulligan_MULLIGAN_VANCOUVER, []string{damageOrder}},
	{"bfz", "Battle for Zendikar", "2015-10-02", pb.Mulligan_MULLIGAN_VANCOUVER, []string{damageOrder}},
	{"m15", "Magic 2015", "2014-07-18", pb.Mulligan_MULLIGAN_PARIS, []string{damageOrder}},
	{"m14", "Magic 2014", "2013-07-19", pb.Mulligan_MULLIGAN_PARIS, []string{damageOrder}},
	{"m13", "Magic 2013", "2012-07-13", pb.Mulligan_MULLIGAN_PARIS, []string{damageOrder, legendAll}},
	{"m10", "Magic 2010", "2009-07-17", pb.Mulligan_MULLIGAN_PARIS, []string{damageOrder, legendAll}},
	{"10e", "Tenth Edition", "2007-07-13", pb.Mulligan_MULLIGAN_PARIS, []string{damageOnStack, manaBurn, legendAll}},
	{"9ed", "Ninth Edition", "2005-07-29", pb.Mulligan_MULLIGAN_PARIS, []string{damageOnStack, manaBurn, legendAll}},
	{"8ed", "Eighth Edition", "2003-07-28", pb.Mulligan_MULLIGAN_PARIS, []string{damageOnStack, manaBurn, legendFirst}},
	{"7ed", "Seventh Edition", "2001-04-11", pb.Mulligan_MULLIGAN_PARIS, []string{damageOnStack, manaBurn, legendFirst}},
	{"6ed", "Sixth Edition", "1999-04-21", pb.Mulligan_MULLIGAN_PARIS, []string{damageOnStack, manaBurn, legendFirst}},
	{"5ed", "Fifth Edition", "1997-03-24", pb.Mulligan_MULLIGAN_FIRST, []string{noStack, manaBurn, legendFirst}},
	{"4ed", "Fourth Edition", "1995-04-01", pb.Mulligan_MULLIGAN_FIRST, []string{noStack, manaBurn, legendFirst}},
	{"3ed", "Revised Edition", "1994-04-11", pb.Mulligan_MULLIGAN_FIRST, []string{noStack, manaBurn, legendFirst}},
}

func profile(id string) (Profile, bool) {
	for _, p := range Profiles {
		if p.ID == id {
			return p, true
		}
	}
	return Profile{}, false
}
