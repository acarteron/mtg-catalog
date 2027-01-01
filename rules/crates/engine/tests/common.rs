#![allow(dead_code)]
use mtg_engine::*;
use mtg_proto::engine::{Pile, Seat as Player, Setup};
use mtg_proto::game::{Card, Mulligan, Zone};
use std::collections::BTreeMap;

pub const ME: Seat = 1;
pub const YOU: Seat = 2;

/// name, mana cost, type line (`-` for the long dash), power, toughness, text
type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
const CARDS: [Row; 25] = [
    (
        "Plains",
        "",
        "Basic Land - Plains",
        "",
        "",
        "({T}: Add {W}.)",
    ),
    (
        "Mountain",
        "",
        "Basic Land - Mountain",
        "",
        "",
        "({T}: Add {R}.)",
    ),
    (
        "Forest",
        "",
        "Basic Land - Forest",
        "",
        "",
        "({T}: Add {G}.)",
    ),
    ("Wastes", "", "Basic Land", "", "", "{T}: Add {C}."),
    (
        "Tropical Island",
        "",
        "Land - Forest Island",
        "",
        "",
        "({T}: Add {G} or {U}.)",
    ),
    (
        "Savannah",
        "",
        "Land - Forest Plains",
        "",
        "",
        "({T}: Add {G} or {W}.)",
    ),
    (
        "Brushland Copy",
        "",
        "Land",
        "",
        "",
        "{T}: Add {C}.\n{T}: Add {G} or {W}.",
    ),
    (
        "Mana Confluence Copy",
        "",
        "Land",
        "",
        "",
        "{T}: Add one mana of any color.",
    ),
    (
        "Memnite",
        "{0}",
        "Artifact Creature - Construct",
        "1",
        "1",
        "",
    ),
    ("Egg", "{0}", "Creature - Egg", "0", "1", ""),
    ("Ghost", "{0}", "Creature - Spirit", "1", "0", ""),
    ("Grizzly Bears", "{1}{G}", "Creature - Bear", "2", "2", ""),
    ("Hill Giant", "{3}{R}", "Creature - Giant", "3", "3", ""),
    ("Craw Wurm", "{4}{G}{G}", "Creature - Wurm", "6", "4", ""),
    ("Watchwolf", "{G}{W}", "Creature - Wolf", "3", "3", ""),
    (
        "Hybrid Bears",
        "{G/W}{G/W}",
        "Creature - Bear",
        "2",
        "2",
        "",
    ),
    ("Waste Walker", "{1}{C}", "Creature - Eldrazi", "3", "2", ""),
    (
        "Isamaru, Hound of Konda",
        "{W}",
        "Legendary Creature - Dog",
        "2",
        "2",
        "",
    ),
    (
        "Llanowar Elves",
        "{G}",
        "Creature - Elf Druid",
        "1",
        "1",
        "{T}: Add {G}.",
    ),
    (
        "Manalith",
        "{3}",
        "Artifact",
        "",
        "",
        "{T}: Add one mana of any color.",
    ),
    (
        "Serra Angel",
        "{3}{W}{W}",
        "Creature - Angel",
        "4",
        "4",
        "Flying, vigilance",
    ),
    (
        "Lightning Bolt",
        "{R}",
        "Instant",
        "",
        "",
        "Lightning Bolt deals 3 damage to any target.",
    ),
    ("Sol Ring", "{1}", "Artifact", "", "", "{T}: Add {C}{C}."),
    ("Fireball", "{X}{R}", "Creature - Ball", "1", "1", ""),
    ("Nonsense", "{1}", "Creature - Bear", "*", "2", ""),
];

pub fn printed() -> BTreeMap<String, Printed> {
    CARDS
        .iter()
        .map(|&(name, cost, line, power, toughness, text)| {
            let p = Printed {
                name: name.into(),
                mana_cost: cost.into(),
                type_line: line.replace(" - ", " \u{2014} "),
                power: power.into(),
                toughness: toughness.into(),
                text: text.into(),
            };
            (format!("id {name}"), p)
        })
        .collect()
}

pub fn seed(n: u64) -> Vec<u8> {
    let mut s = vec![3; 32];
    s[..8].copy_from_slice(&n.to_le_bytes());
    s
}

