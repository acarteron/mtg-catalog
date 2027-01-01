//! Steps, priority and state-based actions.
use crate::{Event, Game, Id, Loss, MAX_HAND, Pending, Seat, Step, Trait};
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
            FirstDamage => Damage,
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
            Step::FirstDamage | Step::Damage | Step::EndCombat => Phase::Damage,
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
                    if !self.frozen.contains(&id) {
                        self.happen(Event::Untapped(id));
                    }
                }
                let thawed: Vec<Id> = self.permanents(active).collect();
                self.frozen.retain(|id| !thawed.contains(id));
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
            Step::Blockers if self.may_block().iter().any(|(_, a)| !a.is_empty()) => {
                self.pending = Pending::Blockers;
            }
            Step::FirstDamage => {
                self.struck = self
                    .fighters()
                    .filter(|&id| self.strikes_first(id))
                    .collect();
                self.combat_damage();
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
            for id in self.fighters().collect::<Vec<Id>>() {
                self.happen(Event::LeftCombat(id));
            }
        }
        self.last.clear();
        // CR 514.3a
        if self.step == Step::Cleanup {
            return self.begin(Step::Cleanup);
        }
        // CR 508.8
        let peace = self.step == Step::Attackers && self.attackers().next().is_none();
        self.begin(if peace {
            Step::EndCombat
        } else if self.step == Step::Blockers && self.fighters().any(|id| self.strikes_first(id)) {
            Step::FirstDamage
        } else {
            self.step.next()
        });
    }

    /// The end of the cleanup step: damage and effects wear off together (CR 514.2).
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
        if self.fog || !self.lasting.is_empty() {
            self.happen(Event::EffectsEnd);
        }
        // CR 514.3a: players only get priority if something happens then.
        if self.state_based() {
            return self.open(self.active());
        }
        self.begin_turn(self.turn() + 1, self.defender());
    }

    pub(crate) fn draw(&mut self, seat: Seat) {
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
            Some(&top) => self.resolve(top),
            None => self.end_step(),
        }
    }

    // ---- state-based actions (CR 704) ----

    /// Does all that apply at once. Returns whether to check again; a question or the end of the game
    /// stops it.
    fn state_based(&mut self) -> bool {
        let dry = std::mem::take(&mut self.dry);
        let poisoned = std::mem::take(&mut self.poisoned);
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
                let (damage, toughness) = (i64::from(self.of(id).damage), self.toughness(id));
                // 704.5f, then 704.5g and 704.5h
                let hurt = damage >= i64::from(toughness) || poisoned.contains(&id);
                self.creature(id)
                    && (toughness <= 0 || (hurt && !self.has(id, &Trait::Indestructible)))
            })
            .collect();
        // 704.5j
        for &id in field.iter().filter(|&&id| self.def(id).legendary()) {
            let same = self.namesakes(id);
            if same.len() > 1 && !same.iter().any(|i| self.legends.contains(i)) {
                self.poisoned = poisoned; // All at once, after the choice.
                self.pending = Pending::Legend(id);
                return false;
            }
            if same.len() > 1 && !self.legends.contains(&id) && !dead.contains(&id) {
                dead.push(id);
            }
        }
        self.legends.clear();
        for &id in &dead {
            self.bury(id);
        }
        !dead.is_empty()
    }

    /// The legendary permanents with this name and this controller.
    pub(crate) fn namesakes(&self, id: Id) -> Vec<Id> {
        self.permanents(self.of(id).controller)
            .filter(|&i| self.def(i).legendary() && self.def(i).name == self.def(id).name)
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
