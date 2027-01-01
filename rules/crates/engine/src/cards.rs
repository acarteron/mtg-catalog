//! What the engine knows of a card. A card is played in full or refused by name.
use crate::Trait;
use crate::mana::Cost;
use crate::program::{self, Activated, Place, Price, Program};
use mtg_oracle::ir::{
    self, Ability, CardType, Effect, KeywordArg, Limit, Mana, Object, Player, Static,
};
use mtg_oracle::{Face, Lexicon, lexer::DASH, parse_face};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// A type of mana (CR 106.1b): the five colours, or colourless.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Colour {
    W,
    U,
    B,
    R,
    G,
    C,
}
use Colour::*;

const COLOURS: [Colour; 5] = [W, U, B, R, G];

impl Colour {
    pub(crate) fn of(symbol: &str) -> Option<Colour> {
        Some(match symbol.trim_matches(['{', '}']) {
            "W" => W,
            "U" => U,
            "B" => B,
            "R" => R,
            "G" => G,
            "C" => C,
            _ => return None,
        })
    }
}

/// A card as the Oracle has it, in English. The copy on the table may say it in another language.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Printed {
    pub name: String,
    pub mana_cost: String,
    pub type_line: String,
    pub power: String,
    pub toughness: String,
    pub text: String,
    /// "WU" for white and blue. Neither the cost nor the text always tells (colour indicators).
    pub colours: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unsupported {
    pub name: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct CardDef {
    pub name: String,
    pub types: Vec<CardType>,
    /// In lower case, like the subtypes.
    pub supertypes: Vec<String>,
    pub subtypes: Vec<String>,
    pub colours: Vec<Colour>,
    pub mana_value: i32,
    pub power: i32,
    pub toughness: i32,
    /// None: it cannot be cast (CR 202.1b).
    pub price: Option<Price>,
    /// To cast it from the graveyard (CR 702.34).
    pub flashback: Option<Price>,
    /// An instant or sorcery: one for each mode.
    pub modes: Vec<Program>,
    pub traits: Vec<Trait>,
    pub enters_tapped: bool,
    /// Tapped, it gives one mana of one of these.
    pub mana: BTreeSet<Colour>,
    pub abilities: Vec<Activated>,
}

impl CardDef {
    pub fn new(p: &Printed) -> Result<CardDef, Unsupported> {
        read(p).map_err(|why| Unsupported {
            name: p.name.clone(),
            why,
        })
    }
    pub fn is(&self, t: CardType) -> bool {
        self.types.contains(&t)
    }
    pub fn creature(&self) -> bool {
        self.is(CardType::Creature)
    }
    pub fn land(&self) -> bool {
        self.is(CardType::Land)
    }
    pub fn legendary(&self) -> bool {
        self.supertypes.iter().any(|s| s == "legendary")
    }
    /// An instant or a sorcery: it does not stay.
    pub fn instructions(&self) -> bool {
        self.is(CardType::Instant) || self.is(CardType::Sorcery)
    }
}

fn read(p: &Printed) -> Result<CardDef, String> {
    let (types, subtypes) = p.type_line.split_once(DASH).unwrap_or((&p.type_line, ""));
    let mut def = CardDef {
        name: p.name.clone(),
        types: vec![],
        supertypes: vec![],
        subtypes: words(subtypes),
        colours: vec![],
        mana_value: 0,
        power: 0,
        toughness: 0,
        price: None,
        flashback: None,
        modes: vec![],
        traits: vec![],
        enters_tapped: false,
        mana: BTreeSet::new(),
        abilities: vec![],
    };
    for t in types.split_whitespace() {
        def.types.push(match t {
            "Basic" | "Legendary" | "Snow" => {
                def.supertypes.push(t.to_lowercase());
                continue;
            }
            "Land" => CardType::Land,
            "Creature" => CardType::Creature,
            "Artifact" => CardType::Artifact,
            "Enchantment" => CardType::Enchantment,
            "Instant" => CardType::Instant,
            "Sorcery" => CardType::Sorcery,
            _ => return Err(format!("\"{t}\" cards are not played yet")),
        });
    }
    if def.types.is_empty() {
        return Err("it has no type".into());
    }
    // CR 205.4e is only recalled by a reminder text.
    if def.instructions() && def.legendary() {
        return Err("legendary spells are not played yet".into());
    }
    for c in p.colours.chars() {
        let colour = Colour::of(&c.to_string()).filter(|c| *c != C);
        def.colours
            .push(colour.ok_or_else(|| format!("its colours are \"{}\"", p.colours))?);
    }
    if def.creature() {
        let number = |s: &str| {
            s.parse()
                .map_err(|_| format!("its power or toughness is \"{s}\""))
        };
        (def.power, def.toughness) = (number(&p.power)?, number(&p.toughness)?);
    }
    if !p.mana_cost.is_empty() {
        let cost = Cost::read(&p.mana_cost);
        let mana = cost.ok_or_else(|| format!("its cost is \"{}\"", p.mana_cost))?;
        def.mana_value = (mana.generic + mana.symbols.len()) as i32;
        def.price = Some(Price {
            mana,
            ..Default::default()
        });
    }
    // CR 305.6: the basic land types give their mana without a word.
    if def.land() {
        let basic = |s: &String| match s.as_str() {
            "plains" => Some(W),
            "island" => Some(U),
            "swamp" => Some(B),
            "mountain" => Some(R),
            "forest" => Some(G),
            _ => None,
        };
        def.mana = def.subtypes.iter().filter_map(basic).collect();
    }

    let face = Face {
        name: &p.name,
        type_line: &p.type_line,
        text: &p.text,
    };
    let abilities = parse_face(&face, &lexicon(&def.subtypes, &p.type_line))
        .map_err(|e| format!("this text is not understood: {}", e[0].line))?;
    for a in &abilities {
        def.learn(a)
            .ok_or_else(|| format!("the engine cannot do this yet: {a:?}"))?;
    }
    // CR 702.34a and 601.2f: the additional costs are paid whatever the way to cast it.
    for a in &abilities {
        let Ability::AdditionalCost(more) = a else {
            continue;
        };
        for price in def.price.iter_mut().chain(&mut def.flashback) {
            price
                .add(more)
                .filter(|_| !price.tap && !price.sacrifice_this && !price.discard_this)
                .ok_or_else(|| format!("the engine cannot do this yet: {a:?}"))?;
        }
    }
    if def.instructions() && def.modes.is_empty() {
        return Err("it does nothing".into());
    }
    Ok(def)
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// A card may be newer than the list of subtypes.
fn lexicon(subtypes: &[String], type_line: &str) -> Cow<'static, Lexicon> {
    let known = Lexicon::known();
    if subtypes.iter().all(|s| known.has(s)) {
        return Cow::Borrowed(known);
    }
    let mut more = known.clone();
    more.add_type_line(type_line);
    Cow::Owned(more)
}

impl CardDef {
    /// None when the engine cannot carry out all of it.
    fn learn(&mut self, a: &Ability) -> Option<()> {
        match a {
            Ability::Keyword(k) => match (k.name.as_str(), &k.arg) {
                // The colours are given with the card.
                ("devoid", KeywordArg::None) => {}
                ("flashback", KeywordArg::Cost(cost)) if self.instructions() => {
                    let mut price = Price::default();
                    price.add(cost)?;
                    self.flashback = Some(price);
                }
                // CR 702.29a
                ("cycling", KeywordArg::Cost(cost)) => {
                    let mut price = Price::default();
                    price.add(cost)?;
                    price.discard_this = true;
                    self.abilities.push(Activated {
                        price,
                        program: program::program(
                            &[Effect::Draw(Player::You, ir::Amount::N(1))],
                            false,
                        )?,
                        from: Place::Hand,
                        sorcery: false,
                        once: false,
                        your_turn: false,
                        mana: false,
                    });
                }
                _ => self.traits.push(program::characteristic(k)?),
            },
            Ability::Spell(effects) => self.modes = program::modes(effects, true)?,
            Ability::Activated {
                cost,
                effects,
                limits,
            } => match mana_ability(a) {
                Some(colours) if !self.instructions() => self.mana.extend(colours),
                _ => {
                    let a = activated(cost, effects, limits)?;
                    self.abilities.push(a);
                }
            },
            Ability::Static {
                condition: None,
                effects,
            } if !self.instructions() => {
                for s in effects {
                    match s {
                        Static::EntersTapped(Object::This) => self.enters_tapped = true,
                        s => self.traits.extend(program::of_itself(s)?),
                    }
                }
            }
            // Added to each price once they are all known.
            Ability::AdditionalCost(_) => {}
            _ => return None,
        }
        Some(())
    }
}

fn activated(cost: &[ir::Cost], effects: &[Effect], limits: &[Limit]) -> Option<Activated> {
    let mut price = Price::default();
    price.add(cost)?;
    let program = program::program(effects, false)?;
    let buried = |e: &Effect| match e {
        Effect::ReturnToHand(what) | Effect::ReturnToBattlefield { what, .. } => {
            *what == Object::ThisIn(ir::Zone::YourGraveyard)
        }
        _ => false,
    };
    let from = if price.discard_this {
        Place::Hand
    } else if effects.iter().any(buried) {
        Place::Graveyard
    } else {
        Place::Battlefield
    };
    if from != Place::Battlefield && (price.tap || price.sacrifice_this) {
        return None;
    }
    // CR 605.1a. One that does something else too is not worth the trouble yet.
    let gives = |a: &program::Act| matches!(a, program::Act::AddMana(_));
    let mana = program.slots.is_empty() && program.acts.iter().any(gives);
    if mana && !program.acts.iter().all(gives) {
        return None;
    }
    Some(Activated {
        price,
        program,
        from,
        sorcery: limits.contains(&Limit::SorcerySpeed),
        once: limits.contains(&Limit::OncePerTurn),
        your_turn: limits.contains(&Limit::YourTurn),
        mana,
    })
}

/// "{T}: Add" one mana. Several such abilities of a card are the same as one with more choices.
fn mana_ability(a: &Ability) -> Option<Vec<Colour>> {
    let Ability::Activated {
        cost,
        effects,
        limits,
    } = a
    else {
        return None;
    };
    if cost[..] != [ir::Cost::Tap] || !limits.is_empty() {
        return None;
    }
    match &effects[..] {
        [Effect::AddMana(Player::You, Mana::OneOf(choices))] => choices
            .iter()
            .map(|c| match &c[..] {
                [one] => Colour::of(one),
                _ => None,
            })
            .collect(),
        [
            Effect::AddMana(
                Player::You,
                Mana::AnyColor(ir::Amount::N(1)) | Mana::AnyOneColor(ir::Amount::N(1)),
            ),
        ] => Some(COLOURS.to_vec()),
        _ => None,
    }
}
