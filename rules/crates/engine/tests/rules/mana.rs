use crate::common::*;
use Colour::*;
use mtg_engine::*;
use mtg_proto::game::Zone;

/// The lands of ME in their main phase, and a card in hand.
fn with(lands: &[&str], card: &str) -> (Game, Vec<Id>, Id) {
    let mut g = start();
    let ids = lands
        .iter()
        .map(|l| g.bring(ME, l, Zone::Battlefield))
        .collect();
    let card = g.bring(ME, card, Zone::Hand);
    until(&mut g, ME, Step::Main1);
    (g, ids, card)
}
fn castable(lands: &[&str], card: &str) -> bool {
    let (g, _, id) = with(lands, card);
    let listed = plays(&g).contains(&Play::Cast(id));
    assert_eq!(listed, !refused(&g, Answer::Play(Play::Cast(id))));
    listed
}

#[test]
fn cr_601_2_a_spell_needs_all_its_mana() {
    assert!(!castable(&[], "Grizzly Bears"));
    assert!(!castable(&["Forest"], "Grizzly Bears"));
    assert!(castable(&["Forest", "Mountain"], "Grizzly Bears"));
    assert!(
        !castable(&["Mountain", "Mountain"], "Grizzly Bears"),
        "no green"
    );
    assert!(castable(&[], "Memnite"), "it costs nothing");
}

#[test]
fn cr_107_4_each_symbol_is_paid_with_what_it_accepts() {
    // Each source gives one mana: the only good sharing must be found.
    assert!(castable(&["Savannah", "Forest"], "Watchwolf"));
    assert!(castable(&["Forest", "Savannah"], "Watchwolf"));
    assert!(!castable(&["Forest", "Forest"], "Watchwolf"));
    assert!(castable(&["Mana Confluence Copy", "Savannah"], "Watchwolf"));
    assert!(
        castable(&["Savannah", "Tropical Island"], "Watchwolf"),
        "it takes the green"
    );
    assert!(castable(&["Forest", "Plains"], "Hybrid Bears"));
    assert!(!castable(&["Forest", "Mountain"], "Hybrid Bears"));
    assert!(castable(&["Wastes", "Forest"], "Waste Walker"));
    assert!(
        !castable(&["Forest", "Forest"], "Waste Walker"),
        "{{C}} is not generic"
    );
    assert!(
        !castable(&["Mana Confluence Copy", "Forest"], "Waste Walker"),
        "not a colour"
    );
    assert!(castable(&["Brushland Copy", "Forest"], "Waste Walker"));
}

#[test]
fn paying_taps_exactly_what_is_needed_and_spares_what_is_useful() {
    let (mut g, lands, bears) = with(
        &[
            "Llanowar Elves",
            "Mana Confluence Copy",
            "Savannah",
            "Forest",
            "Mountain",
        ],
        "Grizzly Bears",
    );
    play(&mut g, Play::Cast(bears));
    let tapped: Vec<bool> = lands.iter().map(|&l| g.facts(l).unwrap().tapped).collect();
    assert_eq!(tapped, [false, false, false, true, true]);
    assert_eq!(g.pool(ME), vec![]);
}

#[test]
fn cr_605_3_mana_comes_at_once_and_is_spent_first() {
    let (mut g, lands, bears) = with(&["Forest", "Savannah", "Mountain"], "Grizzly Bears");
    play(&mut g, Play::Mana(lands[1], W));
    assert_eq!(g.pool(ME), [W]);
    assert!(g.ids(0, Zone::Stack).is_empty());
    assert!(
        refused(&g, Answer::Play(Play::Mana(lands[1], G))),
        "already tapped"
    );
    assert!(
        refused(&g, Answer::Play(Play::Mana(lands[0], R))),
        "not its colour"
    );
    play(&mut g, Play::Cast(bears));
    assert_eq!(g.pool(ME), vec![]);
    assert!(g.facts(lands[0]).unwrap().tapped && !g.facts(lands[2]).unwrap().tapped);
}

#[test]
fn cr_500_5_unspent_mana_is_lost_at_the_end_of_the_step() {
    let (mut g, lands, _) = with(&["Forest"], "Egg");
    play(&mut g, Play::Mana(lands[0], G));
    pass(&mut g);
    assert_eq!(g.pool(ME), [G], "not when passing");
    let events = pass(&mut g);
    assert!(events.contains(&Event::ManaLost(ME)) && !events.contains(&Event::ManaLost(YOU)));
    assert_eq!(g.pool(ME), vec![]);
}

#[test]
fn cr_302_6_a_creature_cannot_tap_for_mana_the_turn_it_comes() {
    let (mut g, _, elves) = with(&["Forest"], "Llanowar Elves");
    play(&mut g, Play::Cast(elves));
    both_pass(&mut g);
    let elves = *g.ids(0, Zone::Battlefield).last().unwrap();
    let gives = |g: &Game| plays(g).contains(&Play::Mana(elves, G));
    assert!(!gives(&g));
    until(&mut g, YOU, Step::Upkeep);
    pass(&mut g);
    assert!(!gives(&g), "the turn of the other player is not enough");
    until(&mut g, ME, Step::Upkeep);
    assert!(gives(&g));
}

#[test]
fn cr_302_6_what_is_not_a_creature_gives_its_mana_at_once() {
    let (mut g, _, stone) = with(&["Forest", "Forest", "Forest"], "Manalith");
    play(&mut g, Play::Cast(stone));
    both_pass(&mut g);
    let stone = *g.ids(0, Zone::Battlefield).last().unwrap();
    let colours: Vec<Play> = [W, U, B, R, G].map(|c| Play::Mana(stone, c)).to_vec();
    assert_eq!(plays(&g)[1..], colours);
}
