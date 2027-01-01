use crate::chance::Chance;
use crate::{
    HAND_SIZE, Id, MAX_OBJECTS, Object, Refused, Result, Seat, Table, ensure, illegal, refuse,
    shared,
};
use mtg_proto::game::{
    self as pb, Card, ErrorCode, Happened, Motion, Mulligan, Phase, Zone, command::Action,
    happened::Kind,
};
use std::collections::{BTreeMap, BTreeSet};

/// Bound of every number a player can grow.
const LIMIT: i32 = 1_000_000;

/// Where and how a card arrives.
#[derive(Default, Clone, Copy)]
pub(crate) struct Arrival {
    pub(crate) first: bool,
    pub(crate) face_down: bool,
    pub(crate) tapped: bool,
    pub(crate) x: u32,
    pub(crate) y: u32,
}

fn happened(kind: Kind) -> Happened {
    Happened {
        kind: kind as i32,
        ..Default::default()
    }
}

fn zone_of(zone: i32) -> Result<Zone> {
    match Zone::try_from(zone) {
        Ok(z) if z != Zone::Unspecified => Ok(z),
        _ => illegal("unknown zone"),
    }
}

fn text(s: &str, max: usize) -> Result<()> {
    ensure(
        !s.trim().is_empty() && s.chars().count() <= max,
        "the text is empty or too long",
    )
}

fn add(value: i32, delta: i32) -> Result<i32> {
    match value.checked_add(delta) {
        Some(v) if delta != 0 && v.abs() <= LIMIT && delta.abs() <= LIMIT => Ok(v),
        _ => illegal("bad number"),
    }
}

fn add_counters(counters: &mut BTreeMap<String, i32>, kind: &str, delta: i32) -> Result<()> {
    text(kind, 40)?;
    let n = add(counters.get(kind).copied().unwrap_or(0), delta)?;
    ensure(n >= 0, "not that many counters")?;
    if n == 0 {
        counters.remove(kind);
    } else {
        counters.insert(kind.into(), n);
    }
    Ok(())
}

impl Table {
    /// The state after the action, and what to tell about it. `seed` is 32 bytes that nobody could guess.
    pub fn act(&self, seat: Seat, action: &Action, seed: &[u8]) -> Result<(Table, Happened)> {
        ensure(self.seats().contains(&seat), "no such seat")?;
        if self.finished && !matches!(action, Action::Chat(_)) {
            return refuse(ErrorCode::GameOver, "the game is over");
        }
        ensure(
            !self.player(seat).conceded || matches!(action, Action::Chat(_)),
            "you have conceded",
        )?;
        let mut next = self.clone();
        let happened = next.run(seat, action, &mut Chance::new(seed)?)?;
        next.seq += 1;
        Ok((next, happened))
    }

