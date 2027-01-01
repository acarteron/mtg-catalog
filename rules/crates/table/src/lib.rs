//! The table of a game: what is where, what each player may do in the sandbox, and what each one sees.
//!
//! Pure: a state, an action and a seed give a new state. No clock, no network, no storage. The seed
//! never enters the state, so nothing derived from the state can give it away.

mod actions;
mod chance;
pub mod rules;
mod view;

use mtg_proto::engine::Setup;
use mtg_proto::game::{Card, ErrorCode, Mulligan, Phase, Zone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use chance::Chance;

/// Objects are designated by number, never by reference. One that changes zone gets a new number.
pub type Id = u32;
pub type Seat = u32;

const MAX_OBJECTS: usize = 2000;
const HAND_SIZE: usize = 7;

/// Why an action was not applied. The state is then unchanged.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    pub code: ErrorCode,
    pub message: String,
}
type Result<T> = std::result::Result<T, Refused>;

fn refuse<T>(code: ErrorCode, message: &str) -> Result<T> {
    Err(Refused {
        code,
        message: message.into(),
    })
}
fn illegal<T>(message: &str) -> Result<T> {
    refuse(ErrorCode::Illegal, message)
}
fn ensure(ok: bool, message: &str) -> Result<()> {
    if ok { Ok(()) } else { illegal(message) }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Table {
    seq: u64,
    profile: String,
    mulligan: i32,
    /// The different cards of the game; objects refer to them by place.
    cards: Vec<Card>,
    players: Vec<Player>,
    objects: BTreeMap<Id, Object>,
    battlefield: Vec<Id>,
    stack: Vec<Id>,
    next_id: Id,
    turn: u32,
    active: Seat,
    phase: i32,
    finished: bool,
    winner: Seat,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Player {
    name: String,
    life: i32,
    counters: BTreeMap<String, i32>,
    mulligans: u32,
    kept: bool,
    conceded: bool,
    automatic: bool,
    // From the top.
    library: Vec<Id>,
    hand: Vec<Id>,
    graveyard: Vec<Id>,
    exile: Vec<Id>,
    command: Vec<Id>,
    sideboard: Vec<Id>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Object {
    owner: Seat,
    controller: Seat,
    zone: i32,
    card: usize,
    token: bool,
    #[serde(skip_serializing_if = "is_default")]
    tapped: bool,
    #[serde(skip_serializing_if = "is_default")]
    face_down: bool,
    #[serde(skip_serializing_if = "is_default")]
    turned: bool,
    #[serde(skip_serializing_if = "is_default")]
    counters: BTreeMap<String, i32>,
    #[serde(skip_serializing_if = "is_default")]
    x: u32,
    #[serde(skip_serializing_if = "is_default")]
    y: u32,
    #[serde(skip_serializing_if = "is_default")]
    attached_to: Id,
    #[serde(skip_serializing_if = "is_default")]
    damage: u32,
    #[serde(skip_serializing_if = "is_default")]
    attacking: Seat,
    #[serde(skip_serializing_if = "is_default")]
    blocking: Id,
    /// Seats that were shown the card, one bit each. Only while it stays where it is.
    #[serde(skip_serializing_if = "is_default")]
    seen_by: u32,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl Object {
    fn show_to(&mut self, seat: Seat) {
        self.seen_by |= 1 << seat;
    }
    fn shown_to(&self, seat: Seat) -> bool {
        self.seen_by & (1 << seat) != 0
    }
    /// Whether the seat knows that this very object is there. Seat 0, nobody, sees the public zones.
    fn present(&self, seat: Seat) -> bool {
        match self.zone() {
            Zone::Library => self.shown_to(seat),
            Zone::Hand | Zone::Sideboard => self.owner == seat || self.shown_to(seat),
            _ => true,
        }
    }
    /// Whether the seat knows which card it is.
    fn known(&self, seat: Seat) -> bool {
        self.present(seat) && (!self.face_down || self.controller == seat || self.shown_to(seat))
    }
    fn zone(&self) -> Zone {
        Zone::try_from(self.zone).unwrap_or(Zone::Unspecified)
    }
}

fn shared(zone: Zone) -> bool {
    matches!(zone, Zone::Battlefield | Zone::Stack)
}

impl Table {
    /// Shuffles, draws the opening hands and picks the first player.
    pub fn new(setup: &Setup) -> Result<Table> {
        ensure(
            (2..=4).contains(&setup.seats.len()),
            "a game has 2 to 4 players",
        )?;
        ensure(
            Mulligan::try_from(setup.mulligan).is_ok_and(|m| m != Mulligan::Unspecified),
            "unknown mulligan",
        )?;
        ensure((1..=1000).contains(&setup.life), "bad starting life")?;
        let mut chance = Chance::new(&setup.seed)?;
        let mut t = Table {
            seq: 0,
            profile: setup.rules_profile.clone(),
            mulligan: setup.mulligan,
            cards: vec![],
            players: vec![],
            objects: BTreeMap::new(),
            battlefield: vec![],
            stack: vec![],
            next_id: 1,
            turn: 1,
            active: 0,
            phase: Phase::Untap as i32,
            finished: false,
            winner: 0,
        };
        for (seat, s) in (1..).zip(&setup.seats) {
            t.players.push(Player {
                name: s.name.clone(),
                // The life of an automatic player is its library.
                life: if s.automatic { 0 } else { setup.life },
                automatic: s.automatic,
                kept: s.automatic,
                ..Default::default()
            });
            for pile in &s.piles {
                let Some(card) = &pile.card else {
                    return illegal("a pile has no card");
                };
                let zone = Zone::try_from(pile.zone).unwrap_or(Zone::Unspecified);
                ensure(
                    matches!(zone, Zone::Library | Zone::Command | Zone::Sideboard),
                    "a card cannot start there",
                )?;
                ensure(
                    t.objects.len() + pile.count as usize <= MAX_OBJECTS,
                    "too many cards",
                )?;
                let card = t.card(card.clone());
                for _ in 0..pile.count {
                    t.insert(
                        Object {
                            owner: seat,
                            controller: seat,
                            zone: zone as i32,
                            card,
                            ..Default::default()
                        },
                        false,
                    );
                }
            }
        }
        let starters: Vec<Seat> = t.seats().filter(|s| !t.player(*s).automatic).collect();
        ensure(!starters.is_empty(), "a game needs a player")?;
        t.active = starters[chance.below(starters.len())];
        for seat in t.seats() {
            t.shuffle(seat, &mut chance);
            if t.player(seat).automatic {
                continue;
            }
            let hand = t.player(seat).library.len().min(HAND_SIZE);
            t.draw(seat, hand);
        }
        Ok(t)
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }
    pub fn finished(&self) -> bool {
        self.finished
    }
    pub fn winner(&self) -> u32 {
        self.winner
    }
    pub fn seats(&self) -> std::ops::RangeInclusive<u32> {
        1..=self.players.len() as Seat
    }

    /// The state as bytes, to be read back later. The same state always gives the same bytes.
    pub fn write(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a table can always be written")
    }
    pub fn read(bytes: &[u8]) -> std::result::Result<Table, String> {
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }

    fn player(&self, seat: Seat) -> &Player {
        &self.players[seat as usize - 1]
    }
    fn player_mut(&mut self, seat: Seat) -> &mut Player {
        &mut self.players[seat as usize - 1]
    }

    fn list(&self, owner: Seat, zone: Zone) -> &Vec<Id> {
        match zone {
            Zone::Battlefield => &self.battlefield,
            Zone::Stack => &self.stack,
            Zone::Library => &self.player(owner).library,
            Zone::Hand => &self.player(owner).hand,
            Zone::Graveyard => &self.player(owner).graveyard,
            Zone::Exile => &self.player(owner).exile,
            Zone::Command => &self.player(owner).command,
            Zone::Sideboard => &self.player(owner).sideboard,
            Zone::Unspecified => unreachable!("no object is nowhere"),
        }
    }
    fn list_mut(&mut self, owner: Seat, zone: Zone) -> &mut Vec<Id> {
        match zone {
            Zone::Battlefield => &mut self.battlefield,
            Zone::Stack => &mut self.stack,
            Zone::Library => &mut self.player_mut(owner).library,
            Zone::Hand => &mut self.player_mut(owner).hand,
            Zone::Graveyard => &mut self.player_mut(owner).graveyard,
            Zone::Exile => &mut self.player_mut(owner).exile,
            Zone::Command => &mut self.player_mut(owner).command,
            Zone::Sideboard => &mut self.player_mut(owner).sideboard,
            Zone::Unspecified => unreachable!("no object is nowhere"),
        }
    }

    fn card(&mut self, card: Card) -> usize {
        self.cards
            .iter()
            .position(|c| *c == card)
            .unwrap_or_else(|| {
                self.cards.push(card);
                self.cards.len() - 1
            })
    }

    /// Adds the object at the end of its zone, or at its start.
    fn insert(&mut self, o: Object, first: bool) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        let list = self.list_mut(o.owner, o.zone());
        list.insert(if first { 0 } else { list.len() }, id);
        self.objects.insert(id, o);
        id
    }

    /// Takes the object out of the game. Nothing points at it any more.
    fn remove(&mut self, id: Id) -> Object {
        let o = self.objects.remove(&id).expect("the object exists");
        self.list_mut(o.owner, o.zone()).retain(|&i| i != id);
        self.release(id);
        o
    }

    fn release(&mut self, id: Id) {
        for o in self.objects.values_mut() {
            if o.attached_to == id {
                o.attached_to = 0;
            }
            if o.blocking == id {
                o.blocking = 0;
            }
        }
    }

    /// New order and new numbers: a card cannot be followed through a shuffle.
    fn shuffle(&mut self, seat: Seat, chance: &mut Chance) {
        let mut ids = std::mem::take(&mut self.player_mut(seat).library);
        chance.shuffle(&mut ids);
        for id in ids {
            let mut o = self.objects.remove(&id).expect("the object exists");
            o.seen_by = 0;
            self.insert(o, false);
        }
    }

    /// Panics when the state is not consistent. For tests.
    pub fn check(&self) {
        let mut listed = 0;
        for seat in self.seats() {
            for zone in [
                Zone::Library,
                Zone::Hand,
                Zone::Graveyard,
                Zone::Exile,
                Zone::Command,
                Zone::Sideboard,
            ] {
                for id in self.list(seat, zone) {
                    let o = &self.objects[id];
                    assert_eq!(
                        (o.owner, o.controller, o.zone()),
                        (seat, seat, zone),
                        "object {id}"
                    );
                    assert!(
                        !o.token
                            && !o.tapped
                            && o.attached_to == 0
                            && o.attacking == 0
                            && o.blocking == 0,
                        "object {id}"
                    );
                    listed += 1;
                }
            }
        }
        for zone in [Zone::Battlefield, Zone::Stack] {
            for id in self.list(0, zone) {
                assert_eq!(self.objects[id].zone(), zone, "object {id}");
                listed += 1;
            }
        }
        // Each object is listed, and none twice: ids are unique in the map.
        assert_eq!(listed, self.objects.len());
        for (id, o) in &self.objects {
            assert!(*id < self.next_id && o.card < self.cards.len());
            for other in [o.attached_to, o.blocking] {
                assert!(
                    other == 0 || self.battlefield.contains(&other),
                    "object {id} points at {other}"
                );
            }
            let mut up = o.attached_to;
            let mut left = self.objects.len();
            while up != 0 && left > 0 {
                up = self.objects.get(&up).map_or(0, |o| o.attached_to);
                left -= 1;
            }
            assert_eq!(up, 0, "object {id} is attached in a circle");
        }
    }
}
