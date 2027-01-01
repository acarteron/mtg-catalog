//! Two random players finish every game. After every answer: the invariants hold, the state survives a
//! save, and nobody learns what is hidden from them.
mod common;
use common::*;
use mtg_engine::*;
use mtg_proto::game::Zone;
use std::collections::{BTreeMap, BTreeSet};

struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
    fn of<T: Copy>(&mut self, some: &[T]) -> T {
        some[self.below(some.len())]
    }
    /// `n` different ones.
    fn pick(&mut self, n: usize, some: &[Id]) -> Vec<Id> {
        let mut left = some.to_vec();
        (0..n)
            .map(|_| left.swap_remove(self.below(left.len())))
            .collect()
    }
}

/// Always legal, and never read anywhere but in the question.
/// `late`: an ability that costs nothing could be activated for ever, so pass more and more.
fn any(d: &mut Dice, r: &Request, late: bool) -> Answer {
    if r.cancel && d.below(20) == 0 {
        return Answer::Cancel;
    }
    match &r.ask {
        Ask::Mulligan {
            hand,
            bottom,
            again,
        } => {
            if *again && d.below(4) == 0 {
                Answer::Mulligan
            } else {
                Answer::Keep(d.pick(*bottom, hand))
            }
        }
        Ask::Priority(plays) => Answer::Play(match d.below(6) {
            0..=3 if late => Play::Pass,
            0 => Play::Pass,
            1 => d.of(plays),
            // Mana is mostly left to the automatic payment, or nothing would ever be cast.
            _ => {
                let useful: Vec<Play> = plays
                    .iter()
                    .copied()
                    .filter(|p| !matches!(p, Play::Pass | Play::Mana(..)))
                    .collect();
                if useful.is_empty() {
                    Play::Pass
                } else {
                    d.of(&useful)
                }
            }
        }),
        Ask::Attackers(may) => Answer::Attack({
            let n = d.below(may.len() + 1);
            d.pick(n, may)
        }),
        Ask::Blockers { blocks, crowds } => Answer::Block({
            let mut chosen = vec![];
            for (b, can) in blocks {
                if d.below(2) == 0 {
                    chosen.push((*b, d.of(can)));
                }
            }
            let count = |a: Id| chosen.iter().filter(|(_, x)| *x == a).count();
            let alone: Vec<Id> = crowds.iter().copied().filter(|&a| count(a) == 1).collect();
            chosen.retain(|(_, a)| !alone.contains(a));
            chosen
        }),
        Ask::Divide {
            damage,
            among,
            player,
            ..
        } => {
            let mut left = *damage;
            let mut parts: Vec<(Target, u32)> = vec![];
            let lethal: u64 = among.iter().map(|(_, n)| u64::from(*n)).sum();
            match player {
                Some(p) if lethal <= u64::from(left) && d.below(4) > 0 => {
                    for &(id, n) in among {
                        left -= n;
                        parts.push((Target::Object(id), n));
                    }
                    parts.push((Target::Player(*p), left));
                }
                _ => {
                    for &(id, _) in &among[1..] {
                        let n = d.below(left as usize + 1) as u32;
                        left -= n;
                        parts.push((Target::Object(id), n));
                    }
                    parts.push((Target::Object(among[0].0), left));
                }
            }
            Answer::Divide(parts)
        }
        Ask::Mode(modes) => Answer::Mode(d.of(modes)),
        Ask::Targets {
            among, min, max, ..
        } => Answer::Target({
            let most = among.len().min(*max);
            let n = min + d.below(most - min + 1);
            let mut left = among.clone();
            (0..n)
                .map(|_| left.swap_remove(d.below(left.len())))
                .collect()
        }),
        Ask::Sacrifice { among, count } => Answer::Choose(d.pick(*count, among)),
        Ask::Scry(cards) => {
            let mixed = d.pick(cards.len(), cards);
            let (top, bottom) = mixed.split_at(d.below(cards.len() + 1));
            Answer::Scry {
                top: top.to_vec(),
                bottom: bottom.to_vec(),
            }
        }
        Ask::Legend(among) => Answer::Choose(vec![d.of(among)]),
        Ask::Discard { hand, count } => Answer::Choose(d.pick(*count, hand)),
    }
}

