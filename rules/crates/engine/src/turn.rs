//! Steps, priority and state-based actions.
use crate::{Event, Game, Id, Loss, MAX_HAND, Pending, Seat, Step};
use mtg_proto::game::{Phase, Zone};

impl Step {
    fn next(self) -> Step {
        use Step::*;
        match self {
            Untap => Upkeep,
            Upkeep => Draw,
            Draw => Main1,
            Main1 => BeginCombat,
            BeginCombat => Attackers,
            Attackers => Blockers,
            Blockers => Damage,
            Damage => EndCombat,
            EndCombat => Main2,
            Main2 => End,
            End => Cleanup,
            Cleanup => Untap,
        }
    }
    /// The phases of the protocol are a little coarser.
    pub(crate) fn phase(self) -> Phase {
        match self {
            Step::Untap => Phase::Untap,
            Step::Upkeep => Phase::Upkeep,
            Step::Draw => Phase::Draw,
            Step::Main1 => Phase::Main1,
            Step::BeginCombat | Step::Attackers => Phase::Attackers,
            Step::Blockers => Phase::Blockers,
            Step::Damage | Step::EndCombat => Phase::Damage,
            Step::Main2 => Phase::Main2,
            Step::End | Step::Cleanup => Phase::End,
        }
    }
}

impl Game {
    pub(crate) fn begin_turn(&mut self, number: u32, active: Seat) {
        self.happen(Event::Turn { number, active });
        self.begin(Step::Untap);
    }

    /// The actions that open a step, up to the first question.
    pub(crate) fn begin(&mut self, step: Step) {
        self.happen(Event::Step(step));
        let active = self.active();
        match step {
            Step::Untap => {
                let tapped: Vec<Id> = self
                    .permanents(active)
                    .filter(|&id| self.of(id).tapped)
                    .collect();
                for id in tapped {
                    self.happen(Event::Untapped(id));
                }
                self.begin(Step::Upkeep);
            }
            Step::Draw => {
                // CR 103.8a
                if self.turn() > 1 {
                    self.draw(active);
                }
                self.open(active);
            }
            Step::Attackers if self.may_attack().next().is_some() => {
                self.pending = Pending::Attackers;
            }
            Step::Blockers if self.may_block().next().is_some() => {
                self.pending = Pending::Blockers;
            }
            Step::Damage => self.combat_damage(),
            Step::Cleanup if self.ids(active, Zone::Hand).len() > MAX_HAND => {
                self.pending = Pending::Discard;
            }
            Step::Cleanup => self.end_turn(),
            _ => self.open(active),
        }
    }

    /// Both players passed on an empty stack.
    fn end_step(&mut self) {
        for seat in self.table.seats() {
            if !self.pool(seat).is_empty() {
                self.happen(Event::ManaLost(seat));
            }
        }
        if self.step == Step::EndCombat {
            let fighters: Vec<Id> = self
                .ids(0, Zone::Battlefield)
                .iter()
                .copied()
                .filter(|&id| self.of(id).attacking != 0 || self.of(id).blocking != 0)
                .collect();
            for id in fighters {
                self.happen(Event::LeftCombat(id));
            }
        }
        // CR 508.8
        let peace = self.step == Step::Attackers && self.attackers().next().is_none();
        self.begin(if peace {
            Step::EndCombat
        } else {
            self.step.next()
        });
    }

    /// The end of the cleanup step. Nothing can put a state-based action or a trigger there yet, so
    /// nobody gets priority (CR 514.3a).
    pub(crate) fn end_turn(&mut self) {
        let hurt: Vec<Id> = self
            .ids(0, Zone::Battlefield)
            .iter()
            .copied()
            .filter(|&id| self.of(id).damage > 0)
            .collect();
        for id in hurt {
            self.happen(Event::DamageRemoved(id));
        }
        self.begin_turn(self.turn() + 1, self.defender());
    }

    fn draw(&mut self, seat: Seat) {
        match self.ids(seat, Zone::Library).first() {
            Some(&top) => self.move_to(seat, top, Zone::Hand),
            None => self.happen(Event::DrewNothing(seat)),
        }
    }

    // ---- priority (CR 117) ----

    /// The player gets priority, once the state-based actions are done.
    pub(crate) fn open(&mut self, seat: Seat) {
        self.holder = seat;
        self.pending = Pending::Priority;
        while self.state_based() {}
    }

    pub(crate) fn pass(&mut self) {
        self.passes += 1;
        if self.passes < 2 {
            return self.open(3 - self.holder);
        }
        self.passes = 0;
        match self.ids(0, Zone::Stack).last() {
            // CR 608.3: a permanent spell becomes a permanent.
            Some(&top) => {
                self.move_to(self.of(top).controller, top, Zone::Battlefield);
                self.open(self.active());
            }
            None => self.end_step(),
        }
    }

    // ---- state-based actions (CR 704) ----

    /// Does all that apply at once. Returns whether to check again; a question or the end of the game
    /// stops it.
    fn state_based(&mut self) -> bool {
        let dry = std::mem::take(&mut self.dry);
        let losers: Vec<(Seat, Loss)> = self
            .table
            .seats()
            .filter_map(|s| {
                let life = (self.life(s) <= 0).then_some((s, Loss::Life)); // 704.5a
                life.or(dry.contains(&s).then_some((s, Loss::EmptyLibrary))) // 704.5b
            })
            .collect();
        if !losers.is_empty() {
            self.lose(&losers);
            return false;
        }
        let field = self.ids(0, Zone::Battlefield);
        let mut dead: Vec<Id> = field
            .iter()
            .copied()
            .filter(|&id| {
                let (def, damage) = (self.def(id), self.of(id).damage);
                // 704.5f and 704.5g
                def.creature && i64::from(damage) >= i64::from(def.toughness)
            })
            .collect();
        // 704.5j
        for &id in field.iter().filter(|&&id| self.def(id).legendary) {
            let same = self.namesakes(id);
            if same.len() > 1 && !same.iter().any(|i| self.legends.contains(i)) {
                self.pending = Pending::Legend(id);
                return false;
            }
            if same.len() > 1 && !self.legends.contains(&id) && !dead.contains(&id) {
                dead.push(id);
            }
        }
        self.legends.clear();
        for &id in &dead {
            self.move_to(self.of(id).owner, id, Zone::Graveyard);
        }
        !dead.is_empty()
    }

    /// The legendary permanents with this name and this controller.
    pub(crate) fn namesakes(&self, id: Id) -> Vec<Id> {
        self.permanents(self.of(id).controller)
            .filter(|&i| self.def(i).legendary && self.def(i).name == self.def(id).name)
            .collect()
    }

    pub(crate) fn lose(&mut self, losers: &[(Seat, Loss)]) {
        for &(seat, loss) in losers {
            self.happen(Event::Lost(seat, loss));
        }
        let winner = match losers {
            [(seat, _)] => 3 - seat,
            _ => 0, // CR 104.4a
        };
        self.happen(Event::Over { winner });
    }
}
