//! The Horde: an opponent nobody plays. It is asked what to do after each event of the game, with what
//! its seat sees and what it remembered, and keeps nothing itself. The same questions always get the
//! same answers.
//!
//! Its turn: untap, say how hard it will press and why, play cards of its library, make a wave of
//! creatures, attack with everything. It never blocks. Damage takes cards from its library; without
//! library and creatures, it has lost. The players apply the text of the cards.

mod pressure;
mod wave;

use mtg_proto::Message;
use mtg_proto::engine::{Think, Thought};
use mtg_proto::game::{command::Action, happened::Kind, *};
use pressure::Pressure;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Turns of the horde without any wave, for the players to settle.
const GRACE: u32 = 2;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    /// Life of a player at the start.
    start: i32,
    /// Life of each player when the horde last played.
    life: BTreeMap<u32, i32>,
    /// Turns the horde has had, and what those with a wave were like.
    turns: u32,
    past: Vec<pressure::Turn>,

    // ---- this turn only ----
    turn: u32,
    announced: bool,
    revealed: u32,
    created: usize,
    attacked: bool,
    /// Has lost the cards the damage costs.
    hit: bool,
    /// Phase in which it said it does nothing.
    said_pass: i32,
    /// Players who have passed since it last did something.
    passed: BTreeSet<u32>,
}

/// Whether the content that comes with the program can be read.
pub fn check() -> Result<(), String> {
    pressure::pressure(&[pressure::Turn {
        danger: 0,
        loss: 0,
        overrun: 0,
    }])?;
    wave::wave(1, 0, 1).map(|_| ())
}

/// The answer to an encoded Think.
pub fn answer(request: &[u8]) -> Thought {
    let result = std::panic::catch_unwind(|| {
        let t = Think::decode(request).map_err(|e| e.to_string())?;
        think(
            t.seat,
            &t.view.unwrap_or_default(),
            t.event.as_ref(),
            &t.memory,
        )
    });
    match result.unwrap_or_else(|_| Err("the horde failed".into())) {
        Ok((memory, action)) => Thought {
            memory,
            command: action.map(|a| Command {
                action: Some(a),
                ..Default::default()
            }),
            ..Default::default()
        },
        Err(error) => Thought {
            error,
            ..Default::default()
        },
    }
}

/// The new memory, and what to do now, if anything. `event` is what just led to `view`.
pub fn think(
    seat: u32,
    view: &View,
    event: Option<&Event>,
    memory: &[u8],
) -> Result<(Vec<u8>, Option<Action>), String> {
    let mut m: Memory = if memory.is_empty() {
        Memory::default()
    } else {
        serde_json::from_slice(memory).map_err(|e| format!("unreadable memory: {e}"))?
    };
    let table = Seen::new(seat, view)?;
    if let Some(e) = event {
        m.observe(&table, e);
    }
    m.follow_turn(&table);
    let action = m.decide(&table)?;
    Ok((serde_json::to_vec(&m).map_err(|e| e.to_string())?, action))
}

/// The table, seen by the horde.
struct Seen<'a> {
    seat: u32,
    view: &'a View,
    turn: Turn,
    /// The players still in the game.
    players: Vec<&'a Player>,
}

fn power(o: &Object) -> u32 {
    let printed: i32 = o
        .card
        .as_ref()
        .and_then(|c| c.power.parse().ok())
        .unwrap_or(0);
    let more = |kind| o.counters.get(kind).copied().unwrap_or(0);
    (printed + more("+1/+1") - more("-1/-1")).max(0) as u32
}

fn is(o: &Object, kinds: &[&str]) -> bool {
    o.card
        .as_ref()
        .is_some_and(|c| kinds.iter().any(|k| c.type_line.contains(k)))
}

impl<'a> Seen<'a> {
    fn new(seat: u32, view: &'a View) -> Result<Self, String> {
        let me = view.players.iter().any(|p| p.seat == seat && p.automatic);
        let turn = view.turn.filter(|_| me).ok_or("not the seat of a horde")?;
        let players = view
            .players
            .iter()
            .filter(|p| !p.automatic && !p.conceded)
            .collect();
        Ok(Seen {
            seat,
            view,
            turn,
            players,
        })
    }
    fn in_zone(&self, zone: Zone) -> impl Iterator<Item = &'a Object> {
        self.view.objects.iter().filter(move |o| o.zone() == zone)
    }
    /// Creatures on the battlefield, of the horde or of the players.
    fn creatures(&self, mine: bool) -> impl Iterator<Item = &'a Object> {
        let seat = self.seat;
        self.in_zone(Zone::Battlefield)
            .filter(move |o| (o.controller == seat) == mine && is(o, &["Creature", "Créature"]))
    }
    fn library(&self) -> u32 {
        let mine = |z: &&ZoneView| z.seat == self.seat && z.zone() == Zone::Library;
        self.view.zones.iter().find(mine).map_or(0, |z| z.count)
    }
    /// The card of the horde that waits for an answer.
    fn on_stack(&self) -> Option<&'a Object> {
        self.in_zone(Zone::Stack)
            .find(|o| o.controller == self.seat)
    }
}

