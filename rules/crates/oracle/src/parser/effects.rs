//! Instructions: what happens when a spell or ability resolves.

use super::P;
use super::nouns::color;
use crate::ir::*;
use crate::lexer::{BULLET, Tok};

const PREDEFINED_TOKENS: &[&str] = &[
    "treasure",
    "food",
    "clue",
    "blood",
    "map",
    "gold",
    "powerstone",
    "junk",
];

impl P<'_> {
    /// Sentences, up to the end of the ability or to its activation limits.
    pub(super) fn effects(&mut self) -> Option<Vec<Effect>> {
        let mut out: Vec<Effect> = Vec::new();
        loop {
            if self.any(&["it can't be regenerated .", "they can't be regenerated ."]) {
                let Some(Effect::Destroy { regenerate, .. }) = out.last_mut() else {
                    return None;
                };
                *regenerate = false;
            } else if self.w("if you do ,") {
                matches!(out.last(), Some(Effect::May(_))).then_some(())?;
                let then = self.sentence()?;
                out.push(Effect::If(Condition::Did, then));
            } else {
                out.extend(self.sentence()?);
            }
            let stop = match self.peek() {
                None | Some(Tok::Punct('"' | BULLET)) => true,
                Some(Tok::Word(w, _)) if w == "activate" => true,
                Some(Tok::Word(..)) => self.starts("this ability triggers only"),
                _ => false,
            };
            if stop {
                return Some(out);
            }
        }
    }

    fn starts(&mut self, phrase: &str) -> bool {
        let (pos, far) = (self.pos, self.far);
        let ok = self.w(phrase);
        (self.pos, self.far) = (pos, far);
        ok
    }

    fn sentence(&mut self) -> Option<Vec<Effect>> {
        if let Some(m) = self.attempt(Self::modal) {
            return Some(vec![m]);
        }
        if self.w("if") {
            let c = self.condition()?;
            self.w(",").then_some(())?;
            return Some(vec![Effect::If(c, self.sentence()?)]);
        }
        if self.w("you may") {
            let inner = self.clauses()?;
            return self.stop().then_some(vec![Effect::May(inner)]);
        }
        if self.w("until end of turn ,") {
            let subject = self.object()?;
            let e = self.continuous(&subject, true)?;
            return self.stop().then_some(e);
        }
        let inner = self.clauses()?;
        if self.w("at the beginning of the next turn's upkeep") {
            // With several clauses, which ones are delayed is ambiguous.
            (inner.len() == 1).then_some(())?;
            return self.stop().then_some(vec![Effect::AtNextUpkeep(inner)]);
        }
        self.stop().then_some(inner)
    }

    fn modal(&mut self) -> Option<Effect> {
        let (min, max) = if self.w("choose one or both") {
            (1, 2)
        } else if self.w("choose one or more") {
            (1, usize::MAX)
        } else if self.w("choose one") {
            (1, 1)
        } else if self.w("choose two") {
            (2, 2)
        } else if self.w("choose up to one") {
            (0, 1)
        } else {
            return None;
        };
        self.w("\u{2014}").then_some(())?;
        let mut modes = Vec::new();
        let outer = (self.object.clone(), self.player.clone());
        while self.w("\u{2022}") {
            (self.object, self.player) = outer.clone();
            modes.push(self.effects()?);
        }
        (modes.len() >= 2).then(|| Effect::Modal {
            min,
            max: max.min(modes.len()),
            modes,
        })
    }

    fn clauses(&mut self) -> Option<Vec<Effect>> {
        let mut out = self.clause()?;
        while let Some(more) = self.attempt(|p| {
            p.any(&[", then", ", and", "and", "then", ","])
                .then_some(())?;
            p.clause()
        }) {
            out.extend(more);
        }
        Some(out)
    }

    fn clause(&mut self) -> Option<Vec<Effect>> {
        if let Some(e) = self.attempt(|p| {
            let who = p.player()?;
            p.player_action(Some(who))
        }) {
            return Some(vec![e]);
        }
        if let Some(e) = self.attempt(|p| {
            let subject = p.object()?;
            p.object_action(subject)
        }) {
            return Some(e);
        }
        if let Some(e) = self.attempt(|p| p.player_action(None)) {
            return Some(vec![e]);
        }
        let e = self.attempt(Self::imperative)?;
        if self.w("unless you pay") {
            let c = self.mana_cost()?;
            return Some(vec![Effect::UnlessPays(
                Player::You,
                vec![Cost::Mana(c)],
                Box::new(e),
            )]);
        }
        Some(vec![e])
    }

    /// Verbs a player does. Agreement decides who: "draw" is you, "draws" is the player named before.
    fn player_action(&mut self, subject: Option<Player>) -> Option<Effect> {
        let Some(Tok::Word(word, _)) = self.peek().cloned() else {
            return None;
        };
        const VERBS: &[&str] = &[
            "draw",
            "discard",
            "gain",
            "lose",
            "mill",
            "scry",
            "surveil",
            "create",
            "sacrifice",
            "add",
            "pay",
            "become",
            "get",
            "take",
        ];
        let (verb, third) = VERBS.iter().find_map(|v| {
            if word == *v {
                Some((*v, false))
            } else {
                (word.strip_suffix('s') == Some(v)).then_some((*v, true))
            }
        })?;
        let who = match subject {
            Some(s) => {
                ((s != Player::You) == third).then_some(())?;
                s
            }
            None if third => self.same_player()?,
            None => Player::You,
        };
        self.advance(1);
        // These bring in cards or tokens: a later "it" would mean them, and they are not tracked.
        if matches!(verb, "draw" | "discard" | "mill" | "create") {
            self.object = None;
        }
        let cards = |p: &mut Self| p.any(&["card", "cards"]).then_some(());
        match verb {
            "draw" => {
                let n = self.amount()?;
                cards(self)?;
                Some(Effect::Draw(who, n))
            }
            "discard" => {
                if self.w(if third { "their hand" } else { "your hand" }) {
                    return Some(Effect::DiscardHand(who));
                }
                let amount = self.amount()?;
                cards(self)?;
                let random = self.w("at random");
                Some(Effect::Discard {
                    who,
                    amount,
                    random,
                })
            }
            "gain" => {
                if !third && self.w("control of") {
                    let what = self.object()?;
                    let duration = self.w("until end of turn").then_some(Duration::EndOfTurn);
                    return Some(Effect::GainControl { what, duration });
                }
                let n = self.amount()?;
                self.w("life").then_some(Effect::GainLife(who, n))
            }
            "lose" => {
                let n = self.amount()?;
                self.w("life").then_some(Effect::LoseLife(who, n))
            }
            "mill" => {
                let n = self.amount()?;
                cards(self)?;
                Some(Effect::Mill(who, n))
            }
            "scry" if who == Player::You => Some(Effect::Scry(self.amount()?)),
            "surveil" if who == Player::You => Some(Effect::Surveil(self.amount()?)),
            "create" => self.create(who),
            "sacrifice" => {
                let o = self.object()?;
                self.any(&["of their choice"]);
                matches!(o, Object::This | Object::Choose(..) | Object::Same(_)).then_some(())?;
                Some(Effect::Sacrifice(who, o))
            }
            "add" => Some(Effect::AddMana(who, self.mana()?)),
            "pay" if who == Player::You => {
                if let Some(m) = self.mana_cost() {
                    return Some(Effect::Pay(vec![Cost::Mana(m)]));
                }
                let n = self.amount()?;
                self.w("life")
                    .then_some(Effect::Pay(vec![Cost::PayLife(n)]))
            }
            "become" if who == Player::You => self
                .w("the monarch")
                .then(|| Effect::Action("become the monarch".into(), None)),
            "get" if who == Player::You => {
                let mut n = 0;
                while self.peek() == Some(&Tok::Sym("E".into())) {
                    self.advance(1);
                    n += 1;
                }
                (n > 0).then(|| Effect::Action("get energy".into(), Some(Amount::N(n))))
            }
            "take" if who == Player::You => {
                if self.w("the initiative") {
                    return Some(Effect::Action("take the initiative".into(), None));
                }
                self.w("an extra turn after this one")
                    .then_some(Effect::ExtraTurn)
            }
            _ => None,
        }
    }

    fn mana(&mut self) -> Option<Mana> {
        if let Some(first) = self.mana_cost() {
            let mut out = vec![first];
            while let Some(m) = self.attempt(|p| {
                p.any(&[", or", "or", ","]).then_some(())?;
                p.mana_cost()
            }) {
                out.push(m);
            }
            return Some(Mana::OneOf(out));
        }
        let n = self.amount()?;
        if self.w("mana of any color in your commander's color identity") {
            return (n == Amount::N(1)).then_some(Mana::CommanderIdentity);
        }
        if self.any(&["mana of any color", "mana in any combination of colors"]) {
            return Some(Mana::AnyColor(n));
        }
        self.w("mana of any one color")
            .then_some(Mana::AnyOneColor(n))
    }

    fn create(&mut self, who: Player) -> Option<Effect> {
        let amount = self.amount()?;
        let tapped = self.w("tapped");
        let plural = amount != Amount::N(1);
        let noun = if plural { "tokens" } else { "token" };
        if let Some(name) = PREDEFINED_TOKENS.iter().find(|t| self.w(t)) {
            self.w(noun).then_some(())?;
            let token = Token {
                name: Some(name.to_string()),
                stats: None,
                qualities: vec![],
                abilities: vec![],
            };
            return Some(Effect::CreateToken {
                who,
                amount,
                tapped,
                token,
            });
        }
        let Some(Tok::Stat(p, t)) = self.peek().cloned() else {
            return None;
        };
        self.advance(1);
        let mut qualities = Vec::new();
        while !self.w(noun) {
            let Some(Tok::Word(w, cap)) = self.peek().cloned() else {
                return None;
            };
            let q = if let Some(c) = color(&w) {
                Quality::Color(c)
            } else if w == "colorless" {
                Quality::Colorless
            } else if w == "and" {
                // "white and blue"
                matches!(qualities.last(), Some(Quality::Color(_))).then_some(())?;
                self.advance(1);
                continue;
            } else if w == "creature" {
                Quality::Type(CardType::Creature)
            } else if w == "artifact" {
                Quality::Type(CardType::Artifact)
            } else if w == "enchantment" {
                Quality::Type(CardType::Enchantment)
            } else {
                Quality::Subtype(cap.then(|| self.lexicon.subtype(&w)).flatten()?.0)
            };
            self.advance(1);
            qualities.push(q);
        }
        let abilities = if self.w("with") {
            self.granted()?
        } else {
            vec![]
        };
        let token = Token {
            name: None,
            stats: Some((p, t)),
            qualities,
            abilities,
        };
        Some(Effect::CreateToken {
            who,
            amount,
            tapped,
            token,
        })
    }

    /// Verbs an object does.
    fn object_action(&mut self, subject: Object) -> Option<Vec<Effect>> {
        if self.any(&["deals", "deal"]) {
            return self.damage(subject);
        }
        if self.any(&["fights", "fight"]) {
            let other = self.object()?;
            return Some(vec![Effect::Fight(subject, other)]);
        }
        if self.any(&[
            "doesn't untap during its controller's next untap step",
            "don't untap during their controller's next untap step",
        ]) {
            return Some(vec![Effect::SkipNextUntap(subject)]);
        }
        self.continuous(&subject, false)
    }

    fn damage(&mut self, source: Object) -> Option<Vec<Effect>> {
        let amount = self.amount()?;
        self.w("damage to").then_some(())?;
        let mut to = vec![self.recipient()?];
        while let Some(o) = self.attempt(|p| {
            p.w("and").then_some(())?;
            // "and you gain 3 life" is another clause, not a recipient.
            let o = p.recipient()?;
            matches!(p.peek(), Some(Tok::Punct('.' | ','))).then_some(o)
        }) {
            to.push(o);
        }
        Some(
            to.into_iter()
                .enumerate()
                .map(|(i, to)| Effect::Damage {
                    source: if i == 0 {
                        source.clone()
                    } else {
                        again(&source)
                    },
                    amount: amount.clone(),
                    to,
                })
                .collect(),
        )
    }

    fn recipient(&mut self) -> Option<Object> {
        if let Some(p) = self.attempt(|p| {
            let who = p.player()?;
            // "target player or planeswalker" is one target among two kinds: not modelled yet.
            (!p.starts("or planeswalker")).then_some(who)
        }) {
            return Some(Object::Player(p));
        }
        // The target of the damage must not replace the source as the antecedent of "it" when it is
        // "any target", which may be a player.
        let before = self.object.clone();
        let o = self.object()?;
        if o == Object::AnyTarget {
            self.object = before;
        }
        Some(o)
    }

    /// "gets +1/+1 and gains flying until end of turn". `dated`: the duration was given before.
    fn continuous(&mut self, subject: &Object, dated: bool) -> Option<Vec<Effect>> {
        let mut parts = vec![self.continuous_part(subject)?];
        let subject = again(subject);
        while let Some(s) = self.attempt(|p| {
            p.any(&[", and", ",", "and"]).then_some(())?;
            p.continuous_part(&subject)
        }) {
            parts.push(s);
        }
        let duration = if dated || self.any(&["until end of turn", "this turn"]) {
            Duration::EndOfTurn
        } else {
            self.w("until your next turn")
                .then_some(Duration::YourNextTurn)?
        };
        Some(
            parts
                .into_iter()
                .map(|effect| Effect::Continuous { effect, duration })
                .collect(),
        )
    }

    fn continuous_part(&mut self, subject: &Object) -> Option<Static> {
        let o = subject.clone();
        self.attempt(|p| {
            if p.any(&["gets", "get"]) {
                return Some(Static::Pump(o, p.pt()?));
            }
            if p.any(&["gains", "gain"]) {
                return Some(Static::Grant(o, p.granted()?));
            }
            p.w("can't").then_some(())?;
            p.cant(o)
        })
    }

    /// Orders given to you about objects.
    fn imperative(&mut self) -> Option<Effect> {
        if self.w("destroy") {
            return Some(Effect::Destroy {
                what: self.object()?,
                regenerate: true,
            });
        }
        if self.w("exile") {
            return Some(Effect::Exile(self.object()?));
        }
        if self.w("tap") {
            return Some(Effect::Tap(self.object()?));
        }
        if self.w("untap") {
            return Some(Effect::Untap(self.object()?));
        }
        if self.w("regenerate") {
            return Some(Effect::Regenerate(self.object()?));
        }
        if self.w("transform") {
            return (self.object()? == Object::This).then_some(Effect::Transform(Object::This));
        }
        if self.w("attach") {
            (self.object()? == Object::This && self.w("to")).then_some(())?;
            return Some(Effect::Attach(self.object()?));
        }
        if self.w("counter") {
            let what = self.object()?;
            matches!(&what, Object::Target { filter, .. } if filter.kind == Kind::Spell)
                .then_some(())?;
            let e = Effect::CounterSpell(what);
            if self.w("unless its controller pays") {
                let c = self.mana_cost()?;
                let who =
                    Player::ControllerOf(Box::new(Object::Same(Box::new(self.object.clone()?))));
                return Some(Effect::UnlessPays(who, vec![Cost::Mana(c)], Box::new(e)));
            }
            return Some(e);
        }
        if self.w("put") {
            let amount = self.amount()?;
            let counter = self.counter_name()?;
            self.w("on").then_some(())?;
            return Some(Effect::PutCounters {
                what: self.object()?,
                amount,
                counter,
            });
        }
        if self.w("return") {
            return self.give_back();
        }
        if self.w("search your library for") {
            return self.search();
        }
        if self.w("shuffle") {
            return Some(Effect::Shuffle);
        }
        if self.w("prevent all combat damage that would be dealt this turn") {
            return Some(Effect::PreventCombatDamage);
        }
        for verb in [
            "investigate",
            "proliferate",
            "populate",
            "learn",
            "venture into the dungeon",
        ] {
            if self.w(verb) {
                return Some(Effect::Action(verb.into(), None));
            }
        }
        for verb in [
            "monstrosity",
            "adapt",
            "bolster",
            "amass orcs",
            "amass zombies",
            "support",
            "fateseal",
        ] {
            if self.w(verb) {
                return Some(Effect::Action(verb.into(), Some(self.amount()?)));
            }
        }
        None
    }

    fn give_back(&mut self) -> Option<Effect> {
        let what = self.object()?;
        if self.any(&[
            "to its owner's hand",
            "to their owner's hand",
            "to their owners' hands",
            "to your hand",
        ]) {
            return Some(Effect::ReturnToHand(what));
        }
        self.w("to the battlefield").then_some(())?;
        let tapped = self.w("tapped");
        let yours = self.w("under your control");
        if !yours {
            self.w("under its owner's control");
        }
        Some(Effect::ReturnToBattlefield {
            what,
            tapped,
            yours,
        })
    }

    fn search(&mut self) -> Option<Effect> {
        self.object = None;
        let up_to = self.w("up to");
        let amount = self.amount()?;
        (up_to || amount == Amount::N(1)).then_some(())?;
        let (mut filter, _) = self.filter()?;
        (filter.kind == Kind::Card && filter.zone.is_none()).then_some(())?;
        filter.zone = Some(Zone::YourLibrary);
        self.w(",").then_some(())?;
        let reveal = self.any(&[
            "reveal it ,",
            "reveal that card ,",
            "reveal them ,",
            "reveal those cards ,",
        ]);
        self.any(&["put it", "put that card", "put them", "put those cards"])
            .then_some(())?;
        let to = if self.w("into your hand") {
            SearchTo::Hand
        } else {
            self.w("onto the battlefield").then_some(())?;
            SearchTo::Battlefield {
                tapped: self.w("tapped"),
            }
        };
        self.w(", then shuffle").then_some(Effect::Search {
            amount,
            filter,
            to,
            reveal,
        })
    }
}

/// The subject of a second verb: a target is only named once.
fn again(o: &Object) -> Object {
    match o {
        Object::Target { .. } | Object::Choose(..) => Object::Same(Box::new(o.clone())),
        o => o.clone(),
    }
}
