//! The rules of the game, for two players.
//!
//! The engine asks one question at a time, with the legal answers; `answer` is the only way in. Pure: a
//! game, an answer and a seed give a new game and what happened. The state can be saved between any two
//! answers. Numbers such as "CR 704.5a" are the ones of the Comprehensive Rules of 2026-11-06.
//!
//! Every change goes through `happen`, as a proposed event: this is where replacement effects will act.

mod answers;
mod cards;
mod combat;
mod mana;
mod scenario;
mod turn;

pub use cards::{Colour, Printed, Unsupported};
pub use mtg_table::{Id, Refused, Seat};

use cards::CardDef;
use mana::Pool;
use mtg_proto::engine::Setup;
use mtg_proto::game::{ErrorCode, Mulligan, Zone};
use mtg_table::{Table, rules::Facts};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, Refused>;

fn illegal<T>(message: &str) -> Result<T> {
    Err(Refused {
        code: ErrorCode::Illegal,
        message: message.into(),
    })
}
fn ensure(ok: bool, message: &str) -> Result<()> {
    if ok { Ok(()) } else { illegal(message) }
}

/// Rules versions that this engine applies. They only differ by the cards allowed.
const PROFILES: [&str; 2] = ["current", "fdn"];
const MAX_HAND: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    Main1,
    BeginCombat,
    Attackers,
    Blockers,
    Damage,
    EndCombat,
    Main2,
    End,
    Cleanup,
}

/// Something a player may do when they have priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Play {
    Pass,
    Land(Id),
    /// Paid with the mana of the pool, then by tapping what is the least useful.
    Cast(Id),
    /// Taps the permanent for one mana of this colour.
    Mana(Id, Colour),
}