impl Memory {
    fn observe(&mut self, t: &Seen, e: &Event) {
        let Some(h) = &e.happened else { return };
        if e.actor != t.seat {
            if h.kind() == Kind::Pass {
                self.passed.insert(e.actor);
            }
            return;
        }
        self.passed.clear();
        let moved = |to: Zone| {
            h.motions
                .iter()
                .any(|m| m.from() == Zone::Library && m.to() == to)
        };
        match h.kind() {
            Kind::Announce => self.announced = true,
            Kind::Token => self.created += 1,
            Kind::Attackers => self.attacked = true,
            Kind::Pass => self.said_pass = t.turn.phase,
            Kind::Move if moved(Zone::Stack) => self.revealed += 1,
            Kind::Move if moved(Zone::Graveyard) => self.hit = true,
            _ => {}
        }
    }

    fn follow_turn(&mut self, t: &Seen) {
        if self.start == 0 {
            self.start = t.players.iter().map(|p| p.life).max().unwrap_or(0).max(1);
            self.life = t.players.iter().map(|p| (p.seat, p.life)).collect();
        }
        if self.turn == t.turn.number {
            return;
        }
        *self = Memory {
            start: self.start,
            life: std::mem::take(&mut self.life),
            turns: self.turns,
            past: std::mem::take(&mut self.past),
            turn: t.turn.number,
            ..Default::default()
        };
        if t.turn.active != t.seat {
            return;
        }
        self.turns += 1;
        if self.turns > GRACE {
            let turn = self.last_turn(t);
            self.past.push(turn);
        }
        self.life = t.players.iter().map(|p| (p.seat, p.life)).collect();
    }

    fn last_turn(&self, t: &Seen) -> pressure::Turn {
        // Against the life all the players had together at the start.
        let whole = self.start * t.players.len().max(1) as i32;
        let part = |n: i32| (n * 1000 / whole).clamp(0, 1000) as u32;
        let life: i32 = t.players.iter().map(|p| p.life).sum();
        let lost = t
            .players
            .iter()
            .map(|p| self.life.get(&p.seat).map_or(0, |before| before - p.life));
        let strength = |mine| t.creatures(mine).map(power).sum::<u32>() as i32;
        pressure::Turn {
            danger: part(whole - life),
            loss: part(lost.sum()),
            overrun: part(strength(true) - strength(false)),
        }
    }

    fn decide(&self, t: &Seen) -> Result<Option<Action>, String> {
        if t.view.outcome.is_some_and(|o| o.finished) {
            return Ok(None);
        }
        if t.library() == 0 && t.creatures(true).next().is_none() && t.on_stack().is_none() {
            return Ok(Some(Action::Concede(Concede {})));
        }
        if t.turn.active == t.seat {
            self.play(t)
        } else {
            Ok(self.defend(t))
        }
    }

    /// The players attack: it only counts.
    fn defend(&self, t: &Seen) -> Option<Action> {
        let phase = t.turn.phase();
        if !matches!(phase, Phase::Blockers | Phase::Damage) {
            return None;
        }
        if phase == Phase::Damage && !self.hit {
            let blocked: BTreeSet<u32> = t.view.objects.iter().map(|o| o.blocking).collect();
            let damage: u32 = t
                .in_zone(Zone::Battlefield)
                .filter(|o| o.attacking == t.seat && !blocked.contains(&o.id))
                .map(power)
                .sum();
            let count = damage.min(t.library());
            if count > 0 {
                return Some(Action::MoveTop(MoveTop {
                    count,
                    to: Zone::Graveyard as i32,
                    ..Default::default()
                }));
            }
        }
        (self.said_pass != t.turn.phase).then_some(Action::Pass(Pass {}))
    }

