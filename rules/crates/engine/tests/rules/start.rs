use crate::common::*;
use mtg_engine::*;
use mtg_proto::game::Zone;

fn fresh() -> Game {
    Game::new(
        &setup([&[("Forest", 40)], &[("Plains", 40)]], 4),
        &printed(),
    )
    .unwrap()
}

#[test]
fn cr_103_5_the_first_player_declares_first_then_the_mulligans_are_done_together() {
    let mut g = fresh();
    let (first, second) = (g.active(), 3 - g.active());
    assert_eq!(g.request().unwrap().seat, first);
    let hand = g.ids(first, Zone::Hand).to_vec();
    let none = say(&mut g, Answer::Mulligan);
    assert_eq!(
        g.ids(first, Zone::Hand),
        hand,
        "not before the other has spoken"
    );
    assert_eq!(none, []);
    assert_eq!(g.request().unwrap().seat, second);
    let done = say(&mut g, Answer::Mulligan);
    assert!(done.contains(&Event::Mulligan(first)) && done.contains(&Event::Mulligan(second)));
    assert_ne!(g.ids(first, Zone::Hand), hand);
    assert_eq!(g.request().unwrap().seat, first);
}

#[test]
fn cr_103_5_one_card_goes_to_the_bottom_per_mulligan_taken() {
    let mut g = fresh();
    let (first, second) = (g.active(), 3 - g.active());
    say(&mut g, Answer::Mulligan);
    say(&mut g, Answer::Keep(vec![]));
    say(&mut g, Answer::Mulligan); // only the first player is asked now
    let Ask::Mulligan {
        hand,
        bottom,
        again,
    } = ask(&g)
    else {
        panic!()
    };
    assert_eq!(
        (g.request().unwrap().seat, hand.len(), bottom, again),
        (first, 7, 2, true)
    );
    for bad in [
        vec![],
        vec![hand[0]],
        vec![hand[0], hand[0]],
        vec![hand[0], 9999],
    ] {
        assert!(refused(&g, Answer::Keep(bad)));
    }
    say(&mut g, Answer::Keep(hand[..2].to_vec()));
    assert_eq!(g.ids(first, Zone::Hand).len(), 5);
    assert_eq!(g.ids(second, Zone::Hand).len(), 7);
    assert_eq!(g.ids(first, Zone::Library).len(), 35);
    assert_eq!((g.step(), g.turn()), (Step::Upkeep, 1));
}

#[test]
fn cr_103_5_no_mulligan_below_zero_card() {
    let mut g = fresh();
    for _ in 0..7 {
        say(&mut g, Answer::Mulligan);
        if matches!(ask(&g), Ask::Mulligan { bottom: 0, .. }) {
            say(&mut g, Answer::Keep(vec![]));
        }
    }
    let Ask::Mulligan {
        hand,
        bottom,
        again,
    } = ask(&g)
    else {
        panic!()
    };
    assert_eq!((bottom, again), (7, false));
    assert!(refused(&g, Answer::Mulligan));
    say(&mut g, Answer::Keep(hand));
    assert_eq!(g.step(), Step::Upkeep);
}

#[test]
fn cr_103_8a_the_first_player_skips_their_first_draw() {
    let mut g = start();
    until(&mut g, ME, Step::Main1);
    assert_eq!(g.ids(ME, Zone::Hand).len(), 0);
    until(&mut g, YOU, Step::Main1);
    assert_eq!(g.ids(YOU, Zone::Hand).len(), 1);
    until(&mut g, ME, Step::Main1);
    assert_eq!(g.ids(ME, Zone::Hand).len(), 1);
}

#[test]
fn cr_104_3a_a_player_may_concede_at_any_time() {
    let g = fresh();
    for seat in [ME, YOU] {
        let (after, events) = g.answer(seat, &Answer::Concede, &seed(0)).unwrap();
        assert!(after.finished() && after.request().is_none());
        assert_eq!(after.winner(), 3 - seat);
        assert!(events.contains(&Event::Lost(seat, Loss::Conceded)));
        assert!(after.answer(3 - seat, &Answer::Concede, &seed(0)).is_err());
    }
    assert!(g.answer(3, &Answer::Concede, &seed(0)).is_err());
    assert!(g.answer(0, &Answer::Concede, &seed(0)).is_err());
}

#[test]
fn only_the_player_who_is_asked_may_answer() {
    let g = start();
    assert_eq!(g.request().unwrap().seat, ME);
    assert!(g.answer(YOU, &Answer::Play(Play::Pass), &seed(0)).is_err());
    assert!(refused(&g, Answer::Attack(vec![])), "another question");
    assert!(
        g.answer(ME, &Answer::Play(Play::Pass), &[1, 2]).is_err(),
        "a bad seed"
    );
}
