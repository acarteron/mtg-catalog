use crate::common::*;
use mtg_engine::*;
use mtg_proto::game::Zone;

fn divide(parts: &[(Id, u32)]) -> Answer {
    Answer::Divide(parts.iter().map(|&(id, n)| (object(id), n)).collect())
}

#[test]
fn cr_508_1_attackers_are_untapped_creatures_that_were_there_when_the_turn_began() {
    let mut g = start();
    let bears = g.bring(ME, "Grizzly Bears", Zone::Battlefield);
    let elves = g.bring(ME, "Llanowar Elves", Zone::Battlefield);
    g.bring(ME, "Forest", Zone::Battlefield);
    let yours = g.bring(YOU, "Hill Giant", Zone::Battlefield);
    let new = g.bring(ME, "Memnite", Zone::Hand);
    until(&mut g, ME, Step::Main1);
    play(&mut g, Play::Mana(elves, Colour::G));
    play(&mut g, Play::Cast(new));
    both_pass(&mut g);
    until(&mut g, ME, Step::Attackers);
    assert_eq!(ask(&g), Ask::Attackers(vec![bears]));
    for bad in [vec![elves], vec![yours], vec![bears, bears], vec![9999]] {
        assert!(refused(&g, Answer::Attack(bad)));
    }
    let events = say(&mut g, Answer::Attack(vec![bears]));
    assert!(events.contains(&Event::Tapped(bears)), "CR 508.1f");
    assert_eq!(g.facts(bears).unwrap().attacking, YOU);
    assert_eq!(g.request().unwrap().seat, ME, "CR 508.2");
}

#[test]
fn cr_510_1b_an_unblocked_creature_damages_the_player() {
    let mut g = start();
    let bears = g.bring(ME, "Grizzly Bears", Zone::Battlefield);
    attack(&mut g, &[bears]);
    let events = both_pass(&mut g);
    assert!(events.contains(&Event::Step(Step::Blockers)));
    both_pass(&mut g);
    assert_eq!((g.step(), g.life(YOU), g.life(ME)), (Step::Damage, 18, 20));
    until(&mut g, ME, Step::Main2);
    assert_eq!(g.facts(bears).unwrap().attacking, 0, "CR 511.3");
}

#[test]
fn cr_509_1_blockers_are_untapped_creatures_each_blocking_one_attacker() {
    let mut g = start();
    let a = g.bring(ME, "Grizzly Bears", Zone::Battlefield);
    let b = g.bring(ME, "Hill Giant", Zone::Battlefield);
    let home = g.bring(ME, "Egg", Zone::Battlefield);
    let giant = g.bring(YOU, "Hill Giant", Zone::Battlefield);
    let elves = g.bring(YOU, "Llanowar Elves", Zone::Battlefield);
    attack(&mut g, &[a, b]);
    pass(&mut g);
    play(&mut g, Play::Mana(elves, Colour::G));
    both_pass(&mut g);
    assert_eq!(
        g.request().unwrap(),
        Request {
            seat: YOU,
            ask: Ask::Blockers {
                blocks: vec![(giant, vec![a, b])],
                crowds: vec![]
            },
            cancel: false
        }
    );
    for bad in [
        vec![(elves, a)],
        vec![(giant, home)],
        vec![(giant, a), (giant, b)],
        vec![(home, a)],
        vec![(a, giant)],
    ] {
        assert!(refused(&g, Answer::Block(bad)));
    }
    say(&mut g, Answer::Block(vec![(giant, a)]));
    assert!(!g.facts(giant).unwrap().tapped, "blocking does not tap");
}

#[test]
fn cr_510_2_combat_damage_is_dealt_at_the_same_time() {
    let mut g = start();
    let a = g.bring(ME, "Hill Giant", Zone::Battlefield);
    let b = g.bring(YOU, "Hill Giant", Zone::Battlefield);
    attack(&mut g, &[a]);
    block(&mut g, &[(b, a)]);
    assert_eq!(g.life(YOU), 20, "blocked");
    assert!(g.ids(0, Zone::Battlefield).is_empty());
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Hill Giant"]);
    assert_eq!(names(&g, YOU, Zone::Graveyard), ["Hill Giant"]);
}

#[test]
fn cr_510_1c_the_damage_is_divided_among_several_blockers_as_the_attacker_likes() {
    let mut g = start();
    let wurm = g.bring(ME, "Craw Wurm", Zone::Battlefield);
    let giant = g.bring(YOU, "Hill Giant", Zone::Battlefield);
    let bears = g.bring(YOU, "Grizzly Bears", Zone::Battlefield);
    attack(&mut g, &[wurm]);
    block(&mut g, &[(giant, wurm), (bears, wurm)]);
    assert_eq!(
        g.request().unwrap(),
        Request {
            seat: ME,
            ask: Ask::Divide {
                attacker: wurm,
                damage: 6,
                among: vec![(giant, 3), (bears, 2)],
                player: None
            },
            cancel: false
        }
    );
    for bad in [
        vec![],
        vec![(giant, 5)],
        vec![(giant, 7)],
        vec![(giant, 3), (wurm, 3)],
        vec![(giant, 3), (giant, 3)],
        vec![(giant, u32::MAX), (bears, 7)],
    ] {
        assert!(refused(&g, divide(&bad)));
    }
    // Free division: no creature has to receive lethal damage before the next one.
    say(&mut g, divide(&[(giant, 2), (bears, 4)]));
    assert_eq!(g.facts(giant).unwrap().damage, 2);
    assert_eq!(names(&g, YOU, Zone::Graveyard), ["Grizzly Bears"]);
    assert_eq!(
        names(&g, ME, Zone::Graveyard),
        ["Craw Wurm"],
        "3 + 2 damage"
    );
}

#[test]
fn cr_510_1a_a_creature_without_power_deals_nothing() {
    let mut g = start();
    let egg = g.bring(ME, "Egg", Zone::Battlefield);
    let a = g.bring(YOU, "Egg", Zone::Battlefield);
    let b = g.bring(YOU, "Hill Giant", Zone::Battlefield);
    attack(&mut g, &[egg]);
    let events = block(&mut g, &[(a, egg), (b, egg)]);
    let damage = events.iter().filter(|e| matches!(e, Event::Damage { .. }));
    assert_eq!(
        damage.count(),
        1,
        "nothing to divide, and the other egg does nothing"
    );
}

#[test]
fn cr_514_2_damage_wears_off_at_the_end_of_the_turn() {
    let mut g = start();
    let bears = g.bring(ME, "Grizzly Bears", Zone::Battlefield);
    let giant = g.bring(YOU, "Hill Giant", Zone::Battlefield);
    attack(&mut g, &[bears]);
    block(&mut g, &[(giant, bears)]);
    assert_eq!(g.facts(giant).unwrap().damage, 2);
    until(&mut g, ME, Step::End);
    assert_eq!(g.facts(giant).unwrap().damage, 2);
    until(&mut g, YOU, Step::Upkeep);
    assert_eq!(g.facts(giant).unwrap().damage, 0);
}

#[test]
fn cr_509_1h_a_blocked_creature_stays_blocked_when_its_blocker_is_gone() {
    let mut g = start();
    let bears = g.bring(ME, "Grizzly Bears", Zone::Battlefield);
    let giant = g.bring(YOU, "Hill Giant", Zone::Battlefield);
    attack(&mut g, &[bears]);
    both_pass(&mut g);
    say(&mut g, Answer::Block(vec![(giant, bears)]));
    g.destroy(giant);
    both_pass(&mut g);
    assert_eq!((g.step(), g.life(YOU)), (Step::Damage, 20));
}
