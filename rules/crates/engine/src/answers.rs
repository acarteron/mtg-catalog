//! Questions and answers.
use crate::stack::aims_well;
use crate::{
    Answer, Ask, Event, Game, Hit, Id, Loss, MAX_HAND, Pending, Play, Refused, Request, Result,
    Seat, Target, Trait, ensure, illegal,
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
                    blocks: self.may_block(),
                    crowds: self
                        .attackers()
                        .filter(|&id| self.has(id, &Trait::Menace))
                        .collect(),
                };
                (self.defender(), ask)
            }
            Pending::Divide(attacker) => (active, self.division(attacker)),
            Pending::Legend(id) => (self.of(id).controller, Ask::Legend(self.namesakes(id))),
            Pending::Discard => {
                let hand = self.ids(active, Zone::Hand).to_vec();
                let count = hand.len() - MAX_HAND;
                (active, Ask::Discard { hand, count })
            }
            Pending::Announce => {
                let ask = self.choice(self.holder).expect("something to choose");
                (self.holder, ask)
            }
            Pending::Choice => self.instruction_choice(),
        };
        Some(Request {
            seat,
            ask,
            cancel: self.pending == Pending::Announce,
        })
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
                    play @ (Play::Cast(_) | Play::Activate(..)) => self.announce(seat, play),
                    Play::Land(id) => {
                        self.passes = 0;
                        self.land_played = true;
                        self.move_to(seat, id, Zone::Battlefield);
                        self.open(seat);
                    }
                    Play::Mana(id, colour) => {
                        self.passes = 0;
                        self.tap_for_mana(seat, id, colour);
                        self.open(seat);
                    }
                }
            }
            (Ask::Attackers(may), Answer::Attack(ids)) => {
                some_of(ids.iter(), &may)?;
                for &id in ids {
                    if !self.has(id, &Trait::Vigilance) {
                        self.happen(Event::Tapped(id));
                    }
                }
                for &id in ids {
                    let seat = self.defender();
                    self.happen(Event::Attacks { id, seat });
                }
                self.open(self.active());
            }
            (
                Ask::Blockers {
                    blocks: may,
                    crowds,
                },
                Answer::Block(blocks),
            ) => {
                let blockers: Vec<Id> = may.iter().map(|(b, _)| *b).collect();
                some_of(blocks.iter().map(|(b, _)| b), &blockers)?;
                for (b, a) in blocks {
                    let can = may.iter().any(|(id, some)| id == b && some.contains(a));
                    ensure(can, "it cannot block that")?;
                    let alone = blocks.iter().filter(|(_, other)| other == a).count() == 1;
                    ensure(!alone || !crowds.contains(a), "one blocker is not enough")?;
                }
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
                    player,
                },
                Answer::Divide(parts),
            ) => {
                let blockers = among.iter().map(|(id, _)| Target::Object(*id));
                let may: Vec<Target> = blockers.chain(player.map(Target::Player)).collect();
                some_of(parts.iter().map(|(t, _)| t), &may)?;
                let total: u64 = parts.iter().map(|(_, n)| u64::from(*n)).sum();
                ensure(total == u64::from(damage), "divide all the damage, no more")?;
                let given = |t| parts.iter().find(|(to, _)| *to == t).map_or(0, |(_, n)| *n);
                let lethal = among
                    .iter()
                    .all(|&(id, enough)| given(Target::Object(id)) >= enough);
                // CR 702.19b
                ensure(
                    lethal || player.is_none_or(|p| given(Target::Player(p)) == 0),
                    "the blockers must have lethal damage first",
                )?;
                let parts = parts.iter().filter(|(_, n)| *n > 0);
                self.hits.extend(parts.map(|&(target, amount)| Hit {
                    source: attacker,
                    target,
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
                match self.pending {
                    Pending::Announce => {
                        self.set_discarded(ids);
                        self.go_on(seat);
                    }
                    Pending::Choice => self.chosen(ids),
                    _ => {
                        for &id in ids {
                            self.bury(id);
                        }
                        self.end_turn();
                    }
                }
            }
            (Ask::Sacrifice { among, count }, Answer::Choose(ids)) => {
                ensure(ids.len() == count, "not that many permanents")?;
                some_of(ids.iter(), &among)?;
                if self.pending == Pending::Choice {
                    self.chosen(ids);
                } else {
                    self.set_sacrificed(ids);
                    self.go_on(seat);
                }
            }
            (Ask::Mode(modes), Answer::Mode(mode)) => {
                ensure(modes.contains(mode), "this mode cannot be chosen")?;
                self.set_mode(*mode);
                self.go_on(seat);
            }
            (
                Ask::Targets {
                    among, min, max, ..
                },
                Answer::Target(aims),
            ) => {
                aims_well(aims, &among, min, max)?;
                self.aim(aims.clone());
                self.go_on(seat);
            }
            (Ask::Scry(cards), Answer::Scry { top, bottom }) => {
                let all = top.len() + bottom.len();
                ensure(all == cards.len(), "put them all back")?;
                some_of(top.iter().chain(bottom), &cards)?;
                self.scried(seat, top, bottom);
            }
            (_, Answer::Cancel) => {
                ensure(self.pending == Pending::Announce, "nothing to take back")?;
                self.announced = None;
                self.pending = Pending::Priority;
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
}

/// Only what is offered, and nothing twice.
fn some_of<'a, T: Ord + 'a>(ids: impl Iterator<Item = &'a T>, may: &[T]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for id in ids {
        ensure(may.contains(id), "it cannot be chosen")?;
        ensure(seen.insert(id), "the same object twice")?;
    }
    Ok(())
}
