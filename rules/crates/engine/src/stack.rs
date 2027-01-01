//! Casting spells, activating abilities and resolving them (CR 601, 602, 608).
//!
//! A play is announced first: its mode, its targets, and what is sacrificed or discarded for it. Nothing
//! changes on the table until everything is chosen, so the player can still go back.
use crate::program::{Act, Activated, Place, Price, Program, What, Who};
use crate::{Ask, Change, Event, Game, Id, Pending, Play, Result, Seat, Step, Target, ensure};
use mtg_oracle::ir::CardType;
use mtg_proto::game::Zone;
use serde::{Deserialize, Serialize};

/// A play being announced by the player who has priority.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Announced {
    play: Play,
    mode: Option<usize>,
    /// One list for each slot already answered.
    targets: Vec<Vec<Target>>,
    sacrificed: Option<Vec<Id>>,
    discarded: Option<Vec<Id>>,
}

/// An instant, a sorcery or an ability on the stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Waiting {
    /// The object that the text calls "this". For a spell, itself.
    pub source: Id,
    pub ability: bool,
    /// Exiled when it leaves the stack.
    pub flashback: bool,
    pub program: Program,
    pub targets: Vec<Vec<Target>>,
}

/// The one that resolves. It may stop in the middle to ask something.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Resolving {
    id: Id,
    seat: Seat,
    source: Id,
    program: Program,
    /// Only the legal ones are left.
    targets: Vec<Vec<Target>>,
    /// The instruction being followed.
    at: usize,
    /// For a choice of several players: how many have answered, and what was chosen (CR 608.2e).
    asked: usize,
    chosen: Vec<Id>,
}

impl Game {
    // ---- what may be played ----

    fn sorcery_speed(&self, seat: Seat) -> bool {
        seat == self.active()
            && matches!(self.step, Step::Main1 | Step::Main2)
            && self.ids(0, Zone::Stack).is_empty()
    }

    pub(crate) fn plays(&self, seat: Seat) -> Vec<Play> {
        let mut plays = vec![Play::Pass];
        let slow = self.sorcery_speed(seat);
        let funds = self.funds(seat, 0);
        for zone in [Zone::Hand, Zone::Graveyard] {
            for &id in self.ids(seat, zone) {
                let def = self.def(id);
                // CR 305.1
                if def.land() && zone == Zone::Hand && slow && !self.land_played {
                    plays.push(Play::Land(id));
                }
                let fast = def.is(CardType::Instant) || def.traits.contains(&crate::Trait::Flash);
                let price = self.price(Play::Cast(id)).filter(|_| slow || fast);
                if price.is_some_and(|p| funds.pay(&p.mana) && self.payable(seat, id, p))
                    && (def.modes.is_empty() || self.open_modes(seat, id).next().is_some())
                {
                    plays.push(Play::Cast(id));
                }
            }
        }
        for place in [Place::Hand, Place::Graveyard, Place::Battlefield] {
            for &id in self.ids(seat, place.zone()) {
                let o = self.of(id);
                if o.controller != seat {
                    continue;
                }
                for (i, a) in self.def(id).abilities.iter().enumerate() {
                    let timely = (!a.sorcery || slow)
                        && (!a.your_turn || seat == self.active())
                        && !(a.once && self.used.contains(&(id, i)));
                    if a.from == place && timely && self.can_activate(seat, id, a, &funds) {
                        plays.push(Play::Activate(id, i));
                    }
                }
            }
        }
        for id in self.sources(seat) {
            plays.extend(self.def(id).mana.iter().map(|&c| Play::Mana(id, c)));
        }
        plays
    }

    fn can_activate(&self, seat: Seat, id: Id, a: &Activated, all: &crate::mana::Funds) -> bool {
        // What is tapped for its own cost gives no mana.
        let funded = if a.price.tap && !a.price.mana.is_nothing() {
            self.funds(seat, id).pay(&a.price.mana)
        } else {
            all.pay(&a.price.mana)
        };
        funded && self.payable(seat, id, &a.price) && self.aimed(seat, id, &a.program)
    }