/// Every answer that the question offers one by one.
fn offered(ask: &Ask) -> Vec<Answer> {
    match ask {
        Ask::Priority(plays) => plays.iter().map(|&p| Answer::Play(p)).collect(),
        Ask::Attackers(may) => may.iter().map(|&id| Answer::Attack(vec![id])).collect(),
        Ask::Blockers { blocks, crowds } => blocks
            .iter()
            .flat_map(|(b, can)| can.iter().map(|a| (*b, *a)))
            .filter(|(_, a)| !crowds.contains(a))
            .map(|one| Answer::Block(vec![one]))
            .collect(),
        Ask::Mode(modes) => modes.iter().map(|&m| Answer::Mode(m)).collect(),
        Ask::Targets {
            among, min: 0..=1, ..
        } => among.iter().map(|&t| Answer::Target(vec![t])).collect(),
        Ask::Sacrifice { among, count: 1 } => {
            among.iter().map(|&id| Answer::Choose(vec![id])).collect()
        }
        Ask::Legend(among) => among.iter().map(|&id| Answer::Choose(vec![id])).collect(),
        _ => vec![],
    }
}

#[derive(Default, Debug)]
struct Tally {
    answers: u64,
    turns: u64,
    draws: u64,
    by_life: u64,
    by_library: u64,
    divided: u64,
    legends: u64,
    deaths: u64,
    fizzled: u64,
    countered: u64,
    trampled: u64,
    /// Each card that was played, and how.
    played: BTreeSet<(String, &'static str)>,
}

const GREEN: &[(&str, u32)] = &[
    ("Forest", 12),
    ("Savannah", 4),
    ("Plains", 6),
    ("Mana Confluence Copy", 2),
    ("Llanowar Elves", 4),
    ("Grizzly Bears", 8),
    ("Watchwolf", 6),
    ("Hybrid Bears", 4),
    ("Craw Wurm", 6),
    ("Isamaru, Hound of Konda", 8),
];
const RED: &[(&str, u32)] = &[
    ("Mountain", 14),
    ("Wastes", 6),
    ("Brushland Copy", 4),
    ("Hill Giant", 12),
    ("Waste Walker", 8),
    ("Memnite", 6),
    ("Egg", 4),
    ("Ghost", 2),
    ("Manalith", 4),
];

/// Plays games 0 to `GAMES`, or as many as said here.
fn play_games(default: u64, play: impl Fn(u64) -> Tally + Sync) -> (u64, Vec<Tally>) {
    let games = std::env::var("GAMES").ok().and_then(|g| g.parse().ok());
    let games: u64 = games.unwrap_or(default);
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get() as u64);
    let play = &play;
    let tallies = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|n| {
                scope.spawn(move || {
                    (n..games)
                        .step_by(threads as usize)
                        .map(play)
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        parts
            .into_iter()
            .flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    (games, tallies)
}

/// Decks of two colours made of any card: the ones of the tests, or of the file `REAL_CARDS`, in the same
/// format. They must all be playable.
#[test]
fn random_decks_finish_their_games_too() {
    let file = std::env::var("REAL_CARDS").ok();
    let text = file.map_or(REAL.split("\n\n").next().unwrap().to_string(), |f| {
        std::fs::read_to_string(f).unwrap()
    });
    let texts: BTreeMap<String, Printed> = cards(&text).chain(printed()).collect();
    let all: Vec<Printed> = cards(&text).map(|(_, p)| p).collect();
    let lands = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
    let (games, tallies) = play_games(60, |game| {
        let mut d = Dice(!game);
        let decks = [0, 1].map(|_| {
            let (a, b) = (d.below(5), d.below(5));
            let mut deck = vec![(lands[a], 12), (lands[b], 12)];
            while deck.len() < 38 {
                let card = &all[d.below(all.len())];
                let fits = |c| "WUBRG".find(c).is_some_and(|i| i == a || i == b);
                if card.colours.chars().all(fits) {
                    deck.push((&card.name, 1));
                }
            }
            deck
        });
        play_game(game, [&decks[0], &decks[1]], &texts)
    });
    let played: BTreeSet<_> = tallies.iter().flat_map(|t| &t.played).collect();
    println!(
        "{games} games, {} ways to play {} cards",
        played.len(),
        all.len()
    );
    assert_eq!(tallies.len() as u64, games);
}

#[test]
fn random_games_all_finish_and_keep_every_promise() {
    let texts = printed();
    let (games, tallies) = play_games(200, |game| {
        let simple = [[GREEN, RED], [RED, GREEN], [GREEN, GREEN], [RED, RED]];
        let pauper = [
            [TEMPO, KEYWORDS],
            [KEYWORDS, TEMPO],
            [TEMPO, TEMPO],
            [KEYWORDS, KEYWORDS],
        ];
        let decks = if game.is_multiple_of(4) {
            simple
        } else {
            pauper
        };
        play_game(game, decks[Dice(game).below(4)], &texts)
    });
    let sum = |f: fn(&Tally) -> u64| tallies.iter().map(f).sum::<u64>();
    println!(
        "{} countered, {} fizzled, {} trampled",
        sum(|t| t.countered),
        sum(|t| t.fizzled),
        sum(|t| t.trampled),
    );
    println!(
        "{games} games, {} answers, {} turns, {} draws, {} by life, {} by library, {} divisions, {} legends, {} deaths",
        sum(|t| t.answers),
        sum(|t| t.turns),
        sum(|t| t.draws),
        sum(|t| t.by_life),
        sum(|t| t.by_library),
        sum(|t| t.divided),
        sum(|t| t.legends),
        sum(|t| t.deaths),
    );
    // The games must go through what they are meant to try.
    assert_eq!(tallies.len() as u64, games);
    assert!(sum(|t| t.by_life) > games / 2);
    assert!(sum(|t| t.divided) > games / 4 && sum(|t| t.legends) > games / 20);
    assert!(sum(|t| t.deaths) > games);
    assert!(sum(|t| t.countered) > games / 4 && sum(|t| t.fizzled) > games / 20);
    assert!(sum(|t| t.trampled) > games / 20);

    // The Pauper decks are played in full: every card, and every way to use it.
    let played: BTreeSet<_> = tallies.iter().flat_map(|t| t.played.clone()).collect();
    for (name, _) in TEMPO.iter().chain(KEYWORDS) {
        let card = &texts[&format!("id {name}")];
        let (land, mana) = (card.type_line.contains("Land"), "{T}: Add");
        let mut ways = vec![];
        if !land {
            ways.push("cast");
        }
        if card.text.contains("Flashback") {
            ways.push("flashback");
        }
        let ability = |l: &str| l.starts_with("Cycling") || (l.contains(": ") && !l.contains(mana));
        if card.text.lines().any(ability) {
            ways.push("activated");
        }
        for way in ways {
            assert!(
                played.contains(&(name.to_string(), way)),
                "{name} is never {way}"
            );
        }
    }
}

fn play_game(game: u64, decks: [&[(&str, u32)]; 2], texts: &BTreeMap<String, Printed>) -> Tally {
    let mut d = Dice(game);
    let s = setup(decks, game);
    let size = decks.map(|d| d.iter().map(|(_, n)| *n as usize).sum::<usize>());
    let mut g = Game::new(&s, texts).unwrap();
    g.check();
    let mut life = [20i64; 2];
    let mut tally = Tally::default();
    for step in 0u64.. {
        let Some(request) = g.request() else { break };
        let place = format!("game {game}, answer {step}: {request:?}");
        assert!(step < 20_000, "{place}: it never ends");
        let a = any(&mut d, &request, step > 2000);
        let chance = seed(game << 20 | step);
        let (next, events) = g
            .answer(request.seat, &a, &chance)
            .unwrap_or_else(|e| panic!("{place}, {a:?}: {e:?}"));
        next.check();
        assert_eq!(next.seq(), g.seq() + 1);

        // What was told is what was done.
        for e in &events {
            match *e {
                Event::Moved {
                    to: Zone::Stack,
                    from,
                    to_id,
                    ..
                } => {
                    let how = if from == Zone::Hand {
                        "cast"
                    } else {
                        "flashback"
                    };
                    tally.played.insert((next.name(to_id).into(), how));
                }
                Event::Activated { id, .. } => {
                    tally.played.insert((next.name(id).into(), "activated"));
                }
                Event::Fizzled(_) => tally.fizzled += 1,
                Event::Countered(_) => tally.countered += 1,
                Event::LifeGained { seat, amount } => life[seat as usize - 1] += i64::from(amount),
                Event::LifeLost { seat, amount } => life[seat as usize - 1] -= i64::from(amount),
                Event::Moved {
                    from: Zone::Battlefield,
                    to: Zone::Graveyard,
                    ..
                } => tally.deaths += 1,
                Event::Lost(_, Loss::Life) => tally.by_life += 1,
                Event::Lost(_, Loss::EmptyLibrary) => tally.by_library += 1,
                Event::Over { winner: 0 } => tally.draws += 1,
                _ => {}
            }
        }
        for seat in [ME, YOU] {
            assert_eq!(
                i64::from(next.life(seat)),
                life[seat as usize - 1],
                "{place}"
            );
            let cards: usize = [Zone::Library, Zone::Hand, Zone::Graveyard, Zone::Exile]
                .iter()
                .map(|&z| next.ids(seat, z).len())
                .sum();
            let shared = [Zone::Battlefield, Zone::Stack]
                .iter()
                .flat_map(|&z| next.ids(0, z))
                .filter(|&&id| next.facts(id).unwrap().owner == seat && !next.is_ability(id))
                .count();
            assert_eq!(
                cards + shared,
                size[seat as usize - 1],
                "{place}: a card is lost"
            );
        }

        // Costly, so not at every step: each offer is accepted, the save is exact, nothing leaks.
        if d.below(8) == 0 {
            let back = request.cancel.then_some(Answer::Cancel);
            for o in offered(&request.ask).into_iter().chain(back) {
                let r = g.answer(request.seat, &o, &chance);
                r.unwrap_or_else(|e| panic!("{place}, {o:?}: {e:?}"))
                    .0
                    .check();
            }
            let copy = Game::read(&g.write()).unwrap();
            assert_eq!(copy.request(), g.request(), "{place}");
            let (again, same) = copy.answer(request.seat, &a, &chance).unwrap();
            assert_eq!((again.write(), same), (next.write(), events), "{place}");
            for seat in [ME, YOU] {
                let other = next.scrambled(seat);
                assert_eq!(other.view(seat), next.view(seat), "{place}: {seat} sees");
                // What the other player announces comes from their hand: exchanged, it means nothing.
                let r = next.request();
                if r.as_ref().is_some_and(|r| r.cancel && r.seat != seat) {
                    continue;
                }
                let o = other.request();
                assert_eq!(r.as_ref().map(|r| r.seat), o.as_ref().map(|r| r.seat));
                if r.as_ref().is_some_and(|r| r.seat == seat) {
                    assert_eq!(r, o, "{place}: the question of {seat} tells something");
                }
            }
        }
        match request.ask {
            Ask::Divide { player, .. } => {
                tally.divided += 1;
                tally.trampled += u64::from(player.is_some());
            }
            Ask::Legend(_) => tally.legends += 1,
            _ => {}
        }
        tally.answers += 1;
        g = next;
    }
    assert!(g.finished());
    tally.turns = g.turn().into();
    tally
}
