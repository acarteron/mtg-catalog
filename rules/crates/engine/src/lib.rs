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
mod objects;
mod program;
mod scenario;
mod stack;
mod turn;

pub use cards::{Colour, Printed, Unsupported};
pub use mtg_table::{Id, Refused, Seat};

use cards::CardDef;
use mana::Pool;
use mtg_proto::engine::Setup;
use mtg_proto::game::{ErrorCode, Mulligan, Zone};
use mtg_table::{Table, rules::Facts};
use objects::Known;
use serde::{Deserialize, Serialize};
use stack::{Announced, Resolving, Waiting};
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
    /// Only if a creature that fights has first strike or double strike (CR 510.4).
    FirstDamage,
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
    /// The ability with this number among the ones of the card.
    Activate(Id, usize),
    /// Taps the permanent for one mana of this colour.
    Mana(Id, Colour),
}

/// A question to one player. Only they may see it: it names cards of their hand.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub seat: Seat,
    pub ask: Ask,
    /// Whether `Cancel` takes back the play being announced.
    pub cancel: bool,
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
    /// `Block` with some of these, each one of the attackers it can block. The attackers of `crowds`
    /// cannot be blocked by a single creature.
    Blockers {
        blocks: Vec<(Id, Vec<Id>)>,
        crowds: Vec<Id>,
    },
    /// `Divide` the damage of a creature among those that block it, and the player if it tramples. What
    /// comes with each blocker is lethal to it: the player gets nothing before they all have that much.
    Divide {
        attacker: Id,
        damage: u32,
        among: Vec<(Id, u32)>,
        player: Option<Seat>,
    },
    /// `Mode` of the spell being cast.
    Mode(Vec<usize>),
    /// `Target` from `min` to `max` of these, for the slot of this spell or of an ability of this source.
    Targets {
        source: Id,
        slot: usize,
        among: Vec<Target>,
        min: usize,
        max: usize,
    },
    /// `Choose` this many permanents.
    Sacrifice { among: Vec<Id>, count: usize },
    /// `Scry` all of these, from the top of the library.
    Scry(Vec<Id>),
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
    Divide(Vec<(Target, u32)>),
    Choose(Vec<Id>),
    Mode(usize),
    Target(Vec<Target>),
    /// Both from the top: the last one of `bottom` is at the very bottom.
    Scry {
        top: Vec<Id>,
        bottom: Vec<Id>,
    },
    /// Nothing was announced.
    Cancel,
    /// At any time, even without being asked.
    Concede,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Target {
    Player(Seat),
    Object(Id),
}

/// What a source is, for a protection or a hexproof "from" something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum From {
    Everything,
    Colour(Colour),
    Monocoloured,
    Multicoloured,
    Artifacts,
    Creatures,
    Enchantments,
    Instants,
}

/// A static ability with a name, or nearly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trait {
    Flying,
    Reach,
    FirstStrike,
    DoubleStrike,
    Trample,
    Deathtouch,
    Lifelink,
    Vigilance,
    Haste,
    Menace,
    Defender,
    Flash,
    Indestructible,
    /// Plain hexproof: from everything.
    HexproofFrom(From),
    Shroud,
    Protection(From),
    Fear,
    Intimidate,
    Shadow,
    Horsemanship,
    Skulk,
    Changeling,
    /// The land type, in lower case.
    Landwalk(String),
    CantAttack,
    CantBlock,
    CantBeBlocked,
}

/// What an effect does to an object until end of turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    Pump(i32, i32),
    Gain(Trait),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loss {
    Life,
    EmptyLibrary,
    Conceded,
}

