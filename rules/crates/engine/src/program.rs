//! What an instant, a sorcery or an activated ability does, in the few instructions that the engine
//! carries out. Whatever has no instruction here makes its card refused.
use crate::mana::Cost;
use crate::{Change, Colour, From, Trait};
use mtg_oracle::ir::{
    self, Ability, Amount, CardType, Controller, Duration, Effect, Filter, Keyword, KeywordArg,
    Kind, Mana, Object, Player, Quality, Signed, Static,
};
use mtg_proto::game::Zone;
use serde::{Deserialize, Serialize};

/// What a "target" of the text may be (CR 115).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum Aim {
    /// "any target": a creature or a player.
    Any,
    Player,
    Opponent,
    Object(Filter),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Slot {
    pub aim: Aim,
    pub min: usize,
    pub max: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum Who {
    You,
    Each,
    Opponents,
    /// The player targeted by this slot.
    Slot(usize),
    ControllerOf(usize),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum What {
    This,
    /// What this slot targets.
    Slot(usize),
    All(Filter),
    Players(Who),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum Act {
    Draw(Who, usize),
    Discard(Who, usize),
    DiscardHand(Who),
    Sacrifice(Who, usize, Filter),
    SacrificeThis,
    GainLife(Who, u32),
    LoseLife(Who, u32),
    Mill(Who, usize),
    Scry(usize),
    AddMana(Vec<Colour>),
    Damage {
        source: What,
        amount: u32,
        to: What,
    },
    Destroy(What),
    Exile(What),
    ToHand(What),
    /// `yours`: under your control, and not the one of its owner.
    ToBattlefield {
        what: What,
        tapped: bool,
        yours: bool,
    },
    Tap(What),
    Untap(What),
    SkipUntap(What),
    Counter(What),
    /// Until end of turn.
    Change(What, Vec<Change>),
    Fight(What, What),
    Fog,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(crate) struct Program {
    pub slots: Vec<Slot>,
    pub acts: Vec<Act>,
}

/// All that is paid to cast a spell or activate an ability.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(crate) struct Price {
    pub mana: Cost,
    pub tap: bool,
    pub life: u32,
    pub sacrifice_this: bool,
    pub discard_this: bool,
    /// So many of these permanents.
    pub sacrifice: Option<(usize, Filter)>,
    pub discard: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Activated {
    pub price: Price,
    pub program: Program,
    /// Where the card must be.
    pub from: Place,
    pub sorcery: bool,
    pub once: bool,
    pub your_turn: bool,
    /// It does not use the stack (CR 605).
    pub mana: bool,
}

/// Where an ability can be activated from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Place {
    Battlefield,
    Hand,
    Graveyard,
}
impl Place {
    pub fn zone(self) -> Zone {
        match self {
            Place::Battlefield => Zone::Battlefield,
            Place::Hand => Zone::Hand,
            Place::Graveyard => Zone::Graveyard,
        }
    }
}

impl Price {
    /// None when a part of it is not supported, or asks twice for the same kind of thing.
    pub fn add(&mut self, costs: &[ir::Cost]) -> Option<()> {
        for c in costs {
            match c {
                ir::Cost::Mana(symbols) => {
                    let more = Cost::of(symbols.iter().map(String::as_str))?;
                    self.mana.generic += more.generic;
                    self.mana.symbols.extend(more.symbols);
                }
                ir::Cost::Tap if !self.tap => self.tap = true,
                ir::Cost::PayLife(n) => self.life += count(n)? as u32,
                ir::Cost::Sacrifice(Object::This) if !self.sacrifice_this => {
                    self.sacrifice_this = true
                }
                ir::Cost::Sacrifice(Object::Choose(n, f)) if self.sacrifice.is_none() => {
                    self.sacrifice = Some((count(n)?, permanents(f)?))
                }
                ir::Cost::Discard(n) if self.discard == 0 => self.discard = count(n)?,
                ir::Cost::DiscardThis if !self.discard_this => self.discard_this = true,
                _ => return None,
            }
        }
        Some(())
    }
}

fn count(n: &Amount) -> Option<usize> {
    match n {
        Amount::N(n) => usize::try_from(*n).ok(),
        Amount::X => None,
    }
}

// ---- filters ----

/// The same filter, if all of it can be checked.
fn filter(f: &Filter) -> Option<Filter> {
    let zone = match f.kind {
        Kind::Permanent | Kind::Spell => f.zone.is_none(),
        Kind::Card => matches!(
            f.zone,
            Some(ir::Zone::YourGraveyard | ir::Zone::AnyGraveyard)
        ),
    };
    let fine = zone
        && f.controller != Some(Controller::TargetPlayer)
        && f.qualities.iter().all(|q| quality(q, f.kind));
    fine.then(|| f.clone())
}
fn permanents(f: &Filter) -> Option<Filter> {
    filter(f).filter(|f| f.kind == Kind::Permanent)
}
fn quality(q: &Quality, kind: Kind) -> bool {
    match q {
        Quality::Color(c) => Colour::of(&c.to_string()).is_some(),
        Quality::Keyword(k) => keyword(k).is_some(),
        Quality::Counter(_) => false,
        // Said of a permanent only.
        Quality::Tapped | Quality::Untapped | Quality::Attacking | Quality::Blocking => {
            kind == Kind::Permanent
        }
        Quality::Type(t) => !matches!(t, CardType::Battle | CardType::Planeswalker),
        Quality::Not(q) => match &**q {
            // No such card is played: nothing is one.
            Quality::Type(_) => true,
            q => quality(q, kind),
        },
        Quality::AnyOf(all) => all.iter().all(|q| match q {
            Quality::Type(_) => true,
            q => quality(q, kind),
        }),
        Quality::Colorless
        | Quality::Multicolored
        | Quality::Supertype(_)
        | Quality::Token
        | Quality::Subtype(_)
        | Quality::Power(..)
        | Quality::Toughness(..)
        | Quality::ManaValue(..) => true,
    }
}

// ---- keywords ----

/// A keyword without anything after it.
pub(crate) fn keyword(name: &str) -> Option<Trait> {
    Some(match name {
        "flying" => Trait::Flying,
        "reach" => Trait::Reach,
        "first strike" => Trait::FirstStrike,
        "double strike" => Trait::DoubleStrike,
        "trample" => Trait::Trample,
        "deathtouch" => Trait::Deathtouch,
        "lifelink" => Trait::Lifelink,
        "vigilance" => Trait::Vigilance,
        "haste" => Trait::Haste,
        "menace" => Trait::Menace,
        "defender" => Trait::Defender,
        "flash" => Trait::Flash,
        "indestructible" => Trait::Indestructible,
        "hexproof" => Trait::HexproofFrom(From::Everything),
        "shroud" => Trait::Shroud,
        "fear" => Trait::Fear,
        "intimidate" => Trait::Intimidate,
        "shadow" => Trait::Shadow,
        "horsemanship" => Trait::Horsemanship,
        "skulk" => Trait::Skulk,
        "changeling" => Trait::Changeling,
        "plainswalk" => Trait::Landwalk("plains".into()),
        "islandwalk" => Trait::Landwalk("island".into()),
        "swampwalk" => Trait::Landwalk("swamp".into()),
        "mountainwalk" => Trait::Landwalk("mountain".into()),
        "forestwalk" => Trait::Landwalk("forest".into()),
        _ => return None,
    })
}

pub(crate) fn characteristic(k: &Keyword) -> Option<Trait> {
    match &k.arg {
        KeywordArg::None => keyword(&k.name),
        KeywordArg::Quality(q) => {
            let from = match q.as_str() {
                "white" => From::Colour(Colour::W),
                "blue" => From::Colour(Colour::U),
                "black" => From::Colour(Colour::B),
                "red" => From::Colour(Colour::R),
                "green" => From::Colour(Colour::G),
                "everything" => From::Everything,
                "monocolored" => From::Monocoloured,
                "multicolored" => From::Multicoloured,
                "artifacts" => From::Artifacts,
                "creatures" => From::Creatures,
                "enchantments" => From::Enchantments,
                "instants" => From::Instants,
                _ => return None,
            };
            match k.name.as_str() {
                "protection" => Some(Trait::Protection(from)),
                "hexproof from" => Some(Trait::HexproofFrom(from)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// What a permanent says of itself without any condition.
pub(crate) fn of_itself(s: &Static) -> Option<Vec<Trait>> {
    Some(match s {
        Static::CantBlock(Object::This) => vec![Trait::CantBlock],
        Static::CantAttack(Object::This) => vec![Trait::CantAttack],
        Static::CantAttackOrBlock(Object::This) => vec![Trait::CantAttack, Trait::CantBlock],
        Static::CantBeBlocked(Object::This, None) => vec![Trait::CantBeBlocked],
        _ => return None,
    })
}

// ---- instructions ----

/// What the text has named so far, in the order of the slots: "it" is the last one that matches.
#[derive(Default)]
struct Reader {
    program: Program,
    named: Vec<Named>,
}
#[derive(PartialEq)]
enum Named {
    Object(Object),
    Player(Player),
}

/// One program for each way to cast it: several for "choose one".
pub(crate) fn modes(effects: &[Effect], spell: bool) -> Option<Vec<Program>> {
    match effects {
        [
            Effect::Modal {
                min: 1,
                max: 1,
                modes,
            },
        ] => modes.iter().map(|m| program(m, spell)).collect(),
        _ => Some(vec![program(effects, spell)?]),
    }
}

pub(crate) fn program(effects: &[Effect], spell: bool) -> Option<Program> {
    let mut r = Reader::default();
    for e in effects {
        let act = r.act(e)?;
        r.program.acts.push(act);
    }
    // "another target": in a spell, it is another than the one before, which is not modelled.
    let other = |s: &Slot| matches!(&s.aim, Aim::Object(f) if f.other);
    (!spell || !r.program.slots.iter().any(other)).then_some(r.program)
}

impl Reader {
    fn slot(&mut self, named: Named, aim: Aim, min: usize, max: usize) -> usize {
        self.named.push(named);
        self.program.slots.push(Slot { aim, min, max });
        self.named.len() - 1
    }
    fn back(&self, named: Named) -> Option<usize> {
        self.named.iter().rposition(|n| *n == named)
    }

    fn who(&mut self, p: &Player) -> Option<Who> {
        Some(match p {
            Player::You => Who::You,
            Player::Each => Who::Each,
            Player::EachOpponent => Who::Opponents,
            // Other than whom, if someone else was named?
            Player::EachOther if self.named.is_empty() => Who::Opponents,
            Player::Target => Who::Slot(self.slot(Named::Player(p.clone()), Aim::Player, 1, 1)),
            Player::TargetOpponent => {
                Who::Slot(self.slot(Named::Player(p.clone()), Aim::Opponent, 1, 1))
            }
            Player::Same(before) => match &**before {
                p @ (Player::Target | Player::TargetOpponent) => {
                    Who::Slot(self.back(Named::Player(p.clone()))?)
                }
                Player::ControllerOf(_) | Player::Each | Player::EachOpponent => {
                    self.who(before)?
                }
                _ => return None,
            },
            Player::ControllerOf(o) => match &**o {
                Object::Same(o) => Who::ControllerOf(self.back(Named::Object((**o).clone()))?),
                _ => return None,
            },
            _ => return None,
        })
    }

    fn what(&mut self, o: &Object) -> Option<What> {
        Some(match o {
            Object::This | Object::ThisIn(ir::Zone::YourGraveyard) => What::This,
            Object::AnyTarget => What::Slot(self.slot(Named::Object(o.clone()), Aim::Any, 1, 1)),
            Object::Target {
                min,
                max,
                filter: f,
            } => {
                let (min, max, aim) = (count(min)?, count(max)?, Aim::Object(filter(f)?));
                What::Slot(self.slot(Named::Object(o.clone()), aim, min, max))
            }
            Object::Same(o) => What::Slot(self.back(Named::Object((**o).clone()))?),
            Object::All(f) => What::All(filter(f)?),
            Object::Player(p) => What::Players(self.who(p)?),
            _ => return None,
        })
    }

    fn act(&mut self, e: &Effect) -> Option<Act> {
        Some(match e {
            Effect::Draw(p, n) => Act::Draw(self.who(p)?, count(n)?),
            Effect::Discard {
                who,
                amount,
                random: false,
            } => Act::Discard(self.who(who)?, count(amount)?),
            Effect::DiscardHand(p) => Act::DiscardHand(self.who(p)?),
            Effect::GainLife(p, n) => Act::GainLife(self.who(p)?, count(n)? as u32),
            Effect::LoseLife(p, n) => Act::LoseLife(self.who(p)?, count(n)? as u32),
            Effect::Mill(p, n) => Act::Mill(self.who(p)?, count(n)?),
            Effect::Scry(n) => Act::Scry(count(n)?),
            Effect::AddMana(Player::You, Mana::OneOf(choices)) => match &choices[..] {
                [symbols] => Act::AddMana(
                    symbols
                        .iter()
                        .map(|s| Colour::of(s))
                        .collect::<Option<_>>()?,
                ),
                _ => return None,
            },
            Effect::Damage { source, amount, to } => {
                let source = match self.what(source)? {
                    What::All(_) | What::Players(_) => return None,
                    one => one,
                };
                Act::Damage {
                    source,
                    amount: count(amount)? as u32,
                    to: self.what(to)?,
                }
            }
            // Nothing that is played can regenerate.
            Effect::Destroy { what, .. } => Act::Destroy(self.what(what)?),
            Effect::Exile(o) => Act::Exile(self.what(o)?),
            Effect::ReturnToHand(o) => Act::ToHand(self.what(o)?),
            Effect::ReturnToBattlefield {
                what,
                tapped,
                yours,
            } => Act::ToBattlefield {
                what: self.what(what)?,
                tapped: *tapped,
                yours: *yours,
            },
            Effect::Sacrifice(Player::You, Object::This) => Act::SacrificeThis,
            Effect::Sacrifice(p, Object::Choose(n, f)) => {
                Act::Sacrifice(self.who(p)?, count(n)?, permanents(f)?)
            }
            Effect::Tap(o) => Act::Tap(self.what(o)?),
            Effect::Untap(o) => Act::Untap(self.what(o)?),
            Effect::SkipNextUntap(o) => Act::SkipUntap(self.what(o)?),
            Effect::CounterSpell(o) => Act::Counter(self.what(o)?),
            Effect::Continuous {
                effect,
                duration: Duration::EndOfTurn,
            } => {
                let (o, changes) = match effect {
                    Static::Pump(o, pt) => match (&pt.power, &pt.toughness) {
                        (Signed::N(p), Signed::N(t)) => (o, vec![Change::Pump(*p, *t)]),
                        _ => return None,
                    },
                    Static::Grant(o, abilities) => {
                        let one = |a: &Ability| match a {
                            Ability::Keyword(k) => characteristic(k).map(Change::Gain),
                            _ => None,
                        };
                        (o, abilities.iter().map(one).collect::<Option<_>>()?)
                    }
                    Static::CantBlock(o) => (o, vec![Change::Gain(Trait::CantBlock)]),
                    Static::CantAttack(o) => (o, vec![Change::Gain(Trait::CantAttack)]),
                    Static::CantBeBlocked(o, None) => (o, vec![Change::Gain(Trait::CantBeBlocked)]),
                    _ => return None,
                };
                Act::Change(self.what(o)?, changes)
            }
            Effect::Fight(a, b) => Act::Fight(self.what(a)?, self.what(b)?),
            Effect::PreventCombatDamage => Act::Fog,
            _ => return None,
        })
    }
}