    fn run(&mut self, seat: Seat, action: &Action, chance: &mut Chance) -> Result<Happened> {
        match action {
            Action::Draw(a) => {
                let n = self.available(seat, a.count, Zone::Library)?;
                Ok(Happened {
                    motions: self.draw(seat, n),
                    ..happened(Kind::Draw)
                })
            }
            Action::Move(a) => self.move_objects(seat, a),
            Action::MoveTop(a) => {
                let whose = if a.seat == 0 { seat } else { a.seat };
                ensure(self.seats().contains(&whose), "no such seat")?;
                if whose != seat && !self.player(whose).automatic {
                    return refuse(ErrorCode::NotYours, "it belongs to another player");
                }
                let n = self.available(whose, a.count, Zone::Library)?;
                let to = zone_of(a.to)?;
                ensure(to != Zone::Library, "it is already there")?;
                let ids = self.player(whose).library[..n].to_vec();
                let how = Arrival {
                    face_down: a.face_down,
                    ..Default::default()
                };
                self.arrive(seat, &ids, to, how, Kind::Move)
            }
            Action::Shuffle(_) => {
                self.shuffle(seat, chance);
                Ok(happened(Kind::Shuffle))
            }
            Action::Tap(a) => {
                self.each_once(seat, &a.ids)?;
                for id in &a.ids {
                    self.on_battlefield(seat, *id)?.tapped = a.tapped;
                }
                Ok(Happened {
                    ids: a.ids.clone(),
                    ..happened(if a.tapped { Kind::Tap } else { Kind::Untap })
                })
            }
            Action::UntapAll(_) => {
                let mut ids = vec![];
                for (id, o) in &mut self.objects {
                    if o.controller == seat && o.tapped {
                        o.tapped = false;
                        ids.push(*id);
                    }
                }
                Ok(Happened {
                    ids,
                    ..happened(Kind::Untap)
                })
            }
            Action::Place(a) => {
                ensure(a.x <= 1000 && a.y <= 1000, "outside the battlefield")?;
                let o = self.on_battlefield(seat, a.id)?;
                (o.x, o.y) = (a.x, a.y);
                Ok(Happened {
                    ids: vec![a.id],
                    ..happened(Kind::Place)
                })
            }
            Action::AddCounters(a) if a.id == 0 => {
                add_counters(&mut self.player_mut(seat).counters, &a.kind, a.delta)?;
                Ok(Happened {
                    seat,
                    amount: a.delta,
                    text: a.kind.clone(),
                    ..happened(Kind::Counters)
                })
            }
            Action::AddCounters(a) => {
                let o = self.mine(seat, a.id)?;
                ensure(o.present(0), "it is not on the table")?;
                add_counters(&mut o.counters, &a.kind, a.delta)?;
                Ok(Happened {
                    ids: vec![a.id],
                    amount: a.delta,
                    text: a.kind.clone(),
                    ..happened(Kind::Counters)
                })
            }
            Action::ChangeLife(a) => {
                let p = self.player_mut(seat);
                p.life = add(p.life, a.delta)?;
                Ok(Happened {
                    seat,
                    amount: a.delta,
                    ..happened(Kind::Life)
                })
            }
            Action::TurnOver(a) => {
                let o = self.mine(seat, a.id)?;
                ensure(
                    matches!(o.zone(), Zone::Battlefield | Zone::Stack | Zone::Exile),
                    "it cannot be turned over there",
                )?;
                (o.face_down, o.turned) = (a.face_down, a.turned);
                Ok(Happened {
                    ids: vec![a.id],
                    ..happened(Kind::TurnOver)
                })
            }
            Action::Attach(a) => {
                self.on_battlefield(seat, a.id)?;
                if a.to != 0 {
                    let mut up = self.visible(seat, a.to)?;
                    ensure(
                        up.zone() == Zone::Battlefield,
                        "it is not on the battlefield",
                    )?;
                    ensure(a.to != a.id, "it cannot be attached to itself")?;
                    while up.attached_to != 0 {
                        ensure(
                            up.attached_to != a.id,
                            "they would be attached to each other",
                        )?;
                        up = &self.objects[&up.attached_to];
                    }
                }
                self.on_battlefield(seat, a.id)?.attached_to = a.to;
                Ok(Happened {
                    ids: vec![a.id, a.to],
                    ..happened(Kind::Attach)
                })
            }
            Action::CreateToken(a) => {
                text(&a.name, 100)?;
                ensure((1..=50).contains(&a.count), "1 to 50 tokens at once")?;
                ensure(a.x <= 1000 && a.y <= 1000, "outside the battlefield")?;
                ensure(
                    [&a.type_line, &a.power, &a.toughness]
                        .iter()
                        .all(|s| s.chars().count() <= 100),
                    "the text is too long",
                )?;
                let card = Card {
                    name: a.name.clone(),
                    type_line: a.type_line.clone(),
                    power: a.power.clone(),
                    toughness: a.toughness.clone(),
                    ..Default::default()
                };
                self.token(seat, card, false, a.count, a.x, a.y)
            }
            Action::Copy(a) => {
                let o = self.visible(seat, a.id)?;
                ensure(o.known(seat), "you do not know this card")?;
                let (card, turned, x, y) = (self.cards[o.card].clone(), o.turned, o.x, o.y);
                self.token(seat, card, turned, 1, x, y)
            }
            Action::GiveControl(a) => {
                ensure(self.seats().contains(&a.seat), "no such seat")?;
                let o = self.mine(seat, a.id)?;
                ensure(shared(o.zone()), "it is not on the table")?;
                ensure(o.controller != a.seat, "nothing would change")?;
                (o.controller, o.attacking, o.blocking) = (a.seat, 0, 0);
                for o in self.objects.values_mut().filter(|o| o.blocking == a.id) {
                    o.blocking = 0;
                }
                Ok(Happened {
                    ids: vec![a.id],
                    seat: a.seat,
                    ..happened(Kind::Control)
                })
            }
            Action::Look(a) => {
                let all = self.player(seat).library.len() as u32;
                let n = self.available(
                    seat,
                    if a.count == 0 { all } else { a.count },
                    Zone::Library,
                )?;
                for id in &self.players[seat as usize - 1].library[..n] {
                    self.objects.get_mut(id).expect("listed").show_to(seat);
                }
                Ok(Happened {
                    amount: n as i32,
                    ..happened(Kind::Look)
                })
            }
            Action::Reveal(a) => {
                self.each_once(seat, &a.ids)?;
                let seats = self.seats();
                for id in &a.ids {
                    let o = self.mine(seat, *id)?;
                    ensure(o.known(seat), "you do not know this card")?;
                    ensure(!o.present(0) || o.face_down, "everyone sees it")?;
                    seats.clone().for_each(|s| o.show_to(s));
                }
                Ok(Happened {
                    ids: a.ids.clone(),
                    ..happened(Kind::Reveal)
                })
            }
            Action::Conceal(_) => {
                for o in self
                    .objects
                    .values_mut()
                    .filter(|o| o.owner == seat && !o.present(0))
                {
                    o.seen_by = 0;
                }
                Ok(happened(Kind::Conceal))
            }
            Action::DiscardRandom(a) => {
                let n = self.available(seat, a.count, Zone::Hand)?;
                let mut ids = self.player(seat).hand.clone();
                chance.shuffle(&mut ids);
                self.arrive(
                    seat,
                    &ids[..n],
                    Zone::Graveyard,
                    Arrival::default(),
                    Kind::DiscardRandom,
                )
            }
            Action::TakeMulligan(_) => self.take_mulligan(seat, chance),
            Action::Keep(a) => self.keep(seat, &a.bottom),
            Action::Roll(a) => {
                ensure(
                    (2..=1000).contains(&a.sides) && (1..=20).contains(&a.count),
                    "2 to 1000 sides, 1 to 20 dice",
                )?;
                let rolls = (0..a.count)
                    .map(|_| 1 + chance.below(a.sides as usize) as u32)
                    .collect();
                Ok(Happened {
                    rolls,
                    amount: a.sides as i32,
                    ..happened(Kind::Roll)
                })
            }
            Action::Chat(a) => {
                text(&a.text, 500)?;
                Ok(Happened {
                    text: a.text.clone(),
                    ..happened(Kind::Chat)
                })
            }
            Action::SetPhase(a) => {
                ensure(self.active == seat, "it is not your turn")?;
                let phase = Phase::try_from(a.phase).unwrap_or(Phase::Unspecified);
                ensure(phase != Phase::Unspecified, "unknown phase")?;
                self.phase = a.phase;
                if !(Phase::Attackers..=Phase::Damage).contains(&phase) {
                    self.end_combat();
                }
                Ok(happened(Kind::Phase))
            }
            Action::EndTurn(_) => {
                ensure(self.active == seat, "it is not your turn")?;
                self.next_turn();
                Ok(happened(Kind::EndTurn))
            }
            Action::Pass(_) => Ok(happened(Kind::Pass)),
            Action::DeclareAttackers(a) => {
                let ids: Vec<Id> = a.attackers.iter().map(|x| x.id).collect();
                self.distinct(&ids)?;
                let before: Vec<Id> = self
                    .objects
                    .iter()
                    .filter(|(_, o)| o.controller == seat && o.attacking != 0)
                    .map(|(id, _)| *id)
                    .collect();
                for x in &a.attackers {
                    ensure(
                        self.seats().contains(&x.seat) && x.seat != seat,
                        "attack another player",
                    )?;
                    ensure(
                        self.on_battlefield(seat, x.id)?.controller == seat,
                        "you do not control it",
                    )?;
                }
                for id in before {
                    self.objects.get_mut(&id).expect("listed").attacking = 0;
                }
                for x in &a.attackers {
                    self.on_battlefield(seat, x.id)?.attacking = x.seat;
                }
                self.drop_stale_blocks();
                Ok(Happened {
                    ids,
                    ..happened(Kind::Attackers)
                })
            }
            Action::DeclareBlockers(a) => {
                let ids: Vec<Id> = a.blockers.iter().map(|x| x.id).collect();
                self.distinct(&ids)?;
                for x in &a.blockers {
                    ensure(
                        self.on_battlefield(seat, x.id)?.controller == seat,
                        "you do not control it",
                    )?;
                    ensure(
                        self.visible(seat, x.attacker)?.attacking == seat,
                        "it does not attack you",
                    )?;
                }
                for o in self.objects.values_mut().filter(|o| o.controller == seat) {
                    o.blocking = 0;
                }
                for x in &a.blockers {
                    self.on_battlefield(seat, x.id)?.blocking = x.attacker;
                }
                Ok(Happened {
                    ids,
                    ..happened(Kind::Blockers)
                })
            }
            Action::MarkDamage(a) => {
                let o = self.on_battlefield(seat, a.id)?;
                let n = add(o.damage as i32, a.delta)?;
                ensure(n >= 0, "not that much damage")?;
                o.damage = n as u32;
                Ok(Happened {
                    ids: vec![a.id],
                    amount: a.delta,
                    ..happened(Kind::Damage)
                })
            }
            Action::Concede(_) => {
                self.player_mut(seat).conceded = true;
                let left: Vec<Seat> = self.seats().filter(|s| !self.player(*s).conceded).collect();
                // Against a horde the players are one side: the first one left stands for all.
                let horde = self.players.iter().any(|p| p.automatic);
                let sides: BTreeSet<Seat> = left
                    .iter()
                    .map(|&s| {
                        if horde {
                            self.player(s).automatic.into()
                        } else {
                            s
                        }
                    })
                    .collect();
                if sides.len() == 1 {
                    (self.finished, self.winner) = (true, left[0]);
                } else if self.active == seat {
                    self.next_turn();
                }
                Ok(happened(Kind::Concede))
            }
            Action::Announce(a) => {
                ensure(self.player(seat).automatic, "for automatic players only")?;
                text(&a.text, 200)?;
                Ok(Happened {
                    text: a.text.clone(),
                    ..happened(Kind::Announce)
                })
            }
        }
    }

