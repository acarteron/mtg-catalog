//! Recursive descent over the token stream.
//!
//! Every function returns `None` when it does not recognise what follows; `attempt` then restores
//! the state. Nothing is skipped: a line is accepted only if every token was consumed.

mod effects;
mod nouns;

use crate::ir::*;
use crate::lexer::{BULLET, DASH, Tok, Token, lex};
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// CR 205.3m, then 205.3g to 205.3q, one word per line.
const CREATURE_TYPES: &str = include_str!("creature_types.txt");
const OTHER_SUBTYPES: &str = include_str!("other_subtypes.txt");

/// In lower case.
pub fn is_creature_type(word: &str) -> bool {
    CREATURE_TYPES.lines().any(|t| t == word)
}

/// The subtypes that exist, learnt from type lines: "Goblins" is a noun only if some card is one.
#[derive(Default, Clone)]
pub struct Lexicon {
    subtypes: BTreeSet<String>,
}

impl Lexicon {
    /// The subtypes listed by the rules.
    pub fn known() -> &'static Lexicon {
        static KNOWN: LazyLock<Lexicon> = LazyLock::new(|| Lexicon {
            subtypes: (CREATURE_TYPES.lines().chain(OTHER_SUBTYPES.lines()))
                .map(str::to_string)
                .collect(),
        });
        &KNOWN
    }

    /// In lower case.
    pub fn has(&self, subtype: &str) -> bool {
        self.subtypes.contains(subtype)
    }

    pub fn add_type_line(&mut self, type_line: &str) {
        for face in type_line.split("//") {
            if let Some((_, subs)) = face.split_once(DASH) {
                self.subtypes
                    .extend(subs.split_whitespace().map(str::to_lowercase));
            }
        }
    }

    /// The singular subtype and whether `word` was a plural.
    fn subtype(&self, word: &str) -> Option<(String, bool)> {
        if self.subtypes.contains(word) {
            return Some((word.to_string(), false));
        }
        [
            ("ves", "f"),
            ("ies", "y"),
            ("men", "man"),
            ("es", ""),
            ("s", ""),
            ("mice", "mouse"),
        ]
        .iter()
        .filter_map(|(plural, single)| Some(format!("{}{single}", word.strip_suffix(plural)?)))
        .find(|s| self.subtypes.contains(s))
        .map(|s| (s, true))
    }
}

pub struct Face<'a> {
    pub name: &'a str,
    pub type_line: &'a str,
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: String,
    /// The text from the furthest token the parser reached.
    pub at: String,
}

/// All the abilities of a face, or every line that was refused.
pub fn parse_face(face: &Face, lexicon: &Lexicon) -> Result<Vec<Ability>, Vec<ParseError>> {
    let spell = ["Instant", "Sorcery"]
        .iter()
        .any(|t| face.type_line.contains(t));
    let mut abilities: Vec<Ability> = Vec::new();
    let mut errors = Vec::new();
    for line in logical_lines(&normalize(face)) {
        match parse_line(&line, lexicon, spell) {
            Ok(parsed) => {
                for a in parsed {
                    // The lines of a spell are one sequence of instructions.
                    match (abilities.last_mut(), a) {
                        (Some(Ability::Spell(all)), Ability::Spell(more)) => all.extend(more),
                        (_, a) => abilities.push(a),
                    }
                }
            }
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() {
        Ok(abilities)
    } else {
        Err(errors)
    }
}

/// Drops reminder text and replaces the card's name by `~`.
fn normalize(face: &Face) -> String {
    let mut depth = 0;
    let text: String = face
        .text
        .chars()
        .filter(|c| {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    return false;
                }
                _ => {}
            }
            depth == 0
        })
        .collect();
    let text = replace_name(&text, face.name);
    match face.name.split_once(',') {
        Some((short, _)) => replace_name(&text, short),
        None => text,
    }
}

fn replace_name(text: &str, name: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = (!name.is_empty()).then(|| rest.find(name)).flatten() {
        let (before, after) = (&rest[..i], &rest[i + name.len()..]);
        let inside =
            before.ends_with(char::is_alphanumeric) || after.starts_with(char::is_alphanumeric);
        out.push_str(before);
        out.push_str(if inside { name } else { "~" });
        rest = after;
    }
    out + rest
}

