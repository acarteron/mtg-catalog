//! What the rules engine does to a table. Unlike an action of the sandbox, nothing here asks who may do
//! it: the engine has already decided. Every id must exist.
use crate::actions::Arrival;
use crate::chance::Chance;
use crate::{Id, Object, Result, Seat, Table};
use mtg_proto::game::{Card, Happened, Phase, Zone};

/// What the engine needs to know about an object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    pub owner: Seat,
    pub controller: Seat,
    pub zone: Zone,
    /// Place of its card in `Table::cards`.
    pub card: usize,
    pub tapped: bool,
    pub damage: u32,
    /// Seat attacked, or 0.
    pub attacking: Seat,
    /// Object blocked, or 0.
    pub blocking: Id,
}

impl Table {
    pub fn profile(&self) -> &str {
        &self.profile
    }
    /// The different cards of the game.
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }
    pub fn facts(&self, id: Id) -> Option<Facts> {
        self.objects.get(&id).map(|o| Facts {
            owner: o.owner,
            controller: o.controller,
            zone: o.zone(),
            card: o.card,
            tapped: o.tapped,
            damage: o.damage,
            attacking: o.attacking,
            blocking: o.blocking,
        })
    }
    /// From the top, or from the oldest. The seat does not matter for a shared zone.
    pub fn ids(&self, seat: Seat, zone: Zone) -> &[Id] {
        self.list(seat, zone)
    }
    pub fn life(&self, seat: Seat) -> i32 {
        self.player(seat).life
    }
    pub fn mulligans(&self, seat: Seat) -> u32 {
        self.player(seat).mulligans
    }
    pub fn kept(&self, seat: Seat) -> bool {
        self.player(seat).kept
    }
    pub fn turn(&self) -> u32 {
        self.turn
    }
    pub fn active(&self) -> Seat {
        self.active
    }

    /// Returns the new id. 0: it was a token, and no longer exists.
    pub fn put(&mut self, seat: Seat, id: Id, to: Zone) -> Id {
        self.relocate(seat, id, to, Arrival::default()).to_id
    }
    /// Puts a card of a library back on top of it, or at the bottom, without letting anyone see it.
    pub fn place(&mut self, seat: Seat, id: Id, top: bool) -> Id {
        let how = Arrival {
            first: top,
            ..Default::default()
        };
        self.relocate(seat, id, Zone::Library, how).to_id
    }
    /// An ability of this card, above the rest of the stack. It ceases to exist when it leaves.
    pub fn put_ability(&mut self, seat: Seat, card: usize) -> Id {
        let ability = Object {
            owner: seat,
            controller: seat,
            zone: Zone::Stack as i32,
            card,
            token: true,
            ..Default::default()
        };
        self.insert(ability, false)
    }
    pub fn take_ability(&mut self, id: Id) {
        self.remove(id);
    }
    pub fn show(&mut self, id: Id, seat: Seat) {
        self.objects.get_mut(&id).expect("it exists").show_to(seat);
    }
    pub fn set_tapped(&mut self, id: Id, tapped: bool) {
        self.objects.get_mut(&id).expect("it exists").tapped = tapped;
    }
    pub fn set_damage(&mut self, id: Id, damage: u32) {
        self.objects.get_mut(&id).expect("it exists").damage = damage;
    }
    pub fn set_attacking(&mut self, id: Id, seat: Seat) {
        self.objects.get_mut(&id).expect("it exists").attacking = seat;
    }
    pub fn set_blocking(&mut self, id: Id, attacker: Id) {
        self.objects.get_mut(&id).expect("it exists").blocking = attacker;
    }
    pub fn set_life(&mut self, seat: Seat, life: i32) {
        self.player_mut(seat).life = life;
    }
    pub fn set_turn(&mut self, number: u32, active: Seat) {
        (self.turn, self.active) = (number, active);
    }
    pub fn set_phase(&mut self, phase: Phase) {
        self.phase = phase as i32;
    }
    pub fn set_conceded(&mut self, seat: Seat) {
        self.player_mut(seat).conceded = true;
    }
    /// Winner 0: a draw.
    pub fn finish(&mut self, winner: Seat) {
        (self.finished, self.winner) = (true, winner);
    }
    /// One more answer was applied.
    pub fn count(&mut self) {
        self.seq += 1;
    }

    /// New hand for each of these seats, in this order.
    pub fn mulligan(&mut self, seats: &[Seat], seed: &[u8]) -> Result<()> {
        let mut chance = Chance::new(seed)?;
        seats
            .iter()
            .try_for_each(|&s| self.take_mulligan(s, &mut chance).map(|_| ()))
    }
    /// Keeps the hand, except the cards put under the library for the mulligans taken.
    pub fn keep_hand(&mut self, seat: Seat, bottom: &[Id]) -> Result<Happened> {
        self.keep(seat, bottom)
    }
}
