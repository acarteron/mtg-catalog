//! Whole games on the real engine: the horde against players who follow a script.
use mtg_horde::think;
use mtg_proto::engine::{Pile, Seat, Setup};
use mtg_proto::game::{command::Action as A, *};
use mtg_table::Table;

const HORDE: u32 = 2;

struct Game {
    t: Table,
    memory: Vec<u8>,
    next: Option<A>,
    /// Everything the horde did, to compare two games.
    done: Vec<A>,
    n: u8,
}

fn seed(n: u8) -> Vec<u8> {
    vec![n; 32]
}

impl Game {
    fn new(cards: u32) -> Game {
        let pile = |name: &str, type_line: &str, count| Pile {
            card: Some(Card {
                name: name.into(),
                type_line: type_line.into(),
                power: "2".into(),
                toughness: "2".into(),
                ..Default::default()
            }),
            count,
            zone: Zone::Library as i32,
        };
        let t = Table::new(&Setup {
            rules_profile: "current".into(),
            mulligan: Mulligan::London as i32,
            life: 20,
            seats: vec![
                Seat {
                    name: "Ann".into(),
                    piles: vec![pile("Bear", "Creature Bear", 60)],
                    automatic: false,
                },
                Seat {
                    name: "Horde".into(),
                    piles: vec![
                        pile("Lord", "Creature Zombie", cards / 2),
                        pile("Plague", "Sorcery", cards - cards / 2),
                    ],
                    automatic: true,
                },
            ],
            seed: seed(9),
        })
        .unwrap();
        let mut g = Game {
            t,
            memory: vec![],
            next: None,
            done: vec![],
            n: 0,
        };
        g.think(None);
        g
    }
    fn think(&mut self, e: Option<&Event>) {
        let (memory, next) = think(HORDE, &self.t.view(HORDE), e, &self.memory).unwrap();
        // What to do does not depend on the event, so it can be asked again after a restart.
        assert_eq!(
            think(HORDE, &self.t.view(HORDE), None, &memory).unwrap(),
            (memory.clone(), next.clone())
        );
        (self.memory, self.next) = (memory, next);
    }
    fn act(&mut self, seat: u32, a: A) {
        self.n = self.n.wrapping_add(1);
        let (after, h) = self
            .t
            .act(seat, &a, &seed(self.n))
            .unwrap_or_else(|e| panic!("{seat} {a:?}: {e:?}"));
        let e = Event {
            actor: seat,
            ..Table::event(&self.t, &after, &h, HORDE)
        };
        self.t = after;
        self.think(Some(&e));
    }
    /// The horde acts until it waits.
    fn horde(&mut self) {
        for _ in 0..200 {
            let Some(a) = self.next.clone() else { return };
            self.done.push(a.clone());
            self.act(HORDE, a);
        }
        panic!("the horde never stops: {:?}", self.next);
    }
    fn view(&self) -> View {
        self.t.view(1)
    }
    fn turn(&self) -> Turn {
        self.view().turn.unwrap()
    }
    fn mine(&self, seat: u32) -> Vec<Object> {
        self.view()
            .objects
            .into_iter()
            .filter(|o| o.controller == seat && o.zone == Zone::Battlefield as i32)
            .collect()
    }
    fn library(&self) -> u32 {
        self.view()
            .zones
            .iter()
            .find(|z| z.seat == HORDE && z.zone == Zone::Library as i32)
            .unwrap()
            .count
    }
    /// The player ends the turn, then passes until it is their turn again. Loses `life` on the way.
    fn round(&mut self, life: i32) {
        self.act(1, A::EndTurn(EndTurn {}));
        if life != 0 {
            self.act(1, A::ChangeLife(ChangeLife { delta: -life }));
        }
        self.horde();
        for _ in 0..50 {
            if self.turn().active == 1 || self.t.finished() {
                return;
            }
            self.act(1, A::Pass(Pass {}));
            self.horde();
        }
        panic!("the turn of the horde never ends");
    }
    /// What the horde announced and how many creatures it made, turn by turn.
    fn waves(&self) -> Vec<(String, u32)> {
        let mut all: Vec<(String, u32)> = vec![];
        for a in &self.done {
            match a {
                A::Announce(a) => all.push((a.text.clone(), 0)),
                A::CreateToken(t) => all.last_mut().unwrap().1 += t.count,
                _ => {}
            }
        }
        all
    }
}