    // ---- who may touch what ----

    /// The object, if the player can see it. A hidden one is refused as if it did not exist.
    fn visible(&self, seat: Seat, id: Id) -> Result<&Object> {
        match self.objects.get(&id).filter(|o| o.present(seat)) {
            Some(o) => Ok(o),
            None => refuse(ErrorCode::UnknownObject, "no such object"),
        }
    }

    fn mine(&mut self, seat: Seat, id: Id) -> Result<&mut Object> {
        let o = self.visible(seat, id)?;
        let whose = [o.owner, o.controller];
        if !whose.contains(&seat) && !whose.iter().any(|&s| self.player(s).automatic) {
            return refuse(ErrorCode::NotYours, "it belongs to another player");
        }
        Ok(self.objects.get_mut(&id).expect("seen above"))
    }

    fn on_battlefield(&mut self, seat: Seat, id: Id) -> Result<&mut Object> {
        let o = self.mine(seat, id)?;
        ensure(
            o.zone() == Zone::Battlefield,
            "it is not on the battlefield",
        )?;
        Ok(o)
    }

    fn distinct(&self, ids: &[Id]) -> Result<()> {
        ensure(
            ids.iter().collect::<BTreeSet<_>>().len() == ids.len(),
            "the same object twice",
        )
    }

