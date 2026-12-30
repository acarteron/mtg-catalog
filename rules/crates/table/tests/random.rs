//! Random games. After every action: the invariants hold, the state survives a save, each client that
//! follows the events has exactly the view, and nobody could tell two states apart that differ only by
//! what is hidden from them.
mod common;
use common::*;
use mtg_proto::game::{command::Action as A, *};
use mtg_table::Table;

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
    fn of<T: std::marker::Copy>(&mut self, some: &[T]) -> Option<T> {
        (!some.is_empty()).then(|| some[self.below(some.len())])
    }
}

/// An action that may well be refused.
fn any(d: &mut Dice, v: &View, seat: u32) -> A {
    let ids: Vec<u32> = v.objects.iter().map(|o| o.id).collect();
    let mine: Vec<u32> = v
        .objects
        .iter()
        .filter(|o| {
            let theirs = |s: u32| s == seat || v.players[s as usize - 1].automatic;
            theirs(o.controller) || theirs(o.owner)
        })
        .map(|o| o.id)
        .collect();
    let field: Vec<u32> = v
        .objects
        .iter()
        .filter(|o| o.zone == FIELD)
        .map(|o| o.id)
        .collect();
    let id = d.of(&mine).unwrap_or(1);
    let (face_down, tapped, bottom) = (d.below(4) == 0, d.below(4) == 0, d.below(2) == 0);
    match d.below(30) {
        0..=2 => A::Draw(Draw {
            count: 1 + d.below(2) as u32,
        }),
        3..=9 => {
            let ids = if d.below(3) == 0 {
                vec![id, d.of(&mine).unwrap_or(1)]
            } else {
                vec![id]
            };
            let to = [LIB, HAND, FIELD, FIELD, FIELD, GRAVE, EXILE, STACK, SIDE, 6][d.below(10)];
            A::Move(Move {
                ids,
                to,
                bottom,
                face_down,
                tapped,
                x: d.below(1001) as u32,
                y: 9,
            })
        }
        10 => A::MoveTop(MoveTop {
            count: 1 + d.below(3) as u32,
            to: [GRAVE, EXILE, FIELD, HAND][d.below(4)],
            face_down,
            seat: [0, 0, 3 - seat][d.below(3)],
        }),
        11 => A::Shuffle(Shuffle {}),
        12 => A::Tap(Tap {
            ids: vec![id],
            tapped: !tapped,
        }),
        13 => A::UntapAll(UntapAll {}),
        14 => A::AddCounters(AddCounters {
            id: if tapped { 0 } else { id },
            kind: "+1/+1".into(),
            delta: d.below(5) as i32 - 2,
        }),
        15 => A::TurnOver(TurnOver {
            id,
            face_down,
            turned: bottom,
        }),
        16 => A::Attach(Attach {
            id,
            to: d.of(&field).unwrap_or(0),
        }),
        17 => A::CreateToken(CreateToken {
            name: "Token".into(),
            count: 1,
            ..Default::default()
        }),
        18 => A::Copy(Copy {
            id: d.of(&ids).unwrap_or(1),
        }),
        19 => A::GiveControl(GiveControl {
            id,
            seat: 1 + d.below(2) as u32,
        }),
        20 => A::Look(Look {
            count: d.below(4) as u32,
        }),
        21 => A::Reveal(Reveal { ids: vec![id] }),
        22 => A::Conceal(Conceal {}),
        23 => A::DiscardRandom(DiscardRandom { count: 1 }),
        24 => A::TakeMulligan(TakeMulligan {}),
        25 => A::DeclareAttackers(DeclareAttackers {
            attackers: vec![Attacker { id, seat: 3 - seat }],
        }),
        26 => A::DeclareBlockers(DeclareBlockers {
            blockers: vec![Blocker {
                id,
                attacker: d.of(&field).unwrap_or(1),
            }],
        }),
        27 => A::MarkDamage(MarkDamage { id, delta: 1 }),
        28 => A::SetPhase(SetPhase {
            phase: 1 + d.below(9) as i32,
        }),
        _ => A::EndTurn(EndTurn {}),
    }
}

#[test]
fn random_games_keep_every_promise() {
    let games = std::env::var("GAMES")
        .ok()
        .and_then(|g| g.parse().ok())
        .unwrap_or(150);
    let threads = 8;
    let accepted: u64 = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|n| scope.spawn(move || play_games((n..games).step_by(threads as usize))))
            .collect();
        parts
            .into_iter()
            .map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .sum()
    });
    assert!(accepted > games * 60, "too few accepted: {accepted}");
}

fn play_games(games: impl Iterator<Item = u64>) -> u64 {
    let mut accepted = 0;
    for game in games {
        let mut d = Dice(game);
        let mut s = setup(40, Mulligan::London);
        s.seats[1].automatic = game % 3 == 0;
        let mut t = Table::new(&s).unwrap();
        let mut clients = [t.view(1), t.view(2)];
        for step in 0..150 {
            let seat = 1 + d.below(2) as u32;
            let a = any(&mut d, &t.view(seat), seat);
            let place = format!("game {game}, step {step}, seat {seat}: {a:?}");
            let s = seed(game * 1000 + step);
            let Ok((next, h)) = t.act(seat, &a, &s) else {
                continue;
            };
            accepted += 1;
            next.check();
            assert_eq!(next.seq(), t.seq() + 1);
            let copy = Table::read(&next.write()).unwrap();
            assert_eq!(copy.write(), next.write(), "{place}");
            assert_eq!(
                Table::read(&t.write())
                    .unwrap()
                    .act(seat, &a, &s)
                    .unwrap()
                    .0
                    .write(),
                next.write(),
                "{place}"
            );
            for reader in 1..=2 {
                let e = Table::event(&t, &next, &h, reader);
                assert_eq!(e.seq, next.seq());
                let client = &mut clients[reader as usize - 1];
                for m in &e.happened.as_ref().unwrap().motions {
                    assert!(
                        m.from_id == 0 || object(client, m.from_id).is_some(),
                        "{place}: unseen origin"
                    );
                }
                follow(client, &e);
                assert_eq!(*client, next.view(reader), "{place}, read by {reader}");
                for m in &e.happened.as_ref().unwrap().motions {
                    assert!(
                        m.to_id == 0 || object(client, m.to_id).is_some(),
                        "{place}: unseen destination"
                    );
                }
                assert_eq!(
                    next.scrambled(reader).view(reader),
                    *client,
                    "{place}: {reader} sees something hidden"
                );
            }
            t = next;
        }
    }
    accepted
}