fn started(cards: u32) -> Game {
    let mut g = Game::new(cards);
    assert_eq!(g.next, None, "it waits for the player");
    g.act(1, A::Keep(Keep { bottom: vec![] }));
    g
}

#[test]
fn it_leaves_two_turns_then_comes_more_and_more() {
    let mut g = started(60);
    for _ in 0..2 {
        g.round(0);
        assert!(g.mine(HORDE).is_empty());
    }
    g.round(0);
    assert!(!g.mine(HORDE).is_empty());
    for _ in 0..9 {
        g.round(1);
    }
    let waves = g.waves();
    assert_eq!((waves[0].0.as_str(), waves[0].1), ("wait", 0));
    assert!(waves[2].1 >= 1 && waves[11].1 > waves[2].1 + 2, "{waves:?}");
    // Strong creatures only come later.
    let names = |a: &A| matches!(a, A::CreateToken(t) if t.name == "Zombie Giant");
    let first = g.done.iter().position(names).expect("a giant in the end");
    assert!(first > g.done.len() / 4);
}

#[test]
fn losing_life_fast_eases_the_pressure_and_quiet_turns_raise_it() {
    let run = |losses: [i32; 7]| {
        let mut g = started(60);
        for l in losses {
            g.round(l);
            // The player destroys them all: only the life counts here.
            let ids: Vec<u32> = g.mine(HORDE).iter().map(|o| o.id).collect();
            if !ids.is_empty() {
                g.act(
                    1,
                    A::Move(Move {
                        ids,
                        to: Zone::Graveyard as i32,
                        ..Default::default()
                    }),
                );
            }
        }
        g.waves().pop().unwrap()
    };
    let steady = run([0, 0, 2, 2, 2, 2, 2]);
    // What is lost in a turn counts for the next one.
    let hurt = run([0, 0, 1, 1, 1, 8, 1]);
    let quiet = run([0; 7]);
    assert_eq!(steady.0, "steady");
    assert!(
        hurt.0.starts_with("ease") && hurt.0.contains("fast-loss"),
        "{hurt:?}"
    );
    assert_eq!(quiet.0, "push quiet");
    assert!(
        hurt.1 < steady.1 && steady.1 < quiet.1,
        "{hurt:?} {steady:?} {quiet:?}"
    );
}

#[test]
fn the_same_game_gives_the_same_horde() {
    let run = || {
        let mut g = started(60);
        [0, 0, 3, 7, 1, 0, 0, 2].iter().for_each(|l| g.round(*l));
        (g.done, g.t.write())
    };
    assert_eq!(run(), run());
}

#[test]
fn it_attacks_waits_for_the_blocks_and_puts_its_spells_away() {
    let mut g = started(60);
    (0..2).for_each(|_| g.round(0));
    g.act(1, A::EndTurn(EndTurn {}));
    let mut stack = 0;
    let mut attacked = false;
    for _ in 0..50 {
        g.horde();
        if g.turn().active == 1 {
            break;
        }
        let v = g.view();
        // It only stops to let the player answer a card, or a phase of the combat.
        let waiting = v
            .objects
            .iter()
            .filter(|o| o.zone == Zone::Stack as i32)
            .count();
        stack += waiting;
        let phase = g.turn().phase();
        assert!(
            waiting == 1 || matches!(phase, Phase::Blockers | Phase::Damage),
            "{phase:?}"
        );
        if phase == Phase::Blockers {
            attacked = true;
            assert!(g.mine(HORDE).iter().all(|o| o.attacking == 1 && o.tapped));
        }
        g.act(1, A::Pass(Pass {}));
    }
    assert!(stack > 0 && attacked);
    assert!(
        g.view()
            .objects
            .iter()
            .all(|o| o.zone != Zone::Stack as i32)
    );
    assert!(
        g.mine(HORDE)
            .iter()
            .all(|o| o.card.as_ref().unwrap().name != "Plague")
    );
}