    fn each_once(&mut self, seat: Seat, ids: &[Id]) -> Result<()> {
        ensure(!ids.is_empty(), "no object given")?;
        ids.iter()
            .try_for_each(|&id| self.mine(seat, id).map(|_| ()))?;
        self.distinct(ids)
    }

    fn available(&self, seat: Seat, count: u32, zone: Zone) -> Result<usize> {
        let n = count as usize;
        ensure(
            n >= 1 && n <= self.list(seat, zone).len(),
            "not that many cards there",
        )?;
        Ok(n)
    }

    // ---- moves ----

    pub(crate) fn relocate(&mut self, seat: Seat, id: Id, to: Zone, how: Arrival) -> Motion {
        let old = self.remove(id);
        let mut motion = Motion {
            owner: old.owner,
            from: old.zone,
            to: to as i32,
            from_id: id,
            to_id: 0,
        };
        // A token that leaves the battlefield ceases to exist.
        if !old.token {
            // Who plays a card controls it; from the stack, its controller does not change.
            let controller = match (shared(to), shared(old.zone())) {
                (true, true) => old.controller,
                (true, false) => seat,
                (false, _) => old.owner,
            };
            let o = Object {
                owner: old.owner,
                controller,
                zone: to as i32,
                card: old.card,
                face_down: how.face_down,
                tapped: how.tapped && to == Zone::Battlefield,
                x: if to == Zone::Battlefield { how.x } else { 0 },
                y: if to == Zone::Battlefield { how.y } else { 0 },
                ..Default::default()
            };
            motion.to_id = self.insert(o, how.first);
        }
        motion
    }

