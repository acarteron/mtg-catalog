//! Noun phrases: filters, objects and players.

use super::P;
use crate::ir::*;
use crate::lexer::Tok;

pub(super) fn color(word: &str) -> Option<char> {
    Some(match word {
        "white" => 'W',
        "blue" => 'U',
        "black" => 'B',
        "red" => 'R',
        "green" => 'G',
        _ => return None,
    })
}

fn card_type(word: &str) -> Option<(CardType, bool)> {
    use CardType::*;
    Some(match word {
        "artifact" => (Artifact, false),
        "artifacts" => (Artifact, true),
        "battle" => (Battle, false),
        "battles" => (Battle, true),
        "creature" => (Creature, false),
        "creatures" => (Creature, true),
        "enchantment" => (Enchantment, false),
        "enchantments" => (Enchantment, true),
        "instant" => (Instant, false),
        "instants" => (Instant, true),
        "land" => (Land, false),
        "lands" => (Land, true),
        "planeswalker" => (Planeswalker, false),
        "planeswalkers" => (Planeswalker, true),
        "sorcery" => (Sorcery, false),
        "sorceries" => (Sorcery, true),
        _ => return None,
    })
}

/// The noun after "this", "enchanted", "that".
pub(super) fn permanent_noun(p: &mut P) -> Option<()> {
    p.any(&[
        "creature",
        "land",
        "artifact",
        "enchantment",
        "aura",
        "equipment",
        "vehicle",
        "permanent",
        "planeswalker",
        "saga",
        "token",
        "class",
        "case",
        "siege",
        "battle",
        "fortification",
        "spacecraft",
        "room",
        "forest",
        "island",
        "swamp",
        "mountain",
        "plains",
    ])
    .then_some(())
}

struct Noun {
    qualities: Vec<Quality>,
    kind: Kind,
    plural: bool,
}

