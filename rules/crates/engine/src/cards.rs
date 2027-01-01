//! What the engine knows of a card. A card is played in full or refused by name.
use crate::mana::Cost;
use mtg_oracle::ir::{self, Ability, Effect, Mana, Player};
use mtg_oracle::{Face, Lexicon, lexer::DASH, parse_face};
use serde::{Deserialize, Serialize};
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
        Some(match symbol {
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unsupported {
    pub name: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct CardDef {
    pub name: String,
    pub land: bool,
    pub creature: bool,
    pub legendary: bool,
    /// None: it cannot be cast (CR 202.1b).
    pub cost: Option<Cost>,
    pub power: i32,
    pub toughness: i32,
    /// Tapped, it gives one mana of one of these.
    pub mana: BTreeSet<Colour>,
}

impl CardDef {
    pub fn new(p: &Printed) -> Result<CardDef, Unsupported> {
        read(p).map_err(|why| Unsupported {
            name: p.name.clone(),
            why,
        })
    }
}

fn read(p: &Printed) -> Result<CardDef, String> {
    let (types, subtypes) = p.type_line.split_once(DASH).unwrap_or((&p.type_line, ""));
    let types: Vec<&str> = types.split_whitespace().collect();
    for t in &types {
        if ![
            "Basic",
            "Legendary",
            "Snow",
            "Land",
            "Creature",
            "Artifact",
            "Enchantment",
        ]
        .contains(t)
        {
            return Err(format!("\"{t}\" cards are not played yet"));
        }
    }
    let is = |t| types.contains(&t);
    let (land, creature) = (is("Land"), is("Creature"));
    if !land && !creature && !is("Artifact") && !is("Enchantment") {
        return Err("it has no type".into());
    }
    let number = |s: &str| match s.parse() {
        Ok(n) if creature => Ok(n),
        _ if !creature => Ok(0),
        _ => Err(format!("its power or toughness is \"{s}\"")),
    };
    let mut lexicon = Lexicon::default();
    lexicon.add_type_line(&p.type_line);
    let face = Face {
        name: &p.name,
        type_line: &p.type_line,
        text: &p.text,
    };
    let abilities = parse_face(&face, &lexicon)
        .map_err(|e| format!("this text is not understood: {}", e[0].line))?;
    // CR 305.6: the basic land types give their mana without a word.
    let mut mana: BTreeSet<Colour> = subtypes
        .split_whitespace()
        .filter(|_| land)
        .filter_map(|s| match s {
            "Plains" => Some(W),
            "Island" => Some(U),
            "Swamp" => Some(B),
            "Mountain" => Some(R),
            "Forest" => Some(G),
            _ => None,
        })
        .collect();
    for a in &abilities {
        mana.extend(
            mana_ability(a).ok_or_else(|| format!("the engine cannot do this yet: {a:?}"))?,
        );
    }
    Ok(CardDef {
        name: p.name.clone(),
        land,
        creature,
        legendary: is("Legendary"),
        cost: match p.mana_cost.as_str() {
            "" => None,
            cost => Some(Cost::read(cost).ok_or_else(|| format!("its cost is \"{cost}\""))?),
        },
        power: number(&p.power)?,
        toughness: number(&p.toughness)?,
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
                [one] => Colour::of(one.trim_matches(['{', '}'])),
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