    fn arrive(
        &mut self,
        seat: Seat,
        ids: &[Id],
        to: Zone,
        how: Arrival,
        kind: Kind,
    ) -> Result<Happened> {
        ensure(
            !how.face_down || matches!(to, Zone::Battlefield | Zone::Stack | Zone::Exile),
            "it cannot be face down there",
        )?;
        ensure(how.x <= 1000 && how.y <= 1000, "outside the battlefield")?;
        Ok(Happened {
            motions: ids
                .iter()
                .map(|&id| self.relocate(seat, id, to, how))
                .collect(),
            ..happened(kind)
        })
    }

    fn move_objects(&mut self, seat: Seat, a: &pb::Move) -> Result<Happened> {
        let to = zone_of(a.to)?;
        self.each_once(seat, &a.ids)?;
        ensure(
            to == Zone::Library || a.ids.iter().all(|id| self.objects[id].zone() != to),
            "it is already there",
        )?;
        let on_top = to == Zone::Library && !a.bottom;
        let how = Arrival {
            first: on_top,
            face_down: a.face_down,
            tapped: a.tapped,
            x: a.x,
            y: a.y,
        };
        let mut ids = a.ids.clone();
        // Put one by one on top, the last one put is the first one drawn.
        if on_top {
            ids.reverse();
        }
        let mut done = self.arrive(seat, &ids, to, how, Kind::Move)?;
        if on_top {
            done.motions.reverse();
        }
        Ok(done)
    }

