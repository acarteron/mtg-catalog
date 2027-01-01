use crate::common::*;
use mtg_engine::*;
use mtg_proto::game::Zone;

#[test]
fn cr_500_the_steps_follow_each_other_and_each_player_gets_priority_in_each() {
    let mut g = start();
    let mut seen = vec![];
    while g.turn() < 2 || g.step() != Step::Draw {
        seen.push((g.turn(), g.step(), g.request().unwrap().seat));
        pass(&mut g);
    }
    use Step::*;
    // No attacker: no blockers and no damage (CR 508.8), but the attackers step itself exists.
    let steps = [
        Upkeep,
        Draw,
        Main1,
        BeginCombat,
        Attackers,
        EndCombat,
        Main2,
        End,
    ];
    let mut expected: Vec<_> = steps
        .iter()
        .flat_map(|&s| [(1, s, ME), (1, s, YOU)])
        .collect();
    expected.extend([(2, Upkeep, YOU), (2, Upkeep, ME)]);
    assert_eq!(seen, expected);
}

#[test]
fn cr_117_3c_a_player_keeps_priority_after_acting() {
    let mut g = start();
    let bears = g.bring(ME, "Memnite", Zone::Hand);
    let land = g.bring(ME, "Forest", Zone::Hand);
    until(&mut g, ME, Step::Main1);
    play(&mut g, Play::Land(land));
    assert_eq!(g.request().unwrap().seat, ME);
    play(&mut g, Play::Cast(bears));
    assert_eq!(g.request().unwrap().seat, ME);
    assert_eq!(g.ids(0, Zone::Stack).len(), 1);
}

#[test]
fn cr_117_4_the_top_of_the_stack_resolves_when_both_pass_in_a_row() {
    let mut g = start();
    let egg = g.bring(ME, "Egg", Zone::Hand);
    until(&mut g, ME, Step::Main1);
    pass(&mut g);
    assert_eq!(g.request().unwrap().seat, YOU);
    pass(&mut g);
    assert_eq!(g.step(), Step::BeginCombat, "empty stack: the phase ends");

    until(&mut g, ME, Step::Main2);
    play(&mut g, Play::Cast(egg));
    pass(&mut g);
    assert_eq!(g.ids(0, Zone::Stack).len(), 1);
    pass(&mut g);
    assert!(g.ids(0, Zone::Stack).is_empty());
    assert_eq!(names(&g, 0, Zone::Battlefield), ["Egg"]);
    // CR 117.3b: then the active player, in the same phase.
    assert_eq!((g.step(), g.request().unwrap().seat), (Step::Main2, ME));
}

#[test]
fn cr_117_4_an_action_between_two_passes_starts_over() {
    let mut g = start();
    let forest = g.bring(YOU, "Forest", Zone::Battlefield);
    until(&mut g, ME, Step::Main1);
    pass(&mut g);
    play(&mut g, Play::Mana(forest, Colour::G));
    pass(&mut g);
    assert_eq!((g.step(), g.request().unwrap().seat), (Step::Main1, ME));
}

#[test]
fn cr_307_creatures_are_cast_in_a_main_phase_of_their_player_with_an_empty_stack() {
    let mut g = start();
    let a = g.bring(ME, "Memnite", Zone::Hand);
    let b = g.bring(ME, "Egg", Zone::Hand);
    let yours = g.bring(YOU, "Egg", Zone::Hand);
    let may = |g: &Game, id| plays(g).contains(&Play::Cast(id));
    assert!(!may(&g, a), "upkeep");
    assert!(refused(&g, Answer::Play(Play::Cast(a))));
    until(&mut g, ME, Step::Main1);
    assert!(may(&g, a) && may(&g, b));
    play(&mut g, Play::Cast(a));
    assert!(!may(&g, b), "the stack is not empty");
    pass(&mut g);
    assert!(!may(&g, yours), "not the turn of this player");
}

#[test]
fn cr_305_2_one_land_per_turn_without_the_stack() {
    let mut g = start();
    let (a, b) = (
        g.bring(ME, "Forest", Zone::Hand),
        g.bring(ME, "Plains", Zone::Hand),
    );
    let yours = g.bring(YOU, "Plains", Zone::Hand);
    assert!(!plays(&g).contains(&Play::Land(a)), "upkeep");
    until(&mut g, ME, Step::Main1);
    play(&mut g, Play::Land(a));
    assert_eq!(names(&g, 0, Zone::Battlefield), ["Forest"]);
    assert!(!plays(&g).contains(&Play::Land(b)));
    pass(&mut g);
    assert!(!plays(&g).contains(&Play::Land(yours)));
    until(&mut g, ME, Step::Main2);
    assert!(!plays(&g).contains(&Play::Land(b)), "the same turn");
    until(&mut g, YOU, Step::Main1);
    play(&mut g, Play::Land(yours));
    until(&mut g, ME, Step::Main1);
    play(&mut g, Play::Land(b));
}

#[test]
fn cr_502_3_the_active_player_untaps_what_they_control() {
    let mut g = start();
    let mine = g.bring(ME, "Forest", Zone::Battlefield);
    let yours = g.bring(YOU, "Forest", Zone::Battlefield);
    play(&mut g, Play::Mana(mine, Colour::G));
    pass(&mut g);
    play(&mut g, Play::Mana(yours, Colour::G));
    until(&mut g, YOU, Step::Upkeep);
    assert!(g.facts(mine).unwrap().tapped && !g.facts(yours).unwrap().tapped);
    until(&mut g, ME, Step::Upkeep);
    assert!(!g.facts(mine).unwrap().tapped);
}

#[test]
fn cr_514_1_the_active_player_discards_down_to_seven() {
    let mut g = start();
    for name in [
        "Forest", "Plains", "Mountain", "Egg", "Memnite", "Ghost", "Manalith", "Wastes", "Savannah",
    ] {
        g.bring(ME, name, Zone::Hand);
        g.bring(YOU, name, Zone::Hand);
    }
    until(&mut g, ME, Step::Cleanup);
    let Ask::Discard { hand, count } = ask(&g) else {
        panic!()
    };
    assert_eq!((g.request().unwrap().seat, hand.len(), count), (ME, 9, 2));
    for bad in [
        vec![],
        vec![hand[0]],
        vec![hand[0], hand[0]],
        hand[..3].to_vec(),
    ] {
        assert!(refused(&g, Answer::Choose(bad)));
    }
    say(&mut g, Answer::Choose(hand[3..5].to_vec()));
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Egg", "Memnite"]);
    assert_eq!(g.ids(YOU, Zone::Hand).len(), 9, "only the active player");
    assert_eq!((g.turn(), g.active(), g.step()), (2, YOU, Step::Upkeep));
}