/// One entry per ability: the bullets of a modal ability belong to the line above.
fn logical_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match out.last_mut() {
            Some(prev) if line.starts_with(BULLET) => {
                prev.push(' ');
                prev.push_str(line);
            }
            _ => out.push(line.to_string()),
        }
    }
    out
}

fn parse_line(line: &str, lexicon: &Lexicon, spell: bool) -> Result<Vec<Ability>, ParseError> {
    let error = |at: usize| ParseError {
        line: line.to_string(),
        at: line[at..].to_string(),
    };
    let toks = lex(line).map_err(error)?;
    let mut p = P {
        toks: &toks,
        pos: 0,
        far: 0,
        lexicon,
        spell,
        object: None,
        player: None,
    };
    match p.line() {
        Some(a) => Ok(a),
        None => Err(error(toks.get(p.far).map_or(line.len(), |t| t.at))),
    }
}

pub(crate) struct P<'a> {
    toks: &'a [Token],
    pos: usize,
    far: usize,
    lexicon: &'a Lexicon,
    spell: bool,
    /// Antecedents: what "it" and "that player" refer to.
    object: Option<Object>,
    player: Option<Player>,
}

const ABILITY_WORDS: &[&str] = &[
    "addendum",
    "alliance",
    "battalion",
    "bloodrush",
    "celebration",
    "channel",
    "chroma",
    "cohort",
    "constellation",
    "converge",
    "corrupted",
    "coven",
    "delirium",
    "descend 4",
    "descend 8",
    "domain",
    "eerie",
    "eminence",
    "enrage",
    "fateful hour",
    "ferocious",
    "flurry",
    "formidable",
    "grandeur",
    "hellbent",
    "heroic",
    "imprint",
    "inspired",
    "kinship",
    "landfall",
    "lieutenant",
    "magecraft",
    "metalcraft",
    "morbid",
    "pack tactics",
    "parley",
    "radiance",
    "raid",
    "rally",
    "revolt",
    "spell mastery",
    "survival",
    "threshold",
    "undergrowth",
    "valiant",
    "void",
    "will of the council",
];

pub(crate) const KEYWORDS: &[&str] = &[
    "flying",
    "trample",
    "vigilance",
    "haste",
    "menace",
    "reach",
    "defender",
    "deathtouch",
    "first strike",
    "double strike",
    "lifelink",
    "flash",
    "indestructible",
    "hexproof",
    "shroud",
    "prowess",
    "changeling",
    "infect",
    "fear",
    "intimidate",
    "shadow",
    "wither",
    "flanking",
    "horsemanship",
    "skulk",
    "convoke",
    "devoid",
    "exalted",
    "cascade",
    "rebound",
    "storm",
    "delve",
    "persist",
    "undying",
    "improvise",
    "exploit",
    "evolve",
    "split second",
    "partner",
    "ascend",
    "extort",
    "myriad",
    "mentor",
    "melee",
    "riot",
    "training",
    "decayed",
    "phasing",
    "banding",
    "battle cry",
    "unleash",
    "soulbond",
    "living weapon",
    "sunburst",
    "retrace",
    "epic",
    "conspire",
    "assist",
    "demonstrate",
    "compleated",
    "ingest",
    "gravestorm",
    "hideaway",
    "aftermath",
    "start your engines!",
    "bargain",
    "jump-start",
    "dethrone",
    "enlist",
    "ravenous",
    "read ahead",
    "daybound",
    "nightbound",
    "islandwalk",
    "swampwalk",
    "forestwalk",
    "mountainwalk",
    "plainswalk",
    "landwalk",
    "choose a background",
    "doctor's companion",
    "fuse",
];
const COST_KEYWORDS: &[&str] = &[
    "ward",
    "equip",
    "cycling",
    "kicker",
    "multikicker",
    "flashback",
    "morph",
    "megamorph",
    "disguise",
    "madness",
    "unearth",
    "foretell",
    "bestow",
    "echo",
    "cumulative upkeep",
    "ninjutsu",
    "plot",
    "warp",
    "entwine",
    "evoke",
    "overload",
    "encore",
    "disturb",
    "level up",
    "dash",
    "buyback",
    "splice onto arcane",
    "embalm",
    "eternalize",
    "escalate",
    "spectacle",
    "emerge",
    "outlast",
    "scavenge",
    "transmute",
    "transfigure",
    "replicate",
    "recover",
    "fortify",
    "reconfigure",
    "blitz",
    "prowl",
    "surge",
    "miracle",
    "mutate",
    "offspring",
    "squad",
    "harmonize",
    "mobilize",
    "aura swap",
    "basic landcycling",
    "landcycling",
    "plainscycling",
    "islandcycling",
    "swampcycling",
    "mountaincycling",
    "forestcycling",
    "wizardcycling",
    "slivercycling",
    "sneak",
];
const NUMBER_KEYWORDS: &[&str] = &[
    "crew",
    "bushido",
    "toxic",
    "saddle",
    "soulshift",
    "modular",
    "vanishing",
    "fading",
    "renown",
    "devour",
    "bloodthirst",
    "annihilator",
    "rampage",
    "afflict",
    "afterlife",
    "fabricate",
    "tribute",
    "graft",
    "dredge",
    "amplify",
    "absorb",
    "poisonous",
    "frenzy",
    "ripple",
    "backup",
    "casualty",
    "firebending",
    "impending",
    "mobilize",
];

