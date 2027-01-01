//! Questions and answers.
use crate::{
    Answer, Ask, Event, Game, Hit, Id, Loss, MAX_HAND, Pending, Play, Refused, Request, Result,
    Seat, Step, Target, ensure, illegal,
};
use mtg_proto::game::{ErrorCode, Zone};
use std::collections::BTreeSet;

impl Game {
    /// What the game waits for. None when it is over.
    pub fn request(&self) -> Option<Request> {
        let active = self.active();
        let (seat, ask) = match self.pending {
            Pending::Nothing => return None,
            Pending::Mulligan(seat) => {
                let hand = self.ids(seat, Zone::Hand).to_vec();
                let taken = self.table.mulligans(seat) as usize;
                let ask = Ask::Mulligan {
                    bottom: taken.min(hand.len()),
                    hand,
                    again: taken < MAX_HAND,
                };
                (seat, ask)
            }
            Pending::Priority => (self.holder, Ask::Priority(self.plays(self.holder))),
            Pending::Attackers => (active, Ask::Attackers(self.may_attack().collect())),
            Pending::Blockers => {
                let ask = Ask::Blockers {
                    blockers: self.may_block().collect(),
                    attackers: self.attackers().collect(),
                };
                (self.defender(), ask)
            }
            Pending::Divide(attacker) => {
                let ask = Ask::Divide {
                    attacker,
                    damage: self.power(attacker),
                    among: self.blockers(attacker),
                };
                (active, ask)
            }
            Pending::Legend(id) => (self.of(id).controller, Ask::Legend(self.namesakes(id))),
            Pending::Discard => {
                let hand = self.ids(active, Zone::Hand).to_vec();
                let count = hand.len() - MAX_HAND;
                (active, Ask::Discard { hand, count })
            }
        };
        Some(Request { seat, ask })
    }

    fn plays(&self, seat: Seat) -> Vec<Play> {
        let mut plays = vec![Play::Pass];
        // CR 305.1 and 307.1: lands and creatures wait for a main phase and an empty stack.
        if seat == self.active()
            && matches!(self.step, Step::Main1 | Step::Main2)
            && self.ids(0, Zone::Stack).is_empty()
        {
            let funds = self.funds(seat);
            for &id in self.ids(seat, Zone::Hand) {
                let def = self.def(id);
                if def.land {
                    if !self.land_played {
                        plays.push(Play::Land(id));
                    }
                } else if def.cost.as_ref().is_some_and(|c| funds.pay(c)) {
                    plays.push(Play::Cast(id));
                }
            }
        }
        for id in self.sources(seat) {
            plays.extend(self.def(id).mana.iter().map(|&c| Play::Mana(id, c)));
        }
        plays
    }

    /// The game after the answer, and all that happened up to the next question. `seed` is 32 bytes that
    /// nobody could guess.
    pub fn answer(&self, seat: Seat, answer: &Answer, seed: &[u8]) -> Result<(Game, Vec<Event>)> {
        let Some(request) = self.request() else {
            return Err(Refused {
                code: ErrorCode::GameOver,
                message: "the game is over".into(),
            });
        };
        ensure(seed.len() == 32, "the seed must have 32 bytes")?;
        let mut next = self.clone();
        if *answer == Answer::Concede {
            ensure(self.table.seats().contains(&seat), "no such seat")?;
            next.lose(&[(seat, Loss::Conceded)]);
        } else {
            ensure(request.seat == seat, "it is for the other player to answer")?;
            next.follow(seat, request.ask, answer, seed)?;
        }
        next.table.count();
        let log = std::mem::take(&mut next.log);
        Ok((next, log))
    }