    /// What it costs to cast this card from where it is.
    fn price(&self, play: Play) -> Option<&Price> {
        match play {
            Play::Cast(id) if self.of(id).zone == Zone::Graveyard => {
                self.def(id).flashback.as_ref()
            }
            Play::Cast(id) => self.def(id).price.as_ref(),
            Play::Activate(id, i) => Some(&self.def(id).abilities[i].price),
            _ => None,
        }
    }

    /// Whether all but the mana can be paid.
    fn payable(&self, seat: Seat, id: Id, price: &Price) -> bool {
        let o = self.of(id);
        let sick = self.creature(id) && !self.ready(id);
        (!price.tap || (!o.tapped && !sick))
            && i64::from(self.life(seat)) >= i64::from(price.life)
            && self.expendable(seat, id, price).len() >= price.sacrifice.as_ref().map_or(0, |s| s.0)
            && self.spare(seat, id).len() >= price.discard
    }
    /// What can be sacrificed for the price.
    fn expendable(&self, seat: Seat, id: Id, price: &Price) -> Vec<Id> {
        let Some((_, f)) = &price.sacrifice else {
            return vec![];
        };
        self.permanents(seat)
            .filter(|&p| self.accepts(f, p, id, seat) && !(price.sacrifice_this && p == id))
            .collect()
    }
    /// The hand, without the card being played.
    fn spare(&self, seat: Seat, id: Id) -> Vec<Id> {
        let hand = self.ids(seat, Zone::Hand).iter().copied();
        hand.filter(|&c| c != id).collect()
    }