impl P<'_> {
    /// A description of objects, and whether its noun was plural.
    pub(super) fn filter(&mut self) -> Option<(Filter, bool)> {
        self.attempt(|p| {
            let mut f = Filter::default();
            // Adjectives that would be ambiguous before "artifact or creature".
            let mut narrow = false;
            loop {
                if p.w("other") {
                    f.other = true;
                } else if let Some((q, n)) = p.adjective() {
                    f.qualities.push(q);
                    narrow |= n;
                } else {
                    break;
                }
            }
            let mut nouns = vec![p.noun()?];
            // "A or B", "A, B, or C". Without the final conjunction the comma was not a list.
            if let Some(more) = p.attempt(|p| {
                let mut more = Vec::new();
                while let Some(n) = p.attempt(|p| {
                    p.w(",").then_some(())?;
                    p.noun()
                }) {
                    more.push(n);
                }
                if !more.is_empty() {
                    p.w(",").then_some(())?;
                }
                let and = !p.w("or");
                (!and || p.w("and")).then_some(())?;
                let last = p.noun()?;
                // "a creature and land" would be two objects, not one of two kinds.
                (!and || last.plural).then_some(())?;
                more.push(last);
                Some(more)
            }) {
                nouns.extend(more);
            }
            let last = nouns.last()?;
            f.kind = last.kind;
            let plural = last.plural;
            if nouns.len() == 1 {
                f.qualities.append(&mut nouns.remove(0).qualities);
            } else {
                (!narrow).then_some(())?;
                let n = nouns.len();
                let mut alternatives = Vec::new();
                for (i, noun) in nouns.into_iter().enumerate() {
                    // Exactly one quality each, and only the last one names the kind.
                    let [q] = <[Quality; 1]>::try_from(noun.qualities).ok()?;
                    (i + 1 == n
                        || (noun.kind == Kind::Permanent && noun.plural == plural)
                        || (noun.kind == Kind::Permanent
                            && f.kind != Kind::Permanent
                            && !noun.plural))
                        .then_some(())?;
                    alternatives.push(q);
                }
                f.qualities.push(Quality::AnyOf(alternatives));
            }
            while p.modifier(&mut f) {}
            Some((f, plural))
        })
    }

    /// An adjective, and whether it narrows only the noun next to it.
    fn adjective(&mut self) -> Option<(Quality, bool)> {
        if self.w("attacking or blocking") {
            return Some((
                Quality::AnyOf(vec![Quality::Attacking, Quality::Blocking]),
                false,
            ));
        }
        for (word, q) in [
            ("tapped", Quality::Tapped),
            ("untapped", Quality::Untapped),
            ("attacking", Quality::Attacking),
            ("blocking", Quality::Blocking),
            ("nontoken", Quality::Not(Box::new(Quality::Token))),
        ] {
            if self.w(word) {
                return Some((q, false));
            }
        }
        for (word, q) in [
            ("colorless", Quality::Colorless),
            ("multicolored", Quality::Multicolored),
        ] {
            if self.w(word) {
                return Some((q, true));
            }
        }
        for word in ["legendary", "basic", "snow"] {
            if self.w(word) {
                return Some((Quality::Supertype(word.into()), true));
            }
        }
        let Some(Tok::Word(word, _)) = self.peek().cloned() else {
            return None;
        };
        if let Some(c) = color(&word) {
            self.advance(1);
            let other = self.attempt(|p| {
                p.w("or").then_some(())?;
                let Some(Tok::Word(w, _)) = p.peek().cloned() else {
                    return None;
                };
                let c = color(&w)?;
                p.advance(1);
                Some(c)
            });
            let q = match other {
                Some(d) => Quality::AnyOf(vec![Quality::Color(c), Quality::Color(d)]),
                None => Quality::Color(c),
            };
            return Some((q, true));
        }
        let negated = word.strip_prefix("non")?.trim_start_matches('-');
        let q = if let Some(c) = color(negated) {
            Quality::Color(c)
        } else if let Some((t, false)) = card_type(negated) {
            Quality::Type(t)
        } else if ["legendary", "basic", "snow"].contains(&negated) {
            Quality::Supertype(negated.into())
        } else if let Some((s, false)) = self.lexicon.subtype(negated) {
            Quality::Subtype(s)
        } else {
            return None;
        };
        self.advance(1);
        Some((Quality::Not(Box::new(q)), true))
    }

    /// "Goblin", "artifact creature", "creature card", "permanent", "spells"...
    fn noun(&mut self) -> Option<Noun> {
        let mut n = Noun {
            qualities: Vec::new(),
            kind: Kind::Permanent,
            plural: false,
        };
        let mut found = false;
        while let Some(Tok::Word(word, cap)) = self.peek().cloned() {
            // A plural closes the noun: nothing follows "creatures".
            if n.plural {
                break;
            }
            if let Some((t, plural)) = card_type(&word) {
                n.qualities.push(Quality::Type(t));
                n.plural = plural;
            } else if let Some((s, plural)) = cap.then(|| self.lexicon.subtype(&word)).flatten() {
                n.qualities.push(Quality::Subtype(s));
                n.plural = plural;
            } else {
                let (kind, token) = match word.trim_end_matches('s') {
                    "permanent" => (Kind::Permanent, false),
                    "token" => (Kind::Permanent, true),
                    "spell" => (Kind::Spell, false),
                    "card" => (Kind::Card, false),
                    _ => break,
                };
                n.plural = word.ends_with('s');
                self.advance(1);
                if token {
                    n.qualities.push(Quality::Token);
                }
                // "permanent card", "permanent spell": which types those are is not modelled yet.
                if matches!(self.peek(), Some(Tok::Word(w, _)) if matches!(w.as_str(), "card" | "cards" | "spell" | "spells"))
                {
                    return None;
                }
                n.kind = kind;
                return Some(n);
            }
            found = true;
            self.advance(1);
        }
        found.then_some(n)
    }

    fn modifier(&mut self, f: &mut Filter) -> bool {
        if f.controller.is_none() {
            for (phrases, c) in [
                (&["you control"][..], Controller::You),
                (&["you don't control"], Controller::NotYou),
                (
                    &["an opponent controls", "your opponents control"],
                    Controller::Opponent,
                ),
            ] {
                if self.any(phrases) {
                    f.controller = Some(c);
                    return true;
                }
            }
        }
        if f.kind == Kind::Card && f.zone.is_none() {
            for (phrases, z) in [
                (
                    &["from your graveyard", "in your graveyard"][..],
                    Zone::YourGraveyard,
                ),
                (&["from a graveyard", "in a graveyard"], Zone::AnyGraveyard),
                (&["from your hand", "in your hand"], Zone::YourHand),
            ] {
                if self.any(phrases) {
                    f.zone = Some(z);
                    return true;
                }
            }
        }
        match self.attempt(Self::with) {
            Some(q) => {
                f.qualities.push(q);
                true
            }
            None => false,
        }
    }

    fn with(&mut self) -> Option<Quality> {
        let without = self.w("without");
        (without || self.w("with")).then_some(())?;
        for (word, make) in [
            ("power", Quality::Power as fn(Cmp, i32) -> Quality),
            ("toughness", Quality::Toughness),
            ("mana value", Quality::ManaValue),
        ] {
            if !without && self.w(word) {
                let n = self.num()?;
                let cmp = if self.w("or less") {
                    Cmp::AtMost
                } else if self.w("or greater") {
                    Cmp::AtLeast
                } else {
                    Cmp::Exactly
                };
                return Some(make(cmp, n));
            }
        }
        if let Some(q) = self.attempt(|p| {
            p.amount().filter(|a| *a == Amount::N(1))?;
            let c = p.counter_name()?;
            p.any(&["on it", "on them"]).then_some(Quality::Counter(c))
        }) {
            return Some(if without {
                Quality::Not(Box::new(q))
            } else {
                q
            });
        }
        let k = super::KEYWORDS.iter().find(|k| self.w(k))?;
        let q = Quality::Keyword(k.to_string());
        Some(if without {
            Quality::Not(Box::new(q))
        } else {
            q
        })
    }

    /// An object phrase. It becomes the antecedent of a later "it".
    pub(super) fn object(&mut self) -> Option<Object> {
        let o = self.attempt(Self::object_phrase)?;
        if !matches!(o, Object::Same(_)) {
            self.object = Some(o.clone());
        }
        Some(o)
    }

    fn object_phrase(&mut self) -> Option<Object> {
        if self.w("~") {
            return Some(Object::This);
        }
        if self.w("this card") {
            if self.w("from your graveyard") {
                return Some(Object::ThisIn(Zone::YourGraveyard));
            }
            return self
                .w("from your hand")
                .then_some(Object::ThisIn(Zone::YourHand));
        }
        if self.w("this") {
            if !self.w("spell") {
                permanent_noun(self)?;
            }
            return Some(Object::This);
        }
        if self.w("it") {
            return same(self.object.as_ref()?);
        }
        if self.w("that") {
            // "that creature" is never the source itself.
            if !self.any(&["spell", "card"]) {
                permanent_noun(self)?;
            }
            return match self.object.as_ref()? {
                Object::This | Object::ThisIn(_) | Object::ThisOrTriggering(_) => None,
                o => same(o),
            };
        }
        if self.w("enchanted") {
            permanent_noun(self)?;
            return Some(Object::Enchanted);
        }
        if self.any(&["equipped creature"]) {
            return Some(Object::Equipped);
        }
        if self.w("any target") {
            return Some(Object::AnyTarget);
        }
        if let Some(t) = self.attempt(Self::target) {
            return Some(t);
        }
        if self.w("each") {
            let (f, plural) = self.filter()?;
            return (!plural).then_some(Object::All(f));
        }
        if self.w("all") {
            let (f, plural) = self.filter()?;
            return plural.then_some(Object::All(f));
        }
        if let Some(f) = self.attempt(|p| {
            let (f, plural) = p.filter()?;
            plural.then_some(f)
        }) {
            return Some(Object::All(f));
        }
        let another = self.w("another");
        let n = if another {
            Amount::N(1)
        } else {
            self.amount()?
        };
        let other = another || self.w("other");
        let (mut f, plural) = self.filter()?;
        f.other |= other;
        (plural == (n != Amount::N(1))).then_some(Object::Choose(n, f))
    }

    fn target(&mut self) -> Option<Object> {
        let each = self.w("each of");
        let up_to = self.w("up to");
        let another = !up_to && self.w("another");
        let n = if another {
            Amount::N(1)
        } else {
            self.amount().unwrap_or(Amount::N(1))
        };
        let other = another || self.w("other");
        self.w("target").then_some(())?;
        let (mut f, plural) = self.filter()?;
        f.other |= other;
        (plural == (n != Amount::N(1)) && (!each || plural)).then_some(())?;
        // A card is always somewhere, and a spell is on the stack.
        (f.kind != Kind::Card || f.zone.is_some()).then_some(())?;
        let min = if up_to { Amount::N(0) } else { n.clone() };
        Some(Object::Target {
            min,
            max: n,
            filter: f,
        })
    }

    /// A player phrase. It becomes the antecedent of "that player".
    pub(super) fn player(&mut self) -> Option<Player> {
        for (phrases, who) in [
            (&["you"][..], Player::You),
            (&["target player"], Player::Target),
            (&["target opponent"], Player::TargetOpponent),
            (&["each player"], Player::Each),
            (&["each opponent"], Player::EachOpponent),
            (&["each other player"], Player::EachOther),
            (&["defending player"], Player::Defending),
        ] {
            if self.any(phrases) {
                self.player = Some(who.clone());
                return Some(who);
            }
        }
        if self.w("that player") {
            return self.same_player();
        }
        if self.any(&[
            "its controller",
            "that creature's controller",
            "that spell's controller",
        ]) {
            let who = Player::ControllerOf(Box::new(same(self.object.as_ref()?)?));
            self.player = Some(who.clone());
            return Some(who);
        }
        None
    }

    pub(super) fn same_player(&self) -> Option<Player> {
        match self.player.as_ref()? {
            Player::You => None,
            p => Some(Player::Same(Box::new(p.clone()))),
        }
    }
}

/// A reference back. A set of objects is not an "it".
fn same(o: &Object) -> Option<Object> {
    match o {
        Object::This | Object::Enchanted | Object::Equipped => Some(o.clone()),
        Object::All(_) | Object::AnyTarget | Object::Player(_) => None,
        Object::Target { max, .. } | Object::Choose(max, _) if *max != Amount::N(1) => None,
        _ => Some(Object::Same(Box::new(o.clone()))),
    }
}
