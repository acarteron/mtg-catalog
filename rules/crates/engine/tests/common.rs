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
const CARDS: [Row; 30] = [
    (
        "Odd Altar",
        "{2}",
        "Artifact",
        "",
        "",
        "Sacrifice this artifact, Sacrifice an artifact: Draw a card.",
    ),
    (
        "Tapping Rock",
        "{2}",
        "Artifact",
        "",
        "",
        "{T}: Add {C}.\n{2}, {T}: Draw a card.",
    ),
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
    (
        "Two Friends",
        "{1}",
        "Instant",
        "",
        "",
        "Target creature gets +1/+0 until end of turn. Another target creature gets +0/+1 until end of turn.",
    ),
    (
        "Kind Stone",
        "{1}",
        "Artifact",
        "",
        "",
        "Sacrifice this artifact: Add {B}. You gain 1 life.",
    ),
    (
        "Ballad",
        "{1}",
        "Legendary Sorcery",
        "",
        "",
        "(A reminder that says when to cast it.)\nDraw a card.",
    ),
];

/// Real cards, from Scryfall: name, cost, type line, power/toughness, colours, text with `|` between the
/// lines, `--` for the long dash. After the empty line, the ones that the engine refuses.
pub const REAL: &str = include_str!("cards.tsv");

/// Blue and red, all from Pauper: burn, counterspells, flashback, abilities.
pub const TEMPO: &[(&str, u32)] = &[
    ("Lightning Bolt", 4),
    ("Counterspell", 4),
    ("Flame Slash", 3),
    ("Faithless Looting", 2),
    ("Think Twice", 3),
    ("Vapor Snag", 3),
    ("Essence Scatter", 1),
    ("Fiery Cannonade", 2),
    ("Hieroglyphic Illumination", 2),
    ("Preordain", 2),
    ("Mogg Fanatic", 4),
    ("Merfolk Looter", 3),
    ("Prodigal Pyromancer", 4),
    ("Illvoi Galeblade", 3),
    ("Highland Lake", 4),
    ("Lonely Sandbar", 2),
    ("Forgotten Cave", 2),
    ("Island", 7),
    ("Mountain", 5),
];
/// Green and white, all from Pauper: creatures with keywords, and what helps them.
pub const KEYWORDS: &[(&str, u32)] = &[
    ("Healer's Hawk", 4),
    ("Slippery Bogle", 2),
    ("Seal of Cleansing", 2),
    ("Elvish Mystic", 4),
    ("Fencing Ace", 4),
    ("Guardian of the Guildpact", 3),
    ("Seraph of Dawn", 3),
    ("Cathar Commando", 3),
    ("Thornweald Archer", 3),
    ("Elfhame Wurm", 3),
    ("Giant Growth", 3),
    ("Prey Upon", 2),
    ("Cloudshift", 2),
    ("Warren Elder", 2),
    ("Tranquil Expanse", 4),
    ("Forest", 8),
    ("Plains", 8),
];

fn real() -> impl Iterator<Item = (String, Printed)> {
    cards(REAL)
}
/// By scryfall_id.
pub fn cards(text: &str) -> impl Iterator<Item = (String, Printed)> {
    text.lines().filter(|l| !l.is_empty()).map(|l| {
        let l = l.replace("--", "\u{2014}");
        let [name, cost, line, size, colours, text] = l.split('\t').collect::<Vec<_>>()[..] else {
            panic!("{l}")
        };
        let (power, toughness) = size.split_once('/').unwrap_or_default();
        let p = Printed {
            name: name.into(),
            mana_cost: cost.into(),
            type_line: line.into(),
            power: power.into(),
            toughness: toughness.into(),
            text: text.replace('|', "\n"),
            colours: colours.into(),
        };
        (format!("id {name}"), p)
    })
}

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
                colours: "WUBRG".chars().filter(|c| cost.contains(*c)).collect(),
            };
            (format!("id {name}"), p)
        })
        .chain(real())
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

/// Two decks with four of each playable card of `CARDS`. ME plays first, hands are kept and put away.
pub fn start() -> Game {
    start_with(&CARDS[..22].iter().map(|c| (c.0, 4)).collect::<Vec<_>>())
}
/// The same with six of each real card, and basic lands on the battlefield: enough to pay anything.
pub fn rich() -> Game {
    let good = REAL.split("\n\n").next().unwrap();
    let names = good.lines().map(|l| l.split('\t').next().unwrap());
    let names = names.chain(["Isamaru, Hound of Konda"]);
    let mut g = start_with(&names.map(|n| (n, 6)).collect::<Vec<_>>());
    for seat in [ME, YOU] {
        for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            for _ in 0..5 {
                g.bring(seat, land, Zone::Battlefield);
            }
        }
    }
    until(&mut g, ME, Step::Main1);
    g
}
fn start_with(deck: &[(&str, u32)]) -> Game {
    (0..)
        .map(|n| Game::new(&setup([deck, deck], n), &printed()).unwrap())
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
        Ask::Divide { damage, among, .. } => {
            Answer::Divide(vec![(Target::Object(among[0].0), damage)])
        }
        Ask::Legend(among) => Answer::Choose(vec![among[0]]),
        Ask::Discard { hand, count } => Answer::Choose(hand[..count].to_vec()),
        Ask::Sacrifice { among, count } => Answer::Choose(among[..count].to_vec()),
        Ask::Scry(cards) => Answer::Scry {
            top: cards,
            bottom: vec![],
        },
        Ask::Mode(modes) => Answer::Mode(modes[0]),
        Ask::Targets { among, min, .. } => Answer::Target(among[..min].to_vec()),
    };
    say(g, a)
}
/// Both players pass once.
pub fn both_pass(g: &mut Game) -> Vec<Event> {
    let mut all = pass(g);
    all.extend(pass(g));
    all
}
/// Puts the card in hand and casts it at these targets, one for each slot.
pub fn cast(g: &mut Game, name: &str, targets: &[Target]) -> Id {
    let seat = g.request().unwrap().seat;
    let id = g.bring(seat, name, Zone::Hand);
    cast_it(g, id, targets)
}
/// Returns its number on the stack.
pub fn cast_it(g: &mut Game, id: Id, targets: &[Target]) -> Id {
    play(g, Play::Cast(id));
    for &t in targets {
        say(g, Answer::Target(vec![t]));
    }
    assert!(matches!(ask(g), Ask::Priority(_)), "{:?}", ask(g));
    *g.ids(0, Zone::Stack).last().unwrap()
}
pub fn object(id: Id) -> Target {
    Target::Object(id)
}
pub fn targets(g: &Game) -> Vec<Target> {
    match ask(g) {
        Ask::Targets { among, .. } => among,
        other => panic!("not about targets: {other:?}"),
    }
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