/// A question to one player. Only they may see it: it names cards of their hand.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub seat: Seat,
    pub ask: Ask,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// `Keep` with `bottom` cards of the hand, or `Mulligan` if `again`.
    Mulligan {
        hand: Vec<Id>,
        bottom: usize,
        again: bool,
    },
    /// `Play` one of these.
    Priority(Vec<Play>),
    /// `Attack` with some of these, or none.
    Attackers(Vec<Id>),
    /// `Block` with some of `blockers`, each one of `attackers`.
    Blockers {
        blockers: Vec<Id>,
        attackers: Vec<Id>,
    },
    /// `Divide` the damage of a creature among those that block it.
    Divide {
        attacker: Id,
        damage: u32,
        among: Vec<Id>,
    },
    /// `Choose` the one that stays (CR 704.5j).
    Legend(Vec<Id>),
    /// `Choose` this many cards of the hand.
    Discard { hand: Vec<Id>, count: usize },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Answer {
    /// The cards to put under the library, the last one at the very bottom.
    Keep(Vec<Id>),
    Mulligan,
    Play(Play),
    Attack(Vec<Id>),
    /// Blocker, then what it blocks.
    Block(Vec<(Id, Id)>),
    Divide(Vec<(Id, u32)>),
    Choose(Vec<Id>),
    /// At any time, even without being asked.
    Concede,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Player(Seat),
    Object(Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loss {
    Life,
    EmptyLibrary,
    Conceded,
}

/// What happened, in order and in full: it names hidden cards, and is never sent as is to a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Mulligan(Seat),
    Kept(Seat),
    Turn {
        number: u32,
        active: Seat,
    },
    Step(Step),
    /// `to_id` is the number of the object in its new zone.
    Moved {
        seat: Seat,
        from: Zone,
        to: Zone,
        from_id: Id,
        to_id: Id,
    },
    /// A draw from an empty library.
    DrewNothing(Seat),
    Tapped(Id),
    Untapped(Id),
    ManaAdded(Seat, Colour),
    ManaSpent(Seat, Colour),
    /// Unspent mana lost at the end of a step.
    ManaLost(Seat),
    Attacks {
        id: Id,
        seat: Seat,
    },
    Blocks {
        id: Id,
        attacker: Id,
    },
    LeftCombat(Id),
    Damage {
        source: Id,
        target: Target,
        amount: u32,
    },
    LifeLost {
        seat: Seat,
        amount: u32,
    },
    DamageRemoved(Id),
    Lost(Seat, Loss),
    /// 0: a draw.
    Over {
        winner: Seat,
    },
}

/// Why a game cannot start.
#[derive(Debug, Clone, PartialEq)]
pub enum CannotStart {
    Setup(Refused),
    /// Each card that the engine does not play in full.
    Cards(Vec<Unsupported>),
}

/// The question waiting for an answer. What is legal is worked out from the state, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Pending {
    Mulligan(Seat),
    Priority,
    Attackers,
    Blockers,
    Divide(Id),
    Legend(Id),
    Discard,
    Nothing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Hit {
    source: Id,
    target: Target,
    amount: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    table: Table,
    /// In the order of `Table::cards`. None: a card of a sideboard that the engine does not play.
    defs: Vec<Option<CardDef>>,
    pools: Vec<Pool>,
    step: Step,
    pending: Pending,
    /// Who has priority, or will have it after the state-based actions.
    holder: Seat,
    /// Passes in a row.
    passes: u32,
    land_played: bool,
    /// Permanents controlled continuously since the last turn of their controller began (CR 302.6).
    settled: BTreeSet<Id>,
    /// Attackers that were blocked, even if nothing blocks them any more (CR 509.1h).
    blocked: BTreeSet<Id>,
    /// Combat damage announced and not dealt yet.
    hits: Vec<Hit>,
    /// Legends chosen to stay by the state-based actions being performed.
    legends: Vec<Id>,
    /// Players who drew from an empty library since the last state-based actions.
    dry: BTreeSet<Seat>,
    /// Players who declared a mulligan in this round.
    again: Vec<Seat>,
    #[serde(skip)]
    log: Vec<Event>,
}

impl Game {
    /// `printed` is what the cards say, by `scryfall_id`. Shuffles, draws the hands and picks who starts.
    pub fn new(
        setup: &Setup,
        printed: &BTreeMap<String, Printed>,
    ) -> std::result::Result<Game, CannotStart> {
        follows(setup).map_err(CannotStart::Setup)?;
        let table = Table::new(setup).map_err(CannotStart::Setup)?;
        let (mut defs, mut refused) = (vec![], vec![]);
        for card in table.cards() {
            let def = match printed.get(&card.scryfall_id) {
                Some(p) => CardDef::new(p),
                None => Err(Unsupported {
                    name: card.name.clone(),
                    why: "its text is not known".into(),
                }),
            };
            let in_deck = setup
                .seats
                .iter()
                .flat_map(|s| &s.piles)
                .any(|p| p.zone == Zone::Library as i32 && p.card.as_ref() == Some(card));
            match def {
                Err(u) if in_deck => refused.push(u),
                def => defs.push(def.ok()),
            }
        }
        if !refused.is_empty() {
            return Err(CannotStart::Cards(refused));
        }
        let first = table.active();
        Ok(Game {
            pools: vec![Pool::default(); 2],
            table,
            defs,
            step: Step::Untap,
            pending: Pending::Mulligan(first),
            holder: first,
            passes: 0,
            land_played: false,
            settled: BTreeSet::new(),
            blocked: BTreeSet::new(),
            hits: vec![],
            legends: vec![],
            dry: BTreeSet::new(),
            again: vec![],
            log: vec![],
        })
    }

    pub fn write(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a game can always be written")
    }
    pub fn read(bytes: &[u8]) -> std::result::Result<Game, String> {
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }

    // ---- reading ----

    /// What this player may see of the table.
    pub fn view(&self, seat: Seat) -> mtg_proto::game::View {
        self.table.view(seat)
    }
    pub fn seq(&self) -> u64 {
        self.table.seq()
    }
    pub fn finished(&self) -> bool {
        self.table.finished()
    }
    /// 0 when nobody won.
    pub fn winner(&self) -> Seat {
        self.table.winner()
    }
    pub fn turn(&self) -> u32 {
        self.table.turn()
    }
    pub fn active(&self) -> Seat {
        self.table.active()
    }
    pub fn step(&self) -> Step {
        self.step
    }
    pub fn life(&self, seat: Seat) -> i32 {
        self.table.life(seat)
    }
    /// The mana that the player has and has not spent.
    pub fn pool(&self, seat: Seat) -> Vec<Colour> {
        self.pools[seat as usize - 1].clone()
    }
    /// The seat does not matter for the battlefield and the stack.
    pub fn ids(&self, seat: Seat, zone: Zone) -> &[Id] {
        self.table.ids(seat.max(1), zone)
    }
    pub fn facts(&self, id: Id) -> Option<Facts> {
        self.table.facts(id)
    }
    /// In English, whatever the language of the copy.
    pub fn name(&self, id: Id) -> &str {
        &self.def(id).name
    }

    fn of(&self, id: Id) -> Facts {
        self.table.facts(id).expect("the object exists")
    }
    fn def(&self, id: Id) -> &CardDef {
        self.defs[self.of(id).card]
            .as_ref()
            .expect("only cards of a sideboard are not played")
    }
    fn defender(&self) -> Seat {
        3 - self.active()
    }
    /// What the player controls on the battlefield, the oldest first.
    fn permanents(&self, seat: Seat) -> impl Iterator<Item = Id> + '_ {
        self.ids(0, Zone::Battlefield)
            .iter()
            .copied()
            .filter(move |&id| self.of(id).controller == seat)
    }
    fn creatures(&self, seat: Seat) -> impl Iterator<Item = Id> + '_ {
        self.permanents(seat).filter(|&id| self.def(id).creature)
    }

    // ---- changing ----

    /// The only way to change the game: an event is proposed, maybe replaced, applied, then told.
    fn happen(&mut self, proposed: Event) {
        for mut event in self.replaced(proposed) {
            let then = self.apply(&mut event);
            self.log.push(event);
            if let Some(next) = then {
                self.happen(next);
            }
        }
    }

    /// Replacement and prevention effects (CR 614 to 616). No card supported so far has any.
    fn replaced(&self, event: Event) -> Vec<Event> {
        vec![event]
    }

    /// Returns what this event causes in turn.
    fn apply(&mut self, event: &mut Event) -> Option<Event> {
        match event {
            // Done by the table, which draws the chance.
            Event::Mulligan(_) | Event::Kept(_) => {}
            Event::Turn { number, active } => {
                self.table.set_turn(*number, *active);
                self.land_played = false;
                let all: Vec<Id> = self.permanents(*active).collect();
                self.settled.extend(all);
            }
            Event::Step(step) => {
                self.step = *step;
                self.passes = 0;
                self.table.set_phase(step.phase());
            }
            Event::Moved {
                seat,
                from,
                to,
                from_id,
                to_id,
            } => {
                debug_assert_eq!(self.of(*from_id).zone, *from);
                *to_id = self.table.put(*seat, *from_id, *to);
                self.settled.remove(from_id);
                self.blocked.remove(from_id);
            }
            Event::DrewNothing(seat) => {
                self.dry.insert(*seat);
            }
            Event::Tapped(id) => self.table.set_tapped(*id, true),
            Event::Untapped(id) => self.table.set_tapped(*id, false),
            Event::ManaAdded(seat, colour) => {
                let pool = &mut self.pools[*seat as usize - 1];
                pool.push(*colour);
                pool.sort();
            }
            Event::ManaSpent(seat, colour) => {
                let pool = &mut self.pools[*seat as usize - 1];
                let i = pool.iter().position(|c| c == colour);
                pool.remove(i.expect("it is in the pool"));
            }
            Event::ManaLost(seat) => self.pools[*seat as usize - 1].clear(),
            Event::Attacks { id, seat } => self.table.set_attacking(*id, *seat),
            Event::Blocks { id, attacker } => {
                self.table.set_blocking(*id, *attacker);
                self.blocked.insert(*attacker);
            }
            Event::LeftCombat(id) => {
                self.table.set_attacking(*id, 0);
                self.table.set_blocking(*id, 0);
                self.blocked.remove(id);
            }
            Event::Damage { target, amount, .. } => match *target {
                // CR 120.3a: the loss of life is an event of its own.
                Target::Player(seat) => {
                    return Some(Event::LifeLost {
                        seat,
                        amount: *amount,
                    });
                }
                Target::Object(id) => {
                    let damage = self.of(id).damage.saturating_add(*amount);
                    self.table.set_damage(id, damage);
                }
            },
            Event::LifeLost { seat, amount } => {
                let life = self.life(*seat).saturating_sub_unsigned(*amount);
                self.table.set_life(*seat, life);
            }
            Event::DamageRemoved(id) => self.table.set_damage(*id, 0),
            Event::Lost(seat, loss) => {
                if *loss == Loss::Conceded {
                    self.table.set_conceded(*seat);
                }
            }
            Event::Over { winner } => {
                self.table.finish(*winner);
                self.pending = Pending::Nothing;
            }
        }
        None
    }

    fn move_to(&mut self, seat: Seat, id: Id, to: Zone) {
        self.happen(Event::Moved {
            seat,
            from: self.of(id).zone,
            to,
            from_id: id,
            to_id: 0,
        });
    }
}

/// Whether the engine applies the rules asked for.
fn follows(setup: &Setup) -> Result<()> {
    ensure(
        setup.seats.len() == 2 && setup.seats.iter().all(|s| !s.automatic),
        "the rules are applied for two players",
    )?;
    ensure(
        PROFILES.contains(&setup.rules_profile.as_str())
            && setup.mulligan == Mulligan::London as i32,
        "these rules are not applied by the engine yet",
    )?;
    let command = Zone::Command as i32;
    ensure(
        setup
            .seats
            .iter()
            .flat_map(|s| &s.piles)
            .all(|p| p.zone != command),
        "a commander is not supported yet",
    )
}