    fn play(&self, t: &Seen) -> Result<Option<Action>, String> {
        let go = |phase: Phase| {
            Ok(Some(Action::SetPhase(SetPhase {
                phase: phase as i32,
            })))
        };
        let all_passed = t.players.iter().all(|p| self.passed.contains(&p.seat));
        match t.turn.phase() {
            Phase::Untap | Phase::Upkeep | Phase::Draw => {
                if self.turns <= GRACE {
                    return Ok(Some(if self.announced {
                        Action::EndTurn(EndTurn {})
                    } else {
                        announce("wait")
                    }));
                }
                let tapped = t
                    .in_zone(Zone::Battlefield)
                    .any(|o| o.controller == t.seat && o.tapped);
                if tapped {
                    Ok(Some(Action::UntapAll(UntapAll {})))
                } else {
                    go(Phase::Main1)
                }
            }
            Phase::Main1 => match self.reinforce(t, all_passed)? {
                Step::Do(a) => Ok(Some(a)),
                Step::Wait => Ok(None),
                Step::Done => go(Phase::Attackers),
            },
            Phase::Attackers => {
                let attackers = self.attackers(t);
                if !self.attacked && !attackers.is_empty() {
                    return Ok(Some(Action::DeclareAttackers(DeclareAttackers {
                        attackers,
                    })));
                }
                let attacking = || t.creatures(true).filter(|o| o.attacking != 0);
                let ids: Vec<u32> = attacking().filter(|o| !o.tapped).map(|o| o.id).collect();
                if !ids.is_empty() {
                    return Ok(Some(Action::Tap(Tap { ids, tapped: true })));
                }
                go(if attacking().next().is_some() {
                    Phase::Blockers
                } else {
                    Phase::End
                })
            }
            Phase::Blockers if all_passed => go(Phase::Damage),
            Phase::Damage if all_passed => go(Phase::End),
            Phase::Blockers | Phase::Damage => Ok(None),
            _ => Ok(Some(Action::EndTurn(EndTurn {}))),
        }
    }

    /// The cards of the library, one at a time, then the creatures of the wave.
    fn reinforce(&self, t: &Seen, all_passed: bool) -> Result<Step, String> {
        if let Some(o) = t.on_stack() {
            if !all_passed {
                return Ok(Step::Wait);
            }
            let spell = is(o, &["Instant", "Sorcery", "Éphémère", "Rituel"]);
            let (x, y) = spot(t);
            let to = if spell {
                Zone::Graveyard
            } else {
                Zone::Battlefield
            };
            let (x, y) = if spell { (0, 0) } else { (x, y) };
            return Ok(Step::Do(Action::Move(Move {
                ids: vec![o.id],
                to: to as i32,
                x,
                y,
                ..Default::default()
            })));
        }
        // Without a library, no reinforcements: the end is near.
        if t.library() + self.revealed == 0 {
            return Ok(Step::Done);
        }
        let Pressure {
            creatures,
            cards,
            words,
        } = pressure::pressure(&self.past)?;
        if !self.announced {
            return Ok(Step::Do(announce(&words)));
        }
        if self.revealed < cards && t.library() > 0 {
            return Ok(Step::Do(Action::MoveTop(MoveTop {
                count: 1,
                to: Zone::Stack as i32,
                ..Default::default()
            })));
        }
        let wave = wave::wave(self.past.len() as u32, creatures, t.players.len() as u32)?;
        Ok(match wave.into_iter().nth(self.created) {
            Some(token) => {
                let (x, y) = spot(t);
                Step::Do(Action::CreateToken(CreateToken { x, y, ..token }))
            }
            None => Step::Done,
        })
    }

    /// Everything attacks, the strongest first, each one the player with the least to face.
    fn attackers(&self, t: &Seen) -> Vec<Attacker> {
        let mut faced: Vec<(u32, u32)> = t.players.iter().map(|p| (0, p.seat)).collect();
        let mut ready: Vec<&Object> = t
            .creatures(true)
            .filter(|o| !o.tapped && power(o) > 0)
            .collect();
        ready.sort_by_key(|o| (std::cmp::Reverse(power(o)), o.id));
        ready
            .iter()
            .filter_map(|o| {
                let target = faced.iter_mut().min()?;
                target.0 += power(o);
                Some(Attacker {
                    id: o.id,
                    seat: target.1,
                })
            })
            .collect()
    }
}

enum Step {
    Do(Action),
    Wait,
    Done,
}

fn announce(words: &str) -> Action {
    Action::Announce(Announce { text: words.into() })
}

/// A free place, more or less, on the side of the horde: two rows, filled from the left.
fn spot(t: &Seen) -> (u32, u32) {
    let n = t
        .in_zone(Zone::Battlefield)
        .filter(|o| o.controller == t.seat)
        .count() as u32;
    (
        40 + n % 12 * 80,
        if (n / 12).is_multiple_of(2) { 250 } else { 750 },
    )
}