    pub(crate) fn draw(&mut self, seat: Seat, n: usize) -> Vec<Motion> {
        let ids = self.player(seat).library[..n].to_vec();
        ids.into_iter()
            .map(|id| self.relocate(seat, id, Zone::Hand, Arrival::default()))
            .collect()
    }

    fn token(
        &mut self,
        seat: Seat,
        card: Card,
        turned: bool,
        count: u32,
        x: u32,
        y: u32,
    ) -> Result<Happened> {
        ensure(
            self.objects.len() + count as usize <= MAX_OBJECTS,
            "too many objects",
        )?;
        let card = self.card(card);
        let zone = Zone::Battlefield as i32;
        let o = Object {
            owner: seat,
            controller: seat,
            zone,
            card,
            token: true,
            turned,
            x,
            y,
            ..Default::default()
        };
        let motions = (0..count)
            .map(|_| Motion {
                owner: seat,
                from: 0,
                to: zone,
                from_id: 0,
                to_id: self.insert(o.clone(), false),
            })
            .collect();
        Ok(Happened {
            motions,
            ..happened(Kind::Token)
        })
    }

    // ---- start of the game ----

    pub(crate) fn take_mulligan(&mut self, seat: Seat, chance: &mut Chance) -> Result<Happened> {
        let taken = self.player(seat).mulligans as usize;
        let next = match Mulligan::try_from(self.mulligan).unwrap_or(Mulligan::Unspecified) {
            Mulligan::First if taken > 0 => return illegal("only one mulligan with these rules"),
            Mulligan::First | Mulligan::London => HAND_SIZE,
            _ => HAND_SIZE.saturating_sub(taken + 1),
        };
        ensure(!self.player(seat).kept, "you have kept your hand")?;
        ensure(taken < HAND_SIZE, "no card would be left")?;
        let hand = self.player(seat).hand.clone();
        let mut done = self.arrive(
            seat,
            &hand,
            Zone::Library,
            Arrival::default(),
            Kind::Mulligan,
        )?;
        self.shuffle(seat, chance);
        let n = next.min(self.player(seat).library.len());
        done.motions.extend(self.draw(seat, n));
        self.player_mut(seat).mulligans += 1;
        Ok(done)
    }

    pub(crate) fn keep(&mut self, seat: Seat, bottom: &[Id]) -> Result<Happened> {
        let p = self.player(seat);
        ensure(!p.kept, "you have kept your hand")?;
        let due = if self.mulligan == Mulligan::London as i32 {
            p.mulligans as usize
        } else {
            0
        };
        ensure(
            bottom.len() == due.min(p.hand.len()),
            "put one card under the library per mulligan",
        )?;
        ensure(
            bottom.iter().all(|id| p.hand.contains(id)),
            "choose them in your hand",
        )?;
        self.distinct(bottom)?;
        let done = self.arrive(seat, bottom, Zone::Library, Arrival::default(), Kind::Keep)?;
        self.player_mut(seat).kept = true;
        Ok(done)
    }

    // ---- turns ----

    fn next_turn(&mut self) {
        let n = self.players.len() as Seat;
        let after = (1..=n).map(|i| (self.active - 1 + i) % n + 1);
        self.active = after
            .into_iter()
            .find(|s| !self.player(*s).conceded)
            .unwrap_or(self.active);
        self.turn += 1;
        self.phase = Phase::Untap as i32;
        self.end_combat();
        self.objects.values_mut().for_each(|o| o.damage = 0);
    }

    fn end_combat(&mut self) {
        for o in self.objects.values_mut() {
            (o.attacking, o.blocking) = (0, 0);
        }
    }

    fn drop_stale_blocks(&mut self) {
        let attacking: BTreeSet<Id> = self
            .objects
            .iter()
            .filter(|(_, o)| o.attacking != 0)
            .map(|(id, _)| *id)
            .collect();
        for o in self
            .objects
            .values_mut()
            .filter(|o| !attacking.contains(&o.blocking))
        {
            o.blocking = 0;
        }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}
