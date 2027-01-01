//! What an object is now: its characteristics are worked out from the card and the effects, never stored.
use crate::cards::CardDef;
use crate::program::{Aim, Slot};
use crate::{Change, Colour, From, Game, Id, Seat, Target, Trait};
use mtg_oracle::ir::{self, CardType, Cmp, Controller, Filter, Kind, Quality};
use mtg_oracle::is_creature_type;
use mtg_proto::game::Zone;
use serde::{Deserialize, Serialize};

/// An object as it is, or as it last was (CR 608.2h).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Known {
    pub card: usize,
    pub controller: Seat,
    pub power: i32,
    pub traits: Vec<Trait>,
}

impl Game {
    /// Panics for an object that left long ago.
    pub(crate) fn known(&self, id: Id) -> Known {
        let Some(o) = self.facts(id) else {
            return self.last[&id].clone();
        };
        Known {
            card: o.card,
            controller: o.controller,
            power: self.power(id),
            traits: self.traits(id).cloned().collect(),
        }
    }
    pub(crate) fn exists(&self, id: Id) -> bool {
        self.facts(id).is_some()
    }

    fn changes(&self, id: Id) -> impl Iterator<Item = &Change> {
        let mine = self.lasting.iter().filter(move |(to, _)| *to == id);
        mine.map(|(_, change)| change)
    }
    pub fn power(&self, id: Id) -> i32 {
        self.changes(id).fold(self.def(id).power, |n, c| match c {
            Change::Pump(p, _) => n.saturating_add(*p),
            _ => n,
        })
    }
    pub fn toughness(&self, id: Id) -> i32 {
        self.changes(id)
            .fold(self.def(id).toughness, |n, c| match c {
                Change::Pump(_, t) => n.saturating_add(*t),
                _ => n,
            })
    }
    /// Its keywords and the like, maybe several times the same.
    pub fn traits(&self, id: Id) -> impl Iterator<Item = &Trait> {
        let gained = self.changes(id).filter_map(|c| match c {
            Change::Gain(t) => Some(t),
            _ => None,
        });
        self.def(id).traits.iter().chain(gained)
    }
    pub(crate) fn has(&self, id: Id, t: &Trait) -> bool {
        self.traits(id).any(|has| has == t)
    }
    pub(crate) fn creature(&self, id: Id) -> bool {
        self.def(id).creature()
    }

    // ---- filters ----

    /// Whether the filter of an effect of `source`, controlled by `you`, accepts this object.
    pub(crate) fn accepts(&self, f: &Filter, id: Id, source: Id, you: Seat) -> bool {
        let Some(o) = self.facts(id) else {
            return false;
        };
        let there = match f.kind {
            Kind::Permanent => o.zone == Zone::Battlefield,
            Kind::Spell => o.zone == Zone::Stack && !self.is_ability(id),
            Kind::Card => {
                o.zone == Zone::Graveyard
                    && (f.zone == Some(ir::Zone::AnyGraveyard) || o.owner == you)
            }
        };
        there
            && !(f.other && id == source)
            && match f.controller {
                None => true,
                Some(Controller::You) => o.controller == you,
                Some(_) => o.controller != you,
            }
            && f.qualities.iter().all(|q| self.is(q, id))
    }

