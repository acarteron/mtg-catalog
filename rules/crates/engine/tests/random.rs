//! Two random players finish every game. After every answer: the invariants hold, the state survives a
//! save, and nobody learns what is hidden from them.
mod common;
use common::*;
use mtg_engine::*;
use mtg_proto::game::Zone;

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
fn any(d: &mut Dice, ask: &Ask) -> Answer {
    match ask {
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
            0 => Play::Pass,
            1 => d.of(plays),
            // Mana is mostly left to the automatic payment, or nothing would ever be cast.
            _ => {
                let useful: Vec<Play> = plays
                    .iter()
                    .copied()
                    .filter(|p| matches!(p, Play::Land(_) | Play::Cast(_)))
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
        Ask::Blockers {
            blockers,
            attackers,
        } => Answer::Block({
            let n = d.below(blockers.len() + 1);
            let chosen = d.pick(n, blockers);
            chosen.into_iter().map(|b| (b, d.of(attackers))).collect()
        }),
        Ask::Divide { damage, among, .. } => {
            let mut left = *damage;
            let mut parts: Vec<(Id, u32)> = vec![];
            for &id in &among[1..] {
                let n = d.below(left as usize + 1) as u32;
                left -= n;
                parts.push((id, n));
            }
            parts.push((among[0], left));
            Answer::Divide(parts)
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
        Ask::Blockers {
            blockers,
            attackers,
        } => blockers
            .iter()
            .flat_map(|&b| attackers.iter().map(move |&a| Answer::Block(vec![(b, a)])))
            .collect(),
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

#[test]
fn random_games_all_finish_and_keep_every_promise() {
    let games: u64 = std::env::var("GAMES")
        .ok()
        .and_then(|g| g.parse().ok())
        .unwrap_or(200);
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get() as u64);
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|n| {
                scope.spawn(move || {
                    (n..games)
                        .step_by(threads as usize)
                        .map(play_game)
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        parts
            .into_iter()
            .flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    let sum = |f: fn(&Tally) -> u64| tallies.iter().map(f).sum::<u64>();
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
}

fn play_game(game: u64) -> Tally {
    let mut d = Dice(game);
    let decks = [[GREEN, RED], [RED, GREEN], [GREEN, GREEN], [RED, RED]][d.below(4)];
    let s = setup(decks, game);
    let mut g = Game::new(&s, &printed()).unwrap();
    g.check();
    let mut life = [20i64; 2];
    let mut tally = Tally::default();
    for step in 0u64.. {
        let Some(request) = g.request() else { break };
        let place = format!("game {game}, answer {step}: {request:?}");
        assert!(step < 20_000, "{place}: it never ends");
        let a = any(&mut d, &request.ask);
        let chance = seed(game << 20 | step);
        let (next, events) = g
            .answer(request.seat, &a, &chance)
            .unwrap_or_else(|e| panic!("{place}, {a:?}: {e:?}"));
        next.check();
        assert_eq!(next.seq(), g.seq() + 1);

        // What was told is what was done.
        for e in &events {
            match *e {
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
            let cards: usize = [Zone::Library, Zone::Hand, Zone::Graveyard]
                .iter()
                .map(|&z| next.ids(seat, z).len())
                .sum();
            let shared = [Zone::Battlefield, Zone::Stack]
                .iter()
                .flat_map(|&z| next.ids(0, z))
                .filter(|&&id| next.facts(id).unwrap().owner == seat)
                .count();
            assert_eq!(cards + shared, 60, "{place}: a card is lost");
        }

        // Costly, so not at every step: each offer is accepted, the save is exact, nothing leaks.
        if d.below(8) == 0 {
            for o in offered(&request.ask) {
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
                let (r, o) = (next.request(), other.request());
                assert_eq!(r.as_ref().map(|r| r.seat), o.as_ref().map(|r| r.seat));
                if r.as_ref().is_some_and(|r| r.seat == seat) {
                    assert_eq!(r, o, "{place}: the question of {seat} tells something");
                }
            }
        }
        match request.ask {
            Ask::Divide { .. } => tally.divided += 1,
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