pub fn setup(decks: [&[(&str, u32)]; 2], shuffle: u64) -> Setup {
    let seats = decks.iter().enumerate().map(|(i, deck)| Player {
        name: format!("Player {}", i + 1),
        automatic: false,
        piles: deck
            .iter()
            .map(|(name, count)| Pile {
                card: Some(Card {
                    scryfall_id: format!("id {name}"),
                    // As printed, maybe in another language: the engine must not rely on it.
                    name: format!("nom de {name}"),
                    ..Default::default()
                }),
                count: *count,
                zone: Zone::Library as i32,
            })
            .collect(),
    });
    Setup {
        rules_profile: "current".into(),
        mulligan: Mulligan::London as i32,
        life: 20,
        seats: seats.collect(),
        seed: seed(shuffle),
    }
}

/// Two decks with four of everything that is playable. ME plays first, hands are kept.
pub fn start() -> Game {
    let deck: Vec<(&str, u32)> = CARDS[..20].iter().map(|c| (c.0, 4)).collect();
    (0..)
        .map(|n| Game::new(&setup([&deck, &deck], n), &printed()).unwrap())
        .find(|g| g.active() == ME)
        .map(|mut g| {
            say(&mut g, Answer::Keep(vec![]));
            say(&mut g, Answer::Keep(vec![]));
            for seat in [ME, YOU] {
                g.empty_hand(seat);
            }
            g
        })
        .unwrap()
}

/// Gives a valid answer for whoever is asked.
pub fn say(g: &mut Game, a: Answer) -> Vec<Event> {
    let r = g.request().expect("the game is not over");
    let (next, events) = g
        .answer(r.seat, &a, &seed(g.seq()))
        .unwrap_or_else(|e| panic!("{a:?} to {r:?}: {e:?}"));
    next.check();
    *g = next;
    events
}
pub fn play(g: &mut Game, p: Play) -> Vec<Event> {
    say(g, Answer::Play(p))
}
pub fn pass(g: &mut Game) -> Vec<Event> {
    play(g, Play::Pass)
}
pub fn refused(g: &Game, a: Answer) -> bool {
    g.answer(g.request().unwrap().seat, &a, &seed(0)).is_err()
}
pub fn ask(g: &Game) -> Ask {
    g.request().expect("the game is not over").ask
}
pub fn plays(g: &Game) -> Vec<Play> {
    match ask(g) {
        Ask::Priority(p) => p,
        other => panic!("not a priority: {other:?}"),
    }
}

/// Passes, and attacks, blocks and discards as little as possible, until the step begins.
pub fn until(g: &mut Game, active: Seat, step: Step) {
    for _ in 0..200 {
        if (g.active(), g.step()) == (active, step) {
            return;
        }
        idle(g);
    }
    panic!("{step:?} never comes");
}
pub fn idle(g: &mut Game) -> Vec<Event> {
    let a = match ask(g) {
        Ask::Mulligan { hand, bottom, .. } => Answer::Keep(hand[..bottom].to_vec()),
        Ask::Priority(_) => Answer::Play(Play::Pass),
        Ask::Attackers(_) => Answer::Attack(vec![]),
        Ask::Blockers { .. } => Answer::Block(vec![]),
        Ask::Divide { damage, among, .. } => Answer::Divide(vec![(among[0], damage)]),
        Ask::Legend(among) => Answer::Choose(vec![among[0]]),
        Ask::Discard { hand, count } => Answer::Choose(hand[..count].to_vec()),
    };
    say(g, a)
}
/// Both players pass once.
pub fn both_pass(g: &mut Game) -> Vec<Event> {
    let mut all = pass(g);
    all.extend(pass(g));
    all
}
pub fn attack(g: &mut Game, ids: &[Id]) -> Vec<Event> {
    until(g, g.active(), Step::Attackers);
    say(g, Answer::Attack(ids.to_vec()))
}
/// From the priority after the attack to the one after the damage.
pub fn block(g: &mut Game, blocks: &[(Id, Id)]) -> Vec<Event> {
    both_pass(g);
    let mut all = say(g, Answer::Block(blocks.to_vec()));
    all.extend(both_pass(g));
    all
}
pub fn names(g: &Game, seat: Seat, zone: Zone) -> Vec<String> {
    g.ids(seat, zone)
        .iter()
        .map(|&id| g.name(id).to_string())
        .collect()
}
