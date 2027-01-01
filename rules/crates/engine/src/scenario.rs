//! For tests: to start from a chosen situation, and to check the state.
use crate::{Change, Game, Id, Pending, Seat, Step, Trait};
use mtg_proto::game::Zone;

impl Game {
    /// Takes the card from the library of the player. On the battlefield, it is there since long ago.
    pub fn bring(&mut self, seat: Seat, name: &str, to: Zone) -> Id {
        let id = self
            .ids(seat, Zone::Library)
            .iter()
            .copied()
            .find(|&id| self.name(id) == name)
            .unwrap_or_else(|| panic!("no {name} in the library"));
        let id = self.table.put(seat, id, to);
        if to == Zone::Battlefield {
            self.settled.insert(id);
        }
        id
    }
    /// Puts the hand under the library.
    pub fn empty_hand(&mut self, seat: Seat) {
        for id in self.ids(seat, Zone::Hand).to_vec() {
            self.table.put(seat, id, Zone::Library);
        }
    }
    /// Puts the library in the graveyard.
    pub fn empty_library(&mut self, seat: Seat) {
        for id in self.ids(seat, Zone::Library).to_vec() {
            self.table.put(seat, id, Zone::Graveyard);
        }
    }
    pub fn set_life(&mut self, seat: Seat, life: i32) {
        self.table.set_life(seat, life);
    }
    /// Until end of turn.
    pub fn change(&mut self, id: Id, change: Change) {
        self.lasting.push((id, change));
    }
    pub fn destroy(&mut self, id: Id) {
        self.move_to(self.of(id).owner, id, Zone::Graveyard);
        self.log.clear();
    }

    /// The same game for `seat`, with the cards it does not know exchanged.
    pub fn scrambled(&self, seat: Seat) -> Game {
        let mut g = self.clone();
        g.table = g.table.scrambled(seat);
        g
    }

    /// Panics when the state is not consistent, whatever the question.
    pub fn check(&self) {
        self.table.check();
        assert_eq!(self.request().is_none(), self.finished());
        assert!(self.log.is_empty());
        let field = self.ids(0, Zone::Battlefield);
        for id in (self.settled.iter())
            .chain(&self.blocked)
            .chain(&self.struck)
            .chain(&self.blocking)
            .chain(&self.frozen)
        {
            assert!(field.contains(id), "{id} is not on the battlefield");
        }
        if self.finished() {
            return;
        }
        let fight = [
            Step::Attackers,
            Step::Blockers,
            Step::FirstDamage,
            Step::Damage,
            Step::EndCombat,
        ];
        for &id in field {
            let (def, o) = (self.def(id), self.of(id));
            if !fight.contains(&self.step) {
                assert_eq!((o.attacking, o.blocking), (0, 0), "{id} fights");
            }
            assert!(o.attacking == 0 || o.controller == self.active());
            assert!(o.blocking == 0 || self.of(o.blocking).attacking == o.controller);
            assert!(def.creature() || o.damage == 0);
            if self.pending == Pending::Priority {
                // The state-based actions were all done.
                let toughness = self.toughness(id);
                let unhurt = i64::from(o.damage) < i64::from(toughness);
                let alive = toughness > 0 && (unhurt || self.has(id, &Trait::Indestructible));
                assert!(!def.creature() || alive, "{id} should be dead");
                assert!(!def.legendary() || self.namesakes(id).len() == 1);
            }
        }
        for id in self.ids(0, Zone::Stack) {
            let waits = self.waiting.contains_key(id);
            assert_eq!(waits, self.is_ability(*id) || self.def(*id).instructions());
        }
        assert!(self.waiting.keys().all(|&id| self.exists(id)));
        assert!(self.lasting.iter().all(|(id, _)| field.contains(id)));
        assert_eq!(self.announced.is_some(), self.pending == Pending::Announce);
        assert_eq!(self.resolving.is_some(), self.pending == Pending::Choice);
        if self.pending == Pending::Priority {
            assert!(self.passes < 2 && self.dry.is_empty() && self.hits.is_empty());
            assert!(self.became.is_empty() && self.poisoned.is_empty());
        }
    }
}