/// What happened, in order and in full: it names hidden cards, and is never sent as is to a player.
#[derive(Debug, Clone, PartialEq, Eq)]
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
        tapped: bool,
    },
    /// An ability of `source` is on the stack.
    Activated {
        id: Id,
        source: Id,
    },
    Targets {
        id: Id,
        target: Target,
    },
    Resolves(Id),
    /// Every target has become illegal.
    Fizzled(Id),
    Countered(Id),
    AbilityLeft(Id),
    /// The player looks at a card of their library, then puts it back.
    Looked {
        seat: Seat,
        id: Id,
    },
    Placed {
        seat: Seat,
        from_id: Id,
        to_id: Id,
        top: bool,
    },
    Changed {
        id: Id,
        change: Change,
    },
    /// It will not untap during the next untap step of its controller.
    Frozen(Id),
    /// Combat damage is prevented this turn.
    Fog,
    /// The effects "until end of turn" and "this turn" are over.
    EffectsEnd,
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
        combat: bool,
    },
    LifeGained {
        seat: Seat,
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
    /// For `Game::announced`.
    Announce,
    /// For `Game::resolving`.
    Choice,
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
    /// Creatures that block, even if what they blocked is gone (CR 509.1g).
    blocking: BTreeSet<Id>,
    /// The ones that fought in the first of two combat damage steps.
    struck: BTreeSet<Id>,
    /// Combat damage announced and not dealt yet.
    hits: Vec<Hit>,
    /// Creatures damaged by a source with deathtouch since the last state-based actions.
    poisoned: BTreeSet<Id>,
    announced: Option<Announced>,
    /// The instants, sorceries and abilities of the stack.
    waiting: BTreeMap<Id, Waiting>,
    resolving: Option<Resolving>,
    /// What the resolving spell has moved: the old number, then the new one.
    became: BTreeMap<Id, Id>,
    /// What left its zone since the stack was last empty, as it was.
    last: BTreeMap<Id, Known>,
    /// Until end of turn, in the order they came.
    lasting: Vec<(Id, Change)>,
    fog: bool,
    frozen: BTreeSet<Id>,
    /// Abilities activated this turn, among the ones that can only be once.
    used: BTreeSet<(Id, usize)>,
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
            blocking: BTreeSet::new(),
            hits: vec![],
            struck: BTreeSet::new(),
            poisoned: BTreeSet::new(),
            announced: None,
            waiting: BTreeMap::new(),
            resolving: None,
            became: BTreeMap::new(),
            last: BTreeMap::new(),
            lasting: vec![],
            fog: false,
            frozen: BTreeSet::new(),
            used: BTreeSet::new(),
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
        self.card(self.of(id).card)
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
        self.permanents(seat).filter(|&id| self.creature(id))
    }

    // ---- changing ----

    /// The only way to change the game: an event is proposed, maybe replaced, applied, then told.
    fn happen(&mut self, proposed: Event) {
        for mut event in self.replaced(proposed) {
            let then = self.apply(&mut event);
            self.log.push(event);
            for next in then {
                self.happen(next);
            }
        }
    }

    /// Replacement and prevention effects (CR 614 to 616). Two of these never apply to the same event.
    fn replaced(&self, mut event: Event) -> Vec<Event> {
        match &mut event {
            Event::Moved {
                from: Zone::Stack,
                to,
                from_id,
                ..
            } if self.waiting.get(from_id).is_some_and(|w| w.flashback) => *to = Zone::Exile,
            Event::Moved {
                to: Zone::Battlefield,
                from_id,
                tapped,
                ..
            } => *tapped |= self.def(*from_id).enters_tapped,
            Event::Damage { combat: true, .. } if self.fog => return vec![],
            // CR 702.16e
            Event::Damage {
                source,
                target: Target::Object(id),
                ..
            } if self.protected(*id, &self.known(*source)) => return vec![],
            _ => {}
        }
        vec![event]
    }

    /// Returns what this event causes in turn.
    fn apply(&mut self, event: &mut Event) -> Vec<Event> {
        match event {
            // Done by the table, which draws the chance.
            Event::Mulligan(_) | Event::Kept(_) => {}
            Event::Targets { .. } | Event::Resolves(_) | Event::Fizzled(_) => {}
            // The ability was put there to get its number.
            Event::Activated { .. } | Event::Countered(_) => {}
            Event::Turn { number, active } => {
                self.table.set_turn(*number, *active);
                self.land_played = false;
                self.used.clear();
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
                tapped,
            } => {
                debug_assert_eq!(self.of(*from_id).zone, *from);
                if *from != Zone::Library {
                    self.last.insert(*from_id, self.known(*from_id));
                }
                *to_id = self.table.put(*seat, *from_id, *to);
                if *tapped {
                    self.table.set_tapped(*to_id, true);
                }
                if self.resolving.is_some() {
                    self.became.insert(*from_id, *to_id);
                }
                self.forget(*from_id);
            }
            Event::AbilityLeft(id) => {
                self.table.take_ability(*id);
                self.waiting.remove(id);
            }
            Event::Looked { seat, id } => self.table.show(*id, *seat),
            Event::Placed {
                seat,
                from_id,
                to_id,
                top,
            } => *to_id = self.table.place(*seat, *from_id, *top),
            Event::Changed { id, change } => self.lasting.push((*id, change.clone())),
            Event::Frozen(id) => {
                self.frozen.insert(*id);
            }
            Event::Fog => self.fog = true,
            Event::EffectsEnd => {
                self.lasting.clear();
                self.fog = false;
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
                self.blocking.insert(*id);
            }
            Event::LeftCombat(id) => {
                self.table.set_attacking(*id, 0);
                self.table.set_blocking(*id, 0);
                self.blocked.remove(id);
                self.blocking.remove(id);
                self.struck.remove(id);
            }
            // CR 120.3
            Event::Damage {
                source,
                target,
                amount,
                ..
            } => {
                let (by, amount) = (self.known(*source), *amount);
                let mut then = vec![];
                match *target {
                    Target::Player(seat) => then.push(Event::LifeLost { seat, amount }),
                    Target::Object(id) => {
                        let damage = self.of(id).damage.saturating_add(amount);
                        self.table.set_damage(id, damage);
                        if by.traits.contains(&Trait::Deathtouch) {
                            self.poisoned.insert(id);
                        }
                    }
                }
                if by.traits.contains(&Trait::Lifelink) {
                    let seat = by.controller;
                    then.push(Event::LifeGained { seat, amount });
                }
                return then;
            }
            Event::LifeGained { seat, amount } => {
                let life = self.life(*seat).saturating_add_unsigned(*amount);
                self.table.set_life(*seat, life);
            }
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
                (self.announced, self.resolving) = (None, None);
            }
        }
        vec![]
    }

    /// The object is no longer there: the effects on it end (CR 400.7).
    fn forget(&mut self, id: Id) {
        for set in [
            &mut self.settled,
            &mut self.blocked,
            &mut self.blocking,
            &mut self.struck,
            &mut self.poisoned,
            &mut self.frozen,
        ] {
            set.remove(&id);
        }
        self.waiting.remove(&id);
        self.lasting.retain(|(to, _)| *to != id);
        self.used.retain(|(of, _)| *of != id);
    }

    fn move_to(&mut self, seat: Seat, id: Id, to: Zone) {
        self.arrive(seat, id, to, false);
    }
    fn arrive(&mut self, seat: Seat, id: Id, to: Zone, tapped: bool) {
        self.happen(Event::Moved {
            seat,
            from: self.of(id).zone,
            to,
            from_id: id,
            to_id: 0,
            tapped,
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
