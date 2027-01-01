use crate::common::*;
use mtg_engine::*;
use mtg_proto::game::Zone;

#[test]
fn cr_704_5a_a_player_without_life_loses() {
    let mut g = start();
    let bears = g.bring(ME, "Grizzly Bears", Zone::Battlefield);
    g.set_life(YOU, 2);
    attack(&mut g, &[bears]);
    both_pass(&mut g);
    let events = both_pass(&mut g);
    assert!(events.ends_with(&[Event::Lost(YOU, Loss::Life), Event::Over { winner: ME }]));
    assert!(g.finished() && g.request().is_none());
    assert_eq!(g.winner(), ME);
    assert!(g.answer(ME, &Answer::Play(Play::Pass), &seed(0)).is_err());
}

#[test]
fn cr_104_4a_both_losing_at_once_is_a_draw() {
    let mut g = start();
    g.set_life(ME, 0);
    g.set_life(YOU, -3);
    pass(&mut g);
    assert!(g.finished());
    assert_eq!(g.winner(), 0);
}

#[test]
fn cr_704_5b_drawing_from_an_empty_library_loses() {
    let mut g = start();
    g.empty_library(YOU);
    until(&mut g, YOU, Step::Upkeep);
    assert!(!g.finished(), "an empty library alone is harmless");
    pass(&mut g);
    let events = pass(&mut g);
    assert!(events.contains(&Event::DrewNothing(YOU)));
    assert!(events.contains(&Event::Lost(YOU, Loss::EmptyLibrary)));
    assert_eq!(g.winner(), ME);
}

#[test]
fn cr_704_5f_a_creature_without_toughness_dies() {
    let mut g = start();
    let ghost = g.bring(ME, "Ghost", Zone::Hand);
    until(&mut g, ME, Step::Main1);
    play(&mut g, Play::Cast(ghost));
    both_pass(&mut g);
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Ghost"]);
}

#[test]
fn cr_704_5g_lethal_damage_destroys_and_less_does_not() {
    let mut g = start();
    let giant = g.bring(ME, "Hill Giant", Zone::Battlefield);
    let bears = g.bring(YOU, "Grizzly Bears", Zone::Battlefield);
    attack(&mut g, &[giant]);
    block(&mut g, &[(bears, giant)]);
    assert_eq!(names(&g, 0, Zone::Battlefield), ["Hill Giant"]);
    assert_eq!(names(&g, YOU, Zone::Graveyard), ["Grizzly Bears"]);
}

#[test]
fn cr_704_5j_the_player_keeps_one_of_two_same_legends() {
    let mut g = start();
    let old = g.bring(ME, "Isamaru, Hound of Konda", Zone::Battlefield);
    g.bring(YOU, "Isamaru, Hound of Konda", Zone::Battlefield);
    g.bring(ME, "Plains", Zone::Battlefield);
    let new = g.bring(ME, "Isamaru, Hound of Konda", Zone::Hand);
    until(&mut g, ME, Step::Main1);
    play(&mut g, Play::Cast(new));
    both_pass(&mut g);
    let new = *g.ids(0, Zone::Battlefield).last().unwrap();
    assert_eq!(
        g.request().unwrap(),
        Request {
            seat: ME,
            ask: Ask::Legend(vec![old, new]),
            cancel: false
        }
    );
    for bad in [vec![], vec![old, new], vec![9999]] {
        assert!(refused(&g, Answer::Choose(bad)));
    }
    say(&mut g, Answer::Choose(vec![new]));
    assert!(g.facts(old).is_none() && g.facts(new).is_some());
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Isamaru, Hound of Konda"]);
    assert_eq!((g.step(), g.request().unwrap().seat), (Step::Main1, ME));
}

#[test]
fn cr_704_5j_the_question_comes_back_for_the_next_one() {
    let mut g = start();
    let name = "Isamaru, Hound of Konda";
    g.bring(ME, name, Zone::Battlefield);
    let hand = [0, 1].map(|_| {
        g.bring(ME, "Plains", Zone::Battlefield);
        g.bring(ME, name, Zone::Hand)
    });
    until(&mut g, ME, Step::Main1);
    for card in hand {
        play(&mut g, Play::Cast(card));
        both_pass(&mut g);
        let Ask::Legend(among) = ask(&g) else {
            panic!("{card} is not asked about")
        };
        say(&mut g, Answer::Choose(vec![among[0]]));
    }
    assert_eq!(names(&g, ME, Zone::Graveyard), [name, name]);
}