#[test]
fn a_card_countered_on_the_stack_does_not_stop_it() {
    let mut g = started(60);
    (0..2).for_each(|_| g.round(0));
    g.act(1, A::EndTurn(EndTurn {}));
    g.horde();
    let id = g
        .view()
        .objects
        .iter()
        .find(|o| o.zone == Zone::Stack as i32)
        .unwrap()
        .id;
    g.act(
        1,
        A::Move(Move {
            ids: vec![id],
            to: Zone::Graveyard as i32,
            ..Default::default()
        }),
    );
    g.horde();
    assert_eq!(g.turn().phase(), Phase::Blockers);
}

#[test]
fn unblocked_attackers_cost_it_as_many_cards_once() {
    let mut g = started(60);
    let bear = g
        .view()
        .objects
        .iter()
        .find(|o| o.zone == Zone::Hand as i32)
        .unwrap()
        .id;
    g.act(
        1,
        A::Move(Move {
            ids: vec![bear],
            to: Zone::Battlefield as i32,
            ..Default::default()
        }),
    );
    let bear = g.mine(1)[0].id;
    g.act(
        1,
        A::AddCounters(AddCounters {
            id: bear,
            kind: "+1/+1".into(),
            delta: 1,
        }),
    );
    g.act(
        1,
        A::SetPhase(SetPhase {
            phase: Phase::Attackers as i32,
        }),
    );
    g.act(
        1,
        A::DeclareAttackers(DeclareAttackers {
            attackers: vec![Attacker {
                id: bear,
                seat: HORDE,
            }],
        }),
    );
    for phase in [Phase::Blockers, Phase::Damage] {
        g.act(
            1,
            A::SetPhase(SetPhase {
                phase: phase as i32,
            }),
        );
        g.horde();
    }
    assert_eq!(g.library(), 57);
    g.act(1, A::Chat(Chat { text: "hi".into() }));
    g.horde();
    assert_eq!(g.library(), 57);
}

#[test]
fn it_loses_without_library_nor_creature() {
    let mut g = started(20);
    (0..3).for_each(|_| g.round(0));
    let left = g.library();
    g.act(
        1,
        A::MoveTop(MoveTop {
            count: left,
            to: Zone::Graveyard as i32,
            seat: HORDE,
            ..Default::default()
        }),
    );
    g.horde();
    assert!(!g.t.finished(), "its creatures are still there");
    // No more reinforcements.
    let before = g.mine(HORDE).len();
    g.round(0);
    assert_eq!(g.mine(HORDE).len(), before);
    let ids = g.mine(HORDE).iter().map(|o| o.id).collect();
    g.act(
        1,
        A::Move(Move {
            ids,
            to: Zone::Graveyard as i32,
            ..Default::default()
        }),
    );
    g.horde();
    assert_eq!((g.t.finished(), g.t.winner()), (true, 1));
}

#[test]
fn a_whole_game_is_lost_by_a_player_who_does_nothing() {
    let mut g = started(60);
    let mut rounds = 0;
    while !g.t.finished() {
        rounds += 1;
        assert!(rounds < 40);
        let power: i32 = g
            .mine(HORDE)
            .iter()
            .map(|o| o.card.as_ref().unwrap().power.parse::<i32>().unwrap())
            .sum();
        if g.view().players[0].life <= power {
            g.act(1, A::Concede(Concede {}));
        } else {
            g.round(power);
        }
    }
    assert_eq!(g.t.winner(), HORDE);
    assert!((5..20).contains(&rounds), "{rounds} rounds");
}

#[test]
fn a_horde_facing_a_weak_table_eases_too() {
    let mut g = started(60);
    (0..8).for_each(|_| g.round(0));
    assert_eq!(g.waves().pop().unwrap().0, "ease overrun");
}

#[test]
fn a_memory_it_cannot_read_is_an_error() {
    let g = started(20);
    assert!(think(HORDE, &g.t.view(HORDE), None, b"{").is_err());
    assert!(think(9, &g.t.view(HORDE), None, b"").is_err());
}
