use crate::common::*;
use mtg_engine::*;
use mtg_proto::engine::Pile;
use mtg_proto::game::{Card, Mulligan, Zone};

fn why(names: &[&str]) -> Vec<(String, String)> {
    let deck: Vec<(&str, u32)> = names.iter().map(|n| (*n, 10)).collect();
    match Game::new(&setup([&deck, &[("Forest", 40)]], 1), &printed()) {
        Ok(_) => vec![],
        Err(CannotStart::Cards(c)) => c.into_iter().map(|u| (u.name, u.why)).collect(),
        Err(e) => panic!("{e:?}"),
    }
}

#[test]
fn a_deck_is_refused_with_the_name_of_each_card_not_played_in_full() {
    assert_eq!(
        why(&[
            "Forest",
            "Grizzly Bears",
            "Sol Ring",
            "Serra Angel",
            "Counterspell"
        ]),
        []
    );
    let bad = [
        "Fireball",          // X
        "Nonsense",          // a power that is not a number
        "Two Friends",       // the second target is not the first one
        "Kind Stone",        // a mana ability that does something else
        "Ballad",            // a legendary sorcery: CR 205.4e
        "Guttersnipe",       // a trigger
        "Lightning Greaves", // an equipment
        "Electrickery",      // overload
        "Fireblast",         // another way to pay
    ];
    let refused = why(&[&["Forest"], &bad[..]].concat());
    let names: Vec<&str> = refused.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, bad);
    assert!(
        refused.iter().all(|(_, why)| !why.is_empty()),
        "{refused:?}"
    );
}

#[test]
fn a_card_without_its_text_is_refused() {
    let mut texts = printed();
    texts.remove("id Forest");
    let r = Game::new(&setup([&[("Forest", 40)], &[("Plains", 40)]], 1), &texts);
    match r {
        Err(CannotStart::Cards(c)) => assert_eq!(c[0].name, "nom de Forest"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_sideboard_may_hold_anything() {
    let mut s = setup([&[("Forest", 40)], &[("Plains", 40)]], 1);
    s.seats[0].piles.push(Pile {
        card: Some(Card {
            scryfall_id: "id Guttersnipe".into(),
            ..Default::default()
        }),
        count: 4,
        zone: Zone::Sideboard as i32,
    });
    assert!(Game::new(&s, &printed()).is_ok());
    s.seats[0].piles.last_mut().unwrap().zone = Zone::Command as i32;
    assert!(Game::new(&s, &printed()).is_err(), "no commander yet");
}

#[test]
fn a_setup_that_the_engine_does_not_follow_is_refused() {
    let good = || setup([&[("Forest", 40)], &[("Plains", 40)]], 1);
    let refused = |s| matches!(Game::new(&s, &printed()), Err(CannotStart::Setup(_)));
    let mut s = good();
    s.seats.push(s.seats[0].clone());
    assert!(refused(s), "three players");
    let mut s = good();
    s.seats[1].automatic = true;
    assert!(refused(s), "a horde");
    let mut s = good();
    s.mulligan = Mulligan::Paris as i32;
    assert!(refused(s), "another mulligan");
    let mut s = good();
    s.rules_profile = "m20".into();
    assert!(refused(s), "blockers were ordered");
    let mut s = good();
    s.rules_profile = "fdn".into();
    assert!(!refused(s));
}