    fn follow(&mut self, seat: Seat, ask: Ask, answer: &Answer, seed: &[u8]) -> Result<()> {
        match (ask, answer) {
            (Ask::Mulligan { again, .. }, Answer::Mulligan) => {
                ensure(again, "no card would be left")?;
                self.again.push(seat);
                self.next_declaration(seat, seed)?;
            }
            (Ask::Mulligan { .. }, Answer::Keep(bottom)) => {
                self.table.keep_hand(seat, bottom)?;
                self.happen(Event::Kept(seat));
                self.next_declaration(seat, seed)?;
            }
            (Ask::Priority(plays), Answer::Play(play)) => {
                ensure(plays.contains(play), "it cannot be done now")?;
                match *play {
                    Play::Pass => self.pass(),
                    play => {
                        self.passes = 0;
                        self.act(seat, play);
                        self.open(seat); // CR 117.3c
                    }
                }
            }
            (Ask::Attackers(may), Answer::Attack(ids)) => {
                some_of(ids.iter(), &may)?;
                for &id in ids {
                    self.happen(Event::Tapped(id));
                }
                for &id in ids {
                    let seat = self.defender();
                    self.happen(Event::Attacks { id, seat });
                }
                self.open(self.active());
            }
            (
                Ask::Blockers {
                    blockers,
                    attackers,
                },
                Answer::Block(blocks),
            ) => {
                some_of(blocks.iter().map(|(b, _)| b), &blockers)?;
                ensure(
                    blocks.iter().all(|(_, a)| attackers.contains(a)),
                    "it does not attack",
                )?;
                for &(id, attacker) in blocks {
                    self.happen(Event::Blocks { id, attacker });
                }
                self.open(self.active());
            }
            (
                Ask::Divide {
                    attacker,
                    damage,
                    among,
                },
                Answer::Divide(parts),
            ) => {
                some_of(parts.iter().map(|(id, _)| id), &among)?;
                let total: u64 = parts.iter().map(|(_, n)| u64::from(*n)).sum();
                ensure(total == u64::from(damage), "divide all the damage, no more")?;
                let parts = parts.iter().filter(|(_, n)| *n > 0);
                self.hits.extend(parts.map(|&(id, amount)| Hit {
                    source: attacker,
                    target: Target::Object(id),
                    amount,
                }));
                self.combat_damage();
            }
            (Ask::Legend(among), Answer::Choose(ids)) => {
                ensure(ids.len() == 1, "choose one")?;
                some_of(ids.iter(), &among)?;
                self.legends.push(ids[0]);
                self.open(self.holder);
            }
            (Ask::Discard { hand, count }, Answer::Choose(ids)) => {
                ensure(ids.len() == count, "not that many cards")?;
                some_of(ids.iter(), &hand)?;
                for &id in ids {
                    self.move_to(seat, id, Zone::Graveyard);
                }
                self.end_turn();
            }
            _ => return illegal("it does not answer the question"),
        }
        Ok(())
    }

    /// CR 103.5: each player in turn order, then all the mulligans at once, then again.
    fn next_declaration(&mut self, seat: Seat, seed: &[u8]) -> Result<()> {
        let first = self.active();
        let other = 3 - first;
        if seat == first && !self.table.kept(other) {
            self.pending = Pending::Mulligan(other);
            return Ok(());
        }
        let mut again = std::mem::take(&mut self.again);
        self.table.mulligan(&again, seed)?;
        for &seat in &again {
            self.happen(Event::Mulligan(seat));
        }
        if again.is_empty() {
            self.begin_turn(1, first);
        } else {
            self.pending = Pending::Mulligan(again.remove(0));
        }
        Ok(())
    }

    fn act(&mut self, seat: Seat, play: Play) {
        match play {
            Play::Pass => unreachable!("handled by the caller"),
            Play::Land(id) => {
                self.land_played = true;
                self.move_to(seat, id, Zone::Battlefield);
            }
            Play::Cast(id) => {
                // CR 601.2: on the stack first, then paid.
                let cost = self.def(id).cost.clone().expect("it can be cast");
                self.move_to(seat, id, Zone::Stack);
                self.pay(seat, &cost);
            }
            Play::Mana(id, colour) => self.tap_for_mana(seat, id, colour),
        }
    }
}

/// Only what is offered, and nothing twice.
fn some_of<'a>(ids: impl Iterator<Item = &'a Id>, may: &[Id]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for id in ids {
        ensure(may.contains(id), "it cannot be chosen")?;
        ensure(seen.insert(id), "the same object twice")?;
    }
    Ok(())
}