    /// Whether every target can be found.
    fn aimed(&self, seat: Seat, source: Id, p: &Program) -> bool {
        p.slots
            .iter()
            .all(|s| self.targets(s, source, seat).len() >= s.min)
    }
    fn open_modes(&self, seat: Seat, id: Id) -> impl Iterator<Item = usize> + '_ {
        let modes = self.def(id).modes.iter().enumerate();
        modes
            .filter(move |(_, p)| self.aimed(seat, id, p))
            .map(|(i, _)| i)
    }

    // ---- announcing (CR 601.2b to 601.2h) ----

    pub(crate) fn announce(&mut self, seat: Seat, play: Play) {
        self.announced = Some(Announced {
            play,
            mode: None,
            targets: vec![],
            sacrificed: None,
            discarded: None,
        });
        self.go_on(seat);
    }

    fn announced(&self) -> &Announced {
        self.announced.as_ref().expect("something is announced")
    }
    fn announced_id(&self) -> Id {
        match self.announced().play {
            Play::Cast(id) | Play::Activate(id, _) => id,
            _ => unreachable!("nothing to choose"),
        }
    }
    fn announced_program(&self) -> Option<&Program> {
        let a = self.announced();
        match a.play {
            Play::Cast(id) => self.def(id).modes.get(a.mode?),
            Play::Activate(id, i) => Some(&self.def(id).abilities[i].program),
            _ => None,
        }
    }

    /// The next choice to make, if any is left.
    pub(crate) fn choice(&self, seat: Seat) -> Option<Ask> {
        let (a, id) = (self.announced(), self.announced_id());
        let casting = matches!(a.play, Play::Cast(_));
        if casting && a.mode.is_none() && self.def(id).modes.len() > 1 {
            return Some(Ask::Mode(self.open_modes(seat, id).collect()));
        }
        if let Some(slot) = self
            .announced_program()
            .and_then(|p| p.slots.get(a.targets.len()))
        {
            return Some(Ask::Targets {
                source: id,
                slot: a.targets.len(),
                among: self.targets(slot, id, seat),
                min: slot.min,
                max: slot.max,
            });
        }
        let price = self.price(a.play).expect("it has a price");
        if let (Some((count, _)), None) = (&price.sacrifice, &a.sacrificed) {
            return Some(Ask::Sacrifice {
                among: self.expendable(seat, id, price),
                count: *count,
            });
        }
        (price.discard > 0 && a.discarded.is_none()).then(|| Ask::Discard {
            hand: self.spare(seat, id),
            count: price.discard,
        })
    }

    /// Asks the next choice, or plays it for good.
    pub(crate) fn go_on(&mut self, seat: Seat) {
        if let (Play::Cast(id), None) = (self.announced().play, self.announced().mode)
            && self.def(id).modes.len() == 1
        {
            self.announced.as_mut().expect("it is there").mode = Some(0);
        }
        match self.choice(seat) {
            Some(Ask::Targets { among, .. }) if among.is_empty() => {
                self.aim(vec![]);
                self.go_on(seat);
            }
            Some(_) => self.pending = Pending::Announce,
            None => {
                let a = self.announced.take().expect("it is there");
                self.passes = 0;
                match a.play {
                    Play::Cast(id) => self.cast(seat, id, a),
                    Play::Activate(id, i) => self.activate(seat, id, i, a),
                    _ => unreachable!("nothing to choose"),
                }
                self.open(seat); // CR 117.3c
            }
        }
    }
    pub(crate) fn set_mode(&mut self, mode: usize) {
        self.announced.as_mut().expect("it is there").mode = Some(mode);
    }
    pub(crate) fn aim(&mut self, targets: Vec<Target>) {
        let a = self.announced.as_mut().expect("it is there");
        a.targets.push(targets);
    }
    pub(crate) fn set_sacrificed(&mut self, ids: &[Id]) {
        self.announced.as_mut().expect("it is there").sacrificed = Some(ids.to_vec());
    }
    pub(crate) fn set_discarded(&mut self, ids: &[Id]) {
        self.announced.as_mut().expect("it is there").discarded = Some(ids.to_vec());
    }

    fn cast(&mut self, seat: Seat, id: Id, a: Announced) {
        let flashback = self.of(id).zone == Zone::Graveyard;
        let price = self.price(a.play).expect("it can be cast").clone();
        let program = a.mode.map(|m| self.def(id).modes[m].clone());
        self.move_to(seat, id, Zone::Stack);
        let on_stack = *self.ids(0, Zone::Stack).last().expect("it was just put");
        if let Some(program) = program {
            self.wait(
                on_stack,
                Waiting {
                    source: on_stack,
                    ability: false,
                    flashback,
                    program,
                    targets: a.targets.clone(),
                },
            );
        }
        self.pay_all(seat, on_stack, &price, &a);
    }

    fn activate(&mut self, seat: Seat, id: Id, i: usize, a: Announced) {
        let Activated {
            price,
            program,
            once,
            mana,
            ..
        } = self.def(id).abilities[i].clone();
        if once {
            self.used.insert((id, i));
        }
        if mana {
            // CR 605.3b
            self.pay_all(seat, id, &price, &a);
            for act in &program.acts {
                if let Act::AddMana(colours) = act {
                    for &c in colours {
                        self.happen(Event::ManaAdded(seat, c));
                    }
                }
            }
            return;
        }
        let on_stack = self.table.put_ability(seat, self.of(id).card);
        self.happen(Event::Activated {
            id: on_stack,
            source: id,
        });
        self.wait(
            on_stack,
            Waiting {
                source: id,
                ability: true,
                flashback: false,
                program,
                targets: a.targets.clone(),
            },
        );
        self.pay_all(seat, id, &price, &a);
    }

    fn wait(&mut self, id: Id, w: Waiting) {
        let targets: Vec<Target> = w.targets.iter().flatten().copied().collect();
        self.waiting.insert(id, w);
        for target in targets {
            self.happen(Event::Targets { id, target });
        }
    }

    /// Mana first, so that what is sacrificed can still give some.
    fn pay_all(&mut self, seat: Seat, id: Id, price: &Price, a: &Announced) {
        let spared = if price.tap { id } else { 0 };
        self.pay(seat, &price.mana, spared);
        if price.tap {
            self.happen(Event::Tapped(id));
        }
        if price.life > 0 {
            let amount = price.life; // CR 119.4
            self.happen(Event::LifeLost { seat, amount });
        }
        let sacrificed = a.sacrificed.iter().flatten().copied();
        for id in sacrificed.chain(price.sacrifice_this.then_some(id)) {
            self.bury(id);
        }
        let discarded = a.discarded.iter().flatten().copied();
        for id in discarded.chain(price.discard_this.then_some(id)) {
            self.bury(id);
        }
    }

    pub(crate) fn bury(&mut self, id: Id) {
        self.move_to(self.of(id).owner, id, Zone::Graveyard);
    }

    /// Whether it is an ability and not a card.
    pub fn is_ability(&self, id: Id) -> bool {
        self.waiting.get(&id).is_some_and(|w| w.ability)
    }
    /// What this spell or ability on the stack aims at, and where the ability comes from.
    pub fn aims(&self, id: Id) -> Vec<Target> {
        let w = self.waiting.get(&id);
        w.iter()
            .flat_map(|w| w.targets.iter().flatten())
            .copied()
            .collect()
    }

    // ---- resolving (CR 608) ----

    pub(crate) fn resolve(&mut self, id: Id) {
        let seat = self.of(id).controller;
        let Some(w) = self.waiting.get(&id).cloned() else {
            // CR 608.3: a permanent spell becomes a permanent.
            self.move_to(seat, id, Zone::Battlefield);
            return self.open(self.active());
        };
        let aimed = w.targets.iter().flatten().count();
        let mut targets = w.targets;
        for (slot, aims) in w.program.slots.iter().zip(&mut targets) {
            let legal = self.targets(slot, w.source, seat);
            aims.retain(|t| legal.contains(t));
        }
        // CR 608.2b
        if aimed > 0 && targets.iter().all(Vec::is_empty) {
            self.happen(Event::Fizzled(id));
            self.leave_stack(id);
            return self.open(self.active());
        }
        self.happen(Event::Resolves(id));
        self.resolving = Some(Resolving {
            id,
            seat,
            source: w.source,
            program: w.program,
            targets,
            at: 0,
            asked: 0,
            chosen: vec![],
        });
        self.follow_program();
    }

    /// CR 608.2n. It may have moved by itself.
    fn leave_stack(&mut self, id: Id) {
        if !self.exists(id) {
        } else if self.is_ability(id) {
            self.happen(Event::AbilityLeft(id));
        } else {
            self.bury(id);
        }
    }

    /// Follows the instructions until one needs an answer.
    pub(crate) fn follow_program(&mut self) {
        while let Some(r) = &self.resolving {
            let (id, at) = (r.id, r.at);
            let Some(act) = r.program.acts.get(at).cloned() else {
                self.resolving = None;
                self.became.clear();
                self.leave_stack(id);
                return self.open(self.active());
            };
            if !self.perform(act) {
                self.pending = Pending::Choice;
                return;
            }
            let r = self.resolving.as_mut().expect("it still resolves");
            (r.at, r.asked) = (at + 1, 0);
            r.chosen.clear();
        }
    }

    fn resolving(&self) -> &Resolving {
        self.resolving.as_ref().expect("something resolves")
    }

    /// The question of the instruction being followed: who, and what.
    pub(crate) fn instruction_choice(&self) -> (Seat, Ask) {
        let r = self.resolving();
        match &r.program.acts[r.at] {
            Act::Scry(n) => {
                let library = self.ids(r.seat, Zone::Library);
                let top = library[..*n.min(&library.len())].to_vec();
                (r.seat, Ask::Scry(top))
            }
            act => {
                let (who, count) = match act {
                    Act::Discard(w, n) | Act::Sacrifice(w, n, _) => (w, *n),
                    _ => unreachable!("nothing to choose"),
                };
                let seat = self.seats(who)[r.asked];
                let among = self.choosable(act, seat);
                let count = count.min(among.len());
                let ask = match act {
                    Act::Discard(..) => Ask::Discard { hand: among, count },
                    _ => Ask::Sacrifice { among, count },
                };
                (seat, ask)
            }
        }
    }
    fn choosable(&self, act: &Act, seat: Seat) -> Vec<Id> {
        match act {
            Act::Sacrifice(_, _, f) => self
                .permanents(seat)
                // "you control" is said by the instruction, whoever controls the spell.
                .filter(|&id| self.accepts(f, id, self.resolving().source, seat))
                .collect(),
            _ => self.ids(seat, Zone::Hand).to_vec(),
        }
    }
    pub(crate) fn chosen(&mut self, ids: &[Id]) {
        let r = self.resolving.as_mut().expect("something resolves");
        r.chosen.extend(ids);
        r.asked += 1;
        self.follow_program();
    }
    pub(crate) fn scried(&mut self, seat: Seat, top: &[Id], bottom: &[Id]) {
        for &id in bottom {
            self.happen(Event::Placed {
                seat,
                from_id: id,
                to_id: 0,
                top: false,
            });
        }
        for &id in top.iter().rev() {
            self.happen(Event::Placed {
                seat,
                from_id: id,
                to_id: 0,
                top: true,
            });
        }
        self.resolving.as_mut().expect("something resolves").at += 1;
        self.follow_program();
    }

    /// In the order of the turn (CR 101.4).
    fn seats(&self, who: &Who) -> Vec<Seat> {
        let r = self.resolving();
        match who {
            Who::You => vec![r.seat],
            Who::Opponents => vec![3 - r.seat],
            Who::Each => vec![self.active(), self.defender()],
            Who::Slot(i) => r.targets[*i]
                .iter()
                .filter_map(|t| match t {
                    Target::Player(seat) => Some(*seat),
                    Target::Object(_) => None,
                })
                .collect(),
            Who::ControllerOf(i) => r.targets[*i]
                .iter()
                .filter_map(|t| match t {
                    Target::Object(id) => Some(self.known(*id).controller),
                    Target::Player(_) => None,
                })
                .collect(),
        }
    }
    /// The objects that the instruction acts on, as far as they are still there.
    fn objects(&self, what: &What) -> Vec<Id> {
        let r = self.resolving();
        let mut ids: Vec<Id> = match what {
            What::This => vec![r.source],
            What::All(f) => self.all(f, r.source, r.seat),
            What::Players(_) => vec![],
            What::Slot(i) => r.targets[*i]
                .iter()
                .filter_map(|t| match t {
                    Target::Object(id) => Some(*id),
                    Target::Player(_) => None,
                })
                .collect(),
        };
        ids.retain(|&id| self.exists(id));
        ids
    }
    /// The same, where the spell itself has just put them (CR 400.7j).
    fn followed(&self, what: &What) -> Vec<Id> {
        let r = self.resolving();
        match what {
            What::Slot(i) => r.targets[*i]
                .iter()
                .filter_map(|t| match t {
                    Target::Object(id) => Some(*self.became.get(id).unwrap_or(id)),
                    Target::Player(_) => None,
                })
                .filter(|&id| self.exists(id))
                .collect(),
            _ => self.objects(what),
        }
    }
    fn permanents_of(&self, what: &What) -> Vec<Id> {
        let mut ids = self.objects(what);
        ids.retain(|&id| self.of(id).zone == Zone::Battlefield);
        ids
    }

    /// Carries out one instruction. False: a player must choose first.
    fn perform(&mut self, act: Act) -> bool {
        let (you, source) = (self.resolving().seat, self.resolving().source);
        match &act {
            Act::Draw(who, n) => {
                for seat in self.seats(who) {
                    for _ in 0..*n {
                        self.draw(seat);
                    }
                }
            }
            Act::Discard(who, n) | Act::Sacrifice(who, n, _) => {
                let seats = self.seats(who);
                while let Some(&seat) = seats.get(self.resolving().asked) {
                    let among = self.choosable(&act, seat);
                    if among.len() > *n {
                        return false;
                    }
                    let r = self.resolving.as_mut().expect("it resolves");
                    r.chosen.extend(among);
                    r.asked += 1;
                }
                for id in self.resolving().chosen.clone() {
                    self.bury(id);
                }
            }
            Act::DiscardHand(who) => {
                for seat in self.seats(who) {
                    for id in self.ids(seat, Zone::Hand).to_vec() {
                        self.bury(id);
                    }
                }
            }
            Act::SacrificeThis => {
                for id in self.permanents_of(&What::This) {
                    if self.of(id).controller == you {
                        self.bury(id);
                    }
                }
            }
            Act::GainLife(who, n) => {
                for seat in self.seats(who) {
                    self.happen(Event::LifeGained { seat, amount: *n });
                }
            }
            Act::LoseLife(who, n) => {
                for seat in self.seats(who) {
                    self.happen(Event::LifeLost { seat, amount: *n });
                }
            }
            Act::Mill(who, n) => {
                for seat in self.seats(who) {
                    let library = self.ids(seat, Zone::Library).iter();
                    for id in library.copied().take(*n).collect::<Vec<Id>>() {
                        self.bury(id);
                    }
                }
            }
            Act::Scry(n) => {
                let library = self.ids(you, Zone::Library);
                let top = library[..*n.min(&library.len())].to_vec();
                for &id in &top {
                    self.happen(Event::Looked { seat: you, id });
                }
                return top.is_empty();
            }
            Act::AddMana(colours) => {
                for &c in colours {
                    self.happen(Event::ManaAdded(you, c));
                }
            }
            Act::Damage {
                source: by,
                amount,
                to,
            } => {
                let by = match by {
                    What::This => vec![source],
                    by => self.permanents_of(by),
                };
                let mut hit: Vec<Target> = match to {
                    What::Players(who) => self.seats(who).into_iter().map(Target::Player).collect(),
                    to => {
                        let ids = self.permanents_of(to).into_iter();
                        ids.filter(|&id| self.creature(id))
                            .map(Target::Object)
                            .collect()
                    }
                };
                if let What::Slot(i) = to {
                    let aims = self.resolving().targets[*i].iter();
                    hit.extend(aims.filter(|t| matches!(t, Target::Player(_))));
                }
                for source in by {
                    for &target in &hit {
                        self.hurt(source, target, *amount, false);
                    }
                }
            }
            Act::Destroy(what) => {
                for id in self.permanents_of(what) {
                    if !self.has(id, &crate::Trait::Indestructible) {
                        self.bury(id);
                    }
                }
            }
            Act::Exile(what) => {
                for id in self.followed(what) {
                    self.move_to(self.of(id).owner, id, Zone::Exile);
                }
            }
            Act::ToHand(what) => {
                for id in self.followed(what) {
                    self.move_to(self.of(id).owner, id, Zone::Hand);
                }
            }
            Act::ToBattlefield {
                what,
                tapped,
                yours,
            } => {
                for id in self.followed(what) {
                    // CR 304.4 and 307.4
                    if self.of(id).zone == Zone::Battlefield || self.def(id).instructions() {
                        continue;
                    }
                    let seat = if *yours { you } else { self.of(id).owner };
                    self.arrive(seat, id, Zone::Battlefield, *tapped);
                }
            }
            Act::Tap(what) => {
                for id in self.permanents_of(what) {
                    if !self.of(id).tapped {
                        self.happen(Event::Tapped(id));
                    }
                }
            }
            Act::Untap(what) => {
                for id in self.permanents_of(what) {
                    if self.of(id).tapped {
                        self.happen(Event::Untapped(id));
                    }
                }
            }
            Act::SkipUntap(what) => {
                for id in self.permanents_of(what) {
                    self.happen(Event::Frozen(id));
                }
            }
            Act::Counter(what) => {
                for id in self.objects(what) {
                    self.happen(Event::Countered(id));
                    self.bury(id);
                }
            }
            Act::Change(what, changes) => {
                // CR 611.2c: what it applies to is settled now.
                for id in self.permanents_of(what) {
                    for change in changes {
                        let change: Change = change.clone();
                        self.happen(Event::Changed { id, change });
                    }
                }
            }
            Act::Fight(a, b) => {
                let (a, b) = (self.permanents_of(a), self.permanents_of(b));
                // CR 701.14b
                if let ([a], [b]) = (&a[..], &b[..])
                    && self.creature(*a)
                    && self.creature(*b)
                {
                    let (p, q) = (self.power(*a).max(0) as u32, self.power(*b).max(0) as u32);
                    self.hurt(*a, Target::Object(*b), p, false);
                    self.hurt(*b, Target::Object(*a), q, false);
                }
            }
            Act::Fog => self.happen(Event::Fog),
        }
        true
    }

    /// A source deals damage, unless there is none to deal (CR 120.8).
    pub(crate) fn hurt(&mut self, source: Id, target: Target, amount: u32, combat: bool) {
        if amount > 0 {
            self.happen(Event::Damage {
                source,
                target,
                amount,
                combat,
            });
        }
    }
}

/// Checks a choice of targets against the question.
pub(crate) fn aims_well(aims: &[Target], among: &[Target], min: usize, max: usize) -> Result<()> {
    ensure((min..=max).contains(&aims.len()), "not that many targets")?;
    for (i, t) in aims.iter().enumerate() {
        ensure(among.contains(t), "it cannot be a target")?;
        ensure(!aims[..i].contains(t), "the same target twice")?; // CR 601.2c
    }
    Ok(())
}