    fn is(&self, q: &Quality, id: Id) -> bool {
        let (def, o) = (self.def(id), self.of(id));
        let compare = |a: i32, cmp: &Cmp, b: &i32| match cmp {
            Cmp::AtMost => a <= *b,
            Cmp::Exactly => a == *b,
            Cmp::AtLeast => a >= *b,
        };
        match q {
            Quality::Color(c) => {
                Colour::of(&c.to_string()).is_some_and(|c| def.colours.contains(&c))
            }
            Quality::Colorless => def.colours.is_empty(),
            Quality::Multicolored => def.colours.len() > 1,
            Quality::Supertype(s) => def.supertypes.contains(s),
            Quality::Token => false, // None is made yet.
            Quality::Tapped => o.tapped,
            Quality::Untapped => !o.tapped,
            Quality::Attacking => o.attacking != 0,
            Quality::Blocking => self.blocking.contains(&id),
            Quality::Type(t) => def.is(*t),
            Quality::Subtype(s) => {
                let all = || def.traits.contains(&Trait::Changeling) && is_creature_type(s);
                def.subtypes.contains(s) || all()
            }
            Quality::Keyword(k) => crate::program::keyword(k).is_some_and(|t| self.has(id, &t)),
            Quality::Counter(_) => false, // Refused with the card.
            Quality::Power(cmp, n) => compare(self.power(id), cmp, n),
            Quality::Toughness(cmp, n) => compare(self.toughness(id), cmp, n),
            Quality::ManaValue(cmp, n) => compare(def.mana_value, cmp, n),
            Quality::Not(q) => !self.is(q, id),
            Quality::AnyOf(all) => all.iter().any(|q| self.is(q, id)),
        }
    }

    /// All that the filter accepts, in the order of the zone.
    pub(crate) fn all(&self, f: &Filter, source: Id, you: Seat) -> Vec<Id> {
        let zones: &[(Seat, Zone)] = match f.kind {
            Kind::Permanent => &[(0, Zone::Battlefield)],
            Kind::Spell => &[(0, Zone::Stack)],
            Kind::Card => &[(1, Zone::Graveyard), (2, Zone::Graveyard)],
        };
        zones
            .iter()
            .flat_map(|&(seat, zone)| self.ids(seat, zone))
            .copied()
            .filter(|&id| self.accepts(f, id, source, you))
            .collect()
    }

    // ---- targets (CR 115) ----

    pub(crate) fn targets(&self, slot: &Slot, source: Id, you: Seat) -> Vec<Target> {
        let by = self.known(source);
        let can = |id: &Id| *id != source || self.of(*id).zone == Zone::Battlefield;
        let objects = |f: &Filter| -> Vec<Target> {
            self.all(f, source, you)
                .into_iter()
                .filter(|id| can(id) && self.reachable(*id, &by, you))
                .map(Target::Object)
                .collect()
        };
        match &slot.aim {
            Aim::Object(f) => objects(f),
            Aim::Player => self.table.seats().map(Target::Player).collect(),
            Aim::Opponent => vec![Target::Player(3 - you)],
            Aim::Any => {
                let creature = Filter {
                    qualities: vec![Quality::Type(CardType::Creature)],
                    ..Default::default()
                };
                let mut all = objects(&creature);
                all.extend(self.table.seats().map(Target::Player));
                all
            }
        }
    }

    /// Whether the object can be the target of this source. These abilities only work on the
    /// battlefield.
    fn reachable(&self, id: Id, by: &Known, you: Seat) -> bool {
        let o = self.of(id);
        o.zone != Zone::Battlefield
            || !self.traits(id).any(|t| match t {
                Trait::Shroud => true,
                Trait::HexproofFrom(from) => o.controller != you && self.comes(from, by),
                Trait::Protection(from) => self.comes(from, by),
                _ => false,
            })
    }

    /// Whether the source has this quality.
    pub(crate) fn comes(&self, from: &From, by: &Known) -> bool {
        let def = self.card(by.card);
        match from {
            From::Everything => true,
            From::Colour(c) => def.colours.contains(c),
            From::Monocoloured => def.colours.len() == 1,
            From::Multicoloured => def.colours.len() > 1,
            From::Artifacts => def.is(CardType::Artifact),
            From::Creatures => def.is(CardType::Creature),
            From::Enchantments => def.is(CardType::Enchantment),
            From::Instants => def.is(CardType::Instant),
        }
    }
    pub(crate) fn protected(&self, id: Id, by: &Known) -> bool {
        self.traits(id)
            .any(|t| matches!(t, Trait::Protection(from) if self.comes(from, by)))
    }

    pub(crate) fn card(&self, card: usize) -> &CardDef {
        self.defs[card]
            .as_ref()
            .expect("only cards of a sideboard are not played")
    }
}