impl P<'_> {
    // --- primitives ---

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos).map(|t| &t.tok)
    }

    fn advance(&mut self, n: usize) {
        self.pos += n;
        self.far = self.far.max(self.pos);
    }

    fn done(&self) -> bool {
        self.pos == self.toks.len()
    }

    /// Runs `f`; on `None`, everything it did is undone.
    fn attempt<T>(&mut self, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let saved = (self.pos, self.object.clone(), self.player.clone());
        let r = f(self);
        if r.is_none() {
            (self.pos, self.object, self.player) = saved;
        }
        r
    }

    /// Consumes a phrase, all or nothing. Pieces are separated by spaces, punctuation included.
    fn w(&mut self, phrase: &str) -> bool {
        let mut n = 0;
        for piece in phrase.split(' ') {
            let ok = match self.toks.get(self.pos + n).map(|t| &t.tok) {
                Some(Tok::Word(w, _)) => w == piece,
                Some(Tok::Punct(c)) => piece.chars().eq([*c]),
                Some(Tok::Num(k)) => piece.parse() == Ok(*k),
                Some(Tok::This) => piece == "~",
                _ => false,
            };
            if !ok {
                return false;
            }
            n += 1;
        }
        self.advance(n);
        true
    }

    /// The first phrase of `list` that matches.
    fn any(&mut self, list: &[&str]) -> bool {
        list.iter().any(|p| self.w(p))
    }

    fn sym(&mut self) -> Option<String> {
        let Some(Tok::Sym(s)) = self.peek() else {
            return None;
        };
        let s = s.clone();
        self.advance(1);
        Some(s)
    }

    fn num(&mut self) -> Option<i32> {
        let Some(Tok::Num(n)) = self.peek() else {
            return None;
        };
        let n = *n;
        self.advance(1);
        Some(n)
    }

    fn amount(&mut self) -> Option<Amount> {
        if let Some(n) = self.num() {
            return Some(Amount::N(n));
        }
        if self.w("x") {
            return Some(Amount::X);
        }
        const WORDS: &[&str] = &[
            "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        ];
        if self.any(&["a", "an"]) {
            return Some(Amount::N(1));
        }
        let i = WORDS.iter().position(|n| self.w(n))?;
        Some(Amount::N(i as i32 + 1))
    }

    // --- lines ---

    fn line(&mut self) -> Option<Vec<Ability>> {
        if let Some(k) = self.attempt(|p| {
            let k = p.keyword_line()?;
            p.done().then_some(k)
        }) {
            return Some(k);
        }
        self.attempt(|p| {
            ABILITY_WORDS.iter().any(|a| p.w(a)).then_some(())?;
            p.w("\u{2014}").then_some(())
        });
        let a = self.ability()?;
        self.done().then_some(vec![a])
    }

    /// Any ability that is not a keyword; used for a line and inside quotes.
    fn ability(&mut self) -> Option<Ability> {
        if let Some(a) = self.attempt(Self::activated) {
            return Some(a);
        }
        if let Some(a) = self.attempt(Self::triggered) {
            return Some(a);
        }
        if let Some(a) = self.attempt(|p| {
            p.w("as an additional cost to cast this spell ,")
                .then_some(())?;
            let c = p.costs()?;
            p.w(".").then_some(Ability::AdditionalCost(c))
        }) {
            return Some(a);
        }
        if let Some(a) = self.attempt(|p| {
            let a = p.static_ability()?;
            p.at_end().then_some(a)
        }) {
            return Some(a);
        }
        if !self.spell {
            return None;
        }
        let effects = self.effects()?;
        Some(Ability::Spell(effects))
    }

    /// End of a sentence. One that ends with a quoted ability has no period of its own.
    fn stop(&mut self) -> bool {
        self.w(".")
            || (self.at_end()
                && self.pos >= 2
                && self.toks[self.pos - 1].tok == Tok::Punct('"')
                && self.toks[self.pos - 2].tok == Tok::Punct('.'))
    }

    /// End of the ability: end of line, or the quote that closes a granted ability.
    fn at_end(&self) -> bool {
        matches!(self.peek(), None | Some(Tok::Punct('"')))
    }

    // --- keywords ---

    fn keyword_line(&mut self) -> Option<Vec<Ability>> {
        let mut out = vec![self.keyword()?];
        while !self.done() {
            self.any(&[",", ";"]).then_some(())?;
            out.push(self.keyword()?);
        }
        Some(out)
    }

    fn keyword(&mut self) -> Option<Ability> {
        self.attempt(|p| {
            let (name, arg) = p.keyword_parts()?;
            Some(Ability::Keyword(Keyword {
                name: name.into(),
                arg,
            }))
        })
    }

    fn keyword_parts(&mut self) -> Option<(&'static str, KeywordArg)> {
        if self.w("enchant") {
            let filter = if self.w("player") {
                return Some(("enchant", KeywordArg::Quality("player".into())));
            } else {
                self.filter()?.0
            };
            return Some(("enchant", KeywordArg::Filter(filter)));
        }
        if self.w("affinity for") {
            return Some(("affinity", KeywordArg::Filter(self.filter()?.0)));
        }
        if self.any(&["protection from", "hexproof from"]) {
            let Some(Tok::Word(q, _)) = self.peek().cloned() else {
                return None;
            };
            let known = nouns::color(&q).is_some()
                || [
                    "everything",
                    "artifacts",
                    "creatures",
                    "instants",
                    "multicolored",
                    "monocolored",
                    "enchantments",
                ]
                .contains(&q.as_str());
            known.then_some(())?;
            let name = if matches!(&self.toks[self.pos - 2].tok, Tok::Word(w, _) if w == "protection")
            {
                "protection"
            } else {
                "hexproof from"
            };
            self.advance(1);
            return Some((name, KeywordArg::Quality(q)));
        }
        for k in COST_KEYWORDS {
            if let Some(c) = self.attempt(|p| {
                p.w(k).then_some(())?;
                if p.w("\u{2014}") {
                    let c = p.costs()?;
                    p.w(".").then_some(c)
                } else {
                    let m = p.mana_cost()?;
                    Some(vec![Cost::Mana(m)])
                }
            }) {
                return Some((k, KeywordArg::Cost(c)));
            }
        }
        for k in NUMBER_KEYWORDS {
            if let Some(n) = self.attempt(|p| {
                p.w(k).then_some(())?;
                p.num()
                    .map(Amount::N)
                    .or_else(|| p.w("x").then_some(Amount::X))
            }) {
                return Some((k, KeywordArg::Number(n)));
            }
        }
        KEYWORDS
            .iter()
            .find(|k| self.w(k))
            .map(|k| (*k, KeywordArg::None))
    }

    /// Abilities after "has" or "gains": keywords and quoted abilities.
    fn granted(&mut self) -> Option<Vec<Ability>> {
        let mut out = vec![self.grant_one()?];
        while let Some(a) = self.attempt(|p| {
            p.any(&[", and", ",", "and"]).then_some(())?;
            p.grant_one()
        }) {
            out.push(a);
        }
        Some(out)
    }

    fn grant_one(&mut self) -> Option<Ability> {
        if let Some(k) = self.keyword() {
            return Some(k);
        }
        self.attempt(|p| {
            p.w("\"").then_some(())?;
            // A quoted ability belongs to a permanent and has its own antecedents.
            let outer = (
                std::mem::take(&mut p.spell),
                p.object.take(),
                p.player.take(),
            );
            let a = p.ability();
            (p.spell, p.object, p.player) = outer;
            let a = a?;
            p.w("\"").then_some(a)
        })
    }

    // --- activated ---

    fn activated(&mut self) -> Option<Ability> {
        let cost = if let Some(l) = self.loyalty() {
            vec![l]
        } else {
            self.costs()?
        };
        self.w(":").then_some(())?;
        let effects = self.effects()?;
        let limits = self.limits();
        self.at_end().then_some(Ability::Activated {
            cost,
            effects,
            limits,
        })
    }

    fn loyalty(&mut self) -> Option<Cost> {
        self.attempt(|p| {
            let sign = if p.w("+") {
                1
            } else if p.w("-") {
                -1
            } else {
                0
            };
            let c = if sign < 0 && p.w("x") {
                Cost::LoyaltyX
            } else {
                let n = p.num()?;
                (sign != 0 || n == 0).then_some(Cost::Loyalty(sign * n))?
            };
            matches!(p.peek(), Some(Tok::Punct(':'))).then_some(c)
        })
    }

    fn limits(&mut self) -> Vec<Limit> {
        let mut out = Vec::new();
        loop {
            if self.w("activate only as a sorcery .") {
                out.push(Limit::SorcerySpeed);
            } else if self.any(&[
                "activate only once each turn .",
                "this ability triggers only once each turn .",
            ]) {
                out.push(Limit::OncePerTurn);
            } else if self.w("activate only during your turn .") {
                out.push(Limit::YourTurn);
            } else {
                return out;
            }
        }
    }

    fn mana_cost(&mut self) -> Option<Vec<String>> {
        let mut out = Vec::new();
        while let Some(Tok::Sym(s)) = self.peek() {
            if matches!(s.as_str(), "T" | "Q" | "E") {
                break;
            }
            out.push(self.sym()?);
        }
        (!out.is_empty()).then_some(out)
    }

    fn costs(&mut self) -> Option<Vec<Cost>> {
        let mut out = vec![self.cost()?];
        while let Some(c) = self.attempt(|p| {
            p.any(&[", and", ",", "and"]).then_some(())?;
            p.cost()
        }) {
            out.push(c);
        }
        Some(out)
    }

    fn cost(&mut self) -> Option<Cost> {
        self.attempt(|p| {
            if let Some(m) = p.mana_cost() {
                return Some(Cost::Mana(m));
            }
            if let Some(s) = p.sym() {
                return match s.as_str() {
                    "T" => Some(Cost::Tap),
                    "Q" => Some(Cost::Untap),
                    _ => None,
                };
            }
            if p.w("pay") {
                if let Some(m) = p.mana_cost() {
                    return Some(Cost::Mana(m));
                }
                let n = p.amount()?;
                return p.w("life").then_some(Cost::PayLife(n));
            }
            if p.w("sacrifice") {
                return p.chosen().map(Cost::Sacrifice);
            }
            if p.w("discard") {
                if p.w("this card") {
                    return Some(Cost::DiscardThis);
                }
                if p.w("your hand") {
                    return Some(Cost::DiscardHand);
                }
                let n = p.amount()?;
                return p.any(&["card", "cards"]).then_some(Cost::Discard(n));
            }
            if p.w("exile") {
                return p.chosen().map(Cost::Exile);
            }
            if p.w("remove") {
                let n = p.amount()?;
                let c = p.counter_name()?;
                p.w("from").then_some(())?;
                return (p.object()? == Object::This).then_some(Cost::RemoveCounters(n, c));
            }
            if p.w("tap") {
                return p.chosen().map(Cost::TapObjects);
            }
            if p.w("return") {
                let o = p.chosen()?;
                return p
                    .any(&["to its owner's hand", "to their owner's hand"])
                    .then_some(Cost::ReturnToHand(o));
            }
            None
        })
    }

    /// The object of a cost: this, or a choice. Costs never target.
    fn chosen(&mut self) -> Option<Object> {
        let o = self.object()?;
        matches!(o, Object::This | Object::ThisIn(_) | Object::Choose(..)).then_some(o)
    }

    // --- triggered ---

    fn triggered(&mut self) -> Option<Ability> {
        let trigger = self.trigger()?;
        let condition = self.attempt(|p| {
            p.w("if").then_some(())?;
            let c = p.condition()?;
            p.w(",").then_some(c)
        });
        let effects = self.effects()?;
        let limits = self.limits();
        self.at_end().then_some(Ability::Triggered {
            trigger,
            condition,
            effects,
            limits,
        })
    }

    fn trigger(&mut self) -> Option<Trigger> {
        if let Some(t) = self.attempt(Self::chapter) {
            return Some(t);
        }
        let t = if self.w("at the beginning of") {
            self.step()?
        } else if self.any(&["when", "whenever"]) {
            self.event()?
        } else {
            return None;
        };
        self.w(",").then_some(t)
    }

    fn chapter(&mut self) -> Option<Trigger> {
        const ROMAN: &[&str] = &["i", "ii", "iii", "iv", "v", "vi"];
        let mut out = Vec::new();
        loop {
            out.push(ROMAN.iter().position(|r| self.w(r))? as u8 + 1);
            if self.w("\u{2014}") {
                return Some(Trigger::Chapter(out));
            }
            self.w(",").then_some(())?;
        }
    }

    fn step(&mut self) -> Option<Trigger> {
        if self.w("combat on your turn") {
            return Some(Trigger::BeginningOf(Step::Combat, Whose::Yours));
        }
        let whose = if self.w("your") {
            Whose::Yours
        } else if self.any(&["each opponent's", "each other player's"]) {
            Whose::EachOpponents
        } else if self.any(&["each player's", "each"]) {
            Whose::Each
        } else {
            return None;
        };
        if whose != Whose::Yours {
            self.player = Some(Player::Triggering);
        }
        let step = if self.w("upkeep") {
            Step::Upkeep
        } else if self.w("draw step") {
            Step::Draw
        } else if self.w("end step") {
            Step::End
        } else if self.w("combat") {
            Step::Combat
        } else {
            return None;
        };
        Some(Trigger::BeginningOf(step, whose))
    }

    fn event(&mut self) -> Option<Trigger> {
        if self.w("you cast this spell") {
            return Some(Trigger::CastThis);
        }
        for (phrase, who) in [
            ("you cast", Player::You),
            ("an opponent casts", Player::EachOpponent),
            ("a player casts", Player::Each),
        ] {
            if self.w(phrase) {
                let another = self.w("another");
                (another || self.any(&["a", "an"])).then_some(())?;
                let (mut f, plural) = self.filter()?;
                (f.kind == Kind::Spell && !plural).then_some(())?;
                f.other |= another;
                self.object = Some(Object::Triggering(f.clone()));
                if who != Player::You {
                    self.player = Some(Player::Triggering);
                }
                return Some(Trigger::Casts(who, f));
            }
        }
        if self.w("you gain life") {
            return Some(Trigger::GainsLife(Player::You));
        }
        if self.w("you draw a card") {
            return Some(Trigger::Draws(Player::You));
        }
        if self.w("an opponent draws a card") {
            self.player = Some(Player::Triggering);
            return Some(Trigger::Draws(Player::EachOpponent));
        }
        if self.w("you attack") {
            return Some(Trigger::YouAttack);
        }
        let (subject, batched) = self.trigger_subject()?;
        self.object = (!batched).then(|| subject.clone());
        let mut events = vec![self.object_event()?];
        if self.w("or") {
            events.push(self.object_event()?);
        }
        Some(Trigger::Object {
            subject,
            events,
            batched,
        })
    }

    fn trigger_subject(&mut self) -> Option<(Object, bool)> {
        if self.w("one or more") {
            let (f, plural) = self.filter()?;
            return plural.then_some((Object::Triggering(f), true));
        }
        if let Some(f) = self.attempt(|p| {
            let another = p.w("another");
            (another || p.any(&["a", "an"])).then_some(())?;
            let (mut f, plural) = p.filter()?;
            f.other |= another;
            (!plural).then_some(f)
        }) {
            return Some((Object::Triggering(f), false));
        }
        let o = self.object()?;
        matches!(o, Object::This | Object::Enchanted | Object::Equipped).then_some(())?;
        if o == Object::This && self.w("or another") {
            let (mut f, plural) = self.filter()?;
            f.other = true;
            return (!plural).then_some((Object::ThisOrTriggering(f), false));
        }
        Some((o, false))
    }

    fn object_event(&mut self) -> Option<ObjectEvent> {
        use ObjectEvent::*;
        for (phrases, event) in [
            (
                &[
                    "enters under your control",
                    "enters the battlefield",
                    "enters",
                    "enter",
                ][..],
                Enters,
            ),
            (
                &[
                    "dies",
                    "die",
                    "is put into a graveyard from the battlefield",
                ],
                Dies,
            ),
            (&["leaves the battlefield", "leave the battlefield"], Leaves),
            (&["attacks", "attack"], Attacks),
            (&["blocks", "block"], Blocks),
            (&["becomes blocked"], BecomesBlocked),
            (&["becomes tapped"], BecomesTapped),
            (&["becomes untapped"], BecomesUntapped),
            (&["becomes the target of a spell or ability"], BecomesTarget),
            (&["is turned face up"], TurnedFaceUp),
            (&["is dealt damage"], DealtDamage),
        ] {
            if self.any(phrases) {
                return Some(event);
            }
        }
        self.any(&["deals", "deal"]).then_some(())?;
        let combat = self.w("combat");
        self.w("damage").then_some(())?;
        if self.any(&["to a player", "to an opponent"]) {
            let opponent =
                matches!(&self.toks[self.pos - 1].tok, Tok::Word(w, _) if w == "opponent");
            self.player = Some(Player::Triggering);
            return Some(DealsDamageToPlayer { combat, opponent });
        }
        Some(DealsDamage { combat })
    }

    // --- conditions ---

    fn condition(&mut self) -> Option<Condition> {
        self.attempt(|p| {
            if p.any(&["it was kicked", "this spell was kicked"]) {
                return Some(Condition::Kicked);
            }
            if p.w("it's your turn") {
                return Some(Condition::YourTurn);
            }
            if p.w("you have no cards in hand") {
                return Some(Condition::HandEmpty);
            }
            if p.w("you have") {
                let n = p.num()?;
                if p.w("or more life") {
                    return Some(Condition::LifeAtLeast(n));
                }
                return p.w("or less life").then_some(Condition::LifeAtMost(n));
            }
            if p.w("there are") {
                let Amount::N(n) = p.amount()? else {
                    return None;
                };
                return p
                    .w("or more cards in your graveyard")
                    .then_some(Condition::GraveyardAtLeast(n));
            }
            if p.w("you control") {
                if p.w("no") {
                    return Some(Condition::ControlsNone(p.filter()?.0));
                }
                let another = p.w("another");
                let n = if another { Amount::N(1) } else { p.amount()? };
                let more = p.w("or more");
                let (mut f, plural) = p.filter()?;
                f.other |= another;
                (more == plural).then_some(())?;
                f.controller.is_none().then_some(())?;
                f.controller = Some(Controller::You);
                return Some(Condition::Controls(n, f));
            }
            let o = p.object()?;
            (o == Object::This).then_some(())?;
            p.w("is").then_some(())?;
            for (word, q) in [
                ("tapped", Quality::Tapped),
                ("untapped", Quality::Untapped),
                ("attacking", Quality::Attacking),
                ("blocking", Quality::Blocking),
            ] {
                if p.w(word) {
                    return Some(Condition::ThisIs(q));
                }
            }
            None
        })
    }

    // --- statics ---

    fn static_ability(&mut self) -> Option<Ability> {
        let mut condition = self.attempt(|p| {
            if p.w("during your turn ,") {
                return Some(Condition::YourTurn);
            }
            p.w("as long as").then_some(())?;
            let c = p.condition()?;
            p.w(",").then_some(c)
        });
        let effects = self.static_sentence()?;
        if condition.is_none() && self.w("as long as") {
            condition = Some(self.condition()?);
        }
        self.stop()
            .then_some(Ability::Static { condition, effects })
    }

    fn static_sentence(&mut self) -> Option<Vec<Static>> {
        if self.w("you have no maximum hand size") {
            return Some(vec![Static::NoMaximumHandSize]);
        }
        if self.w("you may play an additional land on each of your turns") {
            return Some(vec![Static::ExtraLandPerTurn]);
        }
        if self.w("you control enchanted") {
            nouns::permanent_noun(self)?;
            return Some(vec![Static::YouControl(Object::Enchanted)]);
        }
        if let Some(s) = self.attempt(|p| {
            let (f, plural) = p.filter()?;
            (plural && f.kind == Kind::Spell && f.controller.is_none()).then_some(())?;
            p.w("you cast cost").then_some(())?;
            let n: i32 = p.sym()?.parse().ok()?;
            if p.w("less to cast") {
                Some(Static::CostChange(f, n))
            } else {
                p.w("more to cast").then_some(Static::CostChange(f, -n))
            }
        }) {
            return Some(vec![s]);
        }
        let subject = self.object()?;
        let allowed = match subject {
            Object::This => true,
            Object::Enchanted | Object::Equipped | Object::All(_) => !self.spell,
            _ => false,
        };
        allowed.then_some(())?;
        let mut out = vec![self.static_part(&subject)?];
        while let Some(s) = self.attempt(|p| {
            p.any(&[", and", ",", "and"]).then_some(())?;
            p.static_part(&subject)
        }) {
            out.push(s);
        }
        Some(out)
    }

    fn static_part(&mut self, o: &Object) -> Option<Static> {
        let o = o.clone();
        self.attempt(|p| {
            if p.any(&["gets", "get"]) {
                return Some(Static::Pump(o, p.pt()?));
            }
            if p.any(&["has", "have"]) {
                return Some(Static::Grant(o, p.granted()?));
            }
            if p.any(&["attacks each combat if able", "attack each combat if able"]) {
                return Some(Static::MustAttack(o));
            }
            if p.w("can block only") {
                let (f, plural) = p.filter()?;
                return plural.then_some(Static::BlocksOnly(o, f));
            }
            if p.any(&[
                "doesn't untap during its controller's untap step",
                "doesn't untap during your untap step",
                "don't untap during their controllers' untap steps",
            ]) {
                return Some(Static::DoesntUntap(o));
            }
            if p.any(&["enters", "enter"]) {
                if p.w("tapped") {
                    return Some(Static::EntersTapped(o));
                }
                p.w("with").then_some(())?;
                let n = p.amount()?;
                let c = p.counter_name()?;
                return p.w("on it").then_some(Static::EntersWithCounters(o, n, c));
            }
            p.w("can't").then_some(())?;
            p.cant(o)
        })
    }

    /// What follows "can't".
    fn cant(&mut self, o: Object) -> Option<Static> {
        if self.w("be countered") {
            return Some(Static::CantBeCountered(o));
        }
        if self.w("be blocked") {
            let by = if self.w("by") {
                let (f, plural) = self.filter()?;
                Some(plural.then_some(f)?)
            } else {
                None
            };
            return Some(Static::CantBeBlocked(o, by));
        }
        if self.w("block") {
            return Some(Static::CantBlock(o));
        }
        if self.w("attack or block") {
            return Some(Static::CantAttackOrBlock(o));
        }
        if self.w("attack") {
            return Some(Static::CantAttack(o));
        }
        None
    }

    fn pt(&mut self) -> Option<Pt> {
        let Some(Tok::Pt(power, toughness)) = self.peek().cloned() else {
            return None;
        };
        self.advance(1);
        Some(Pt { power, toughness })
    }

    /// "+1/+1 counter", "charge counters"...
    fn counter_name(&mut self) -> Option<String> {
        let name = match self.peek().cloned()? {
            Tok::Pt(Signed::N(p), Signed::N(t)) => format!("{p:+}/{t:+}"),
            Tok::Word(w, false) => w,
            _ => return None,
        };
        self.advance(1);
        self.any(&["counter", "counters"]).then_some(name)
    }
}
