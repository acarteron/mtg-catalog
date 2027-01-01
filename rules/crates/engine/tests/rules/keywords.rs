//! Keyword abilities (CR 702), mostly in combat.
use crate::common::*;
use mtg_engine::*;
use mtg_proto::game::Zone;

/// What each of these can block, once all the others attack.
fn blocks(mine: &[&str], yours: &[&str]) -> Vec<Vec<String>> {
    let mut g = rich();
    let a: Vec<Id> = (mine.iter())
        .map(|n| g.bring(ME, n, Zone::Battlefield))
        .collect();
    let b: Vec<Id> = (yours.iter())
        .map(|n| g.bring(YOU, n, Zone::Battlefield))
        .collect();
    blocks_of(&mut g, &a, &b)
}
fn blocks_of(g: &mut Game, a: &[Id], b: &[Id]) -> Vec<Vec<String>> {
    attack(g, a);
    both_pass(g);
    let may = match ask(g) {
        Ask::Blockers { blocks, .. } => blocks,
        _ => vec![], // Nobody can.
    };
    let named = |ids: &[Id]| ids.iter().map(|&id| g.name(id).to_string()).collect();
    b.iter()
        .map(|id| {
            may.iter()
                .find(|(m, _)| m == id)
                .map_or(vec![], |(_, a)| named(a))
        })
        .collect()
}

#[test]
fn evasion_says_who_can_block() {
    // CR 702.9b and 702.17b: flying, reach.
    let all = ["Healer's Hawk", "Mogg Fanatic"];
    let got = blocks(
        &all,
        &["Healer's Hawk", "Thornweald Archer", "Mogg Fanatic"],
    );
    assert_eq!(got, [all.to_vec(), all.to_vec(), vec!["Mogg Fanatic"]]);
    // CR 702.36b: fear. An artifact or a black creature.
    let fear = blocks(
        &["Severed Legion"],
        &["Darksteel Myr", "Typhoid Rats", "Mogg Fanatic"],
    );
    assert_eq!(
        fear,
        [vec!["Severed Legion"], vec!["Severed Legion"], vec![]]
    );
    // CR 702.28b: shadow, both ways.
    let all = ["Soltari Foot Soldier", "Mogg Fanatic"];
    let shadow = blocks(&all, &all);
    assert_eq!(shadow, [vec![all[0]], vec![all[1]]]);
    // CR 702.16f: protection from monocolored.
    let guard = blocks(
        &["Guardian of the Guildpact"],
        &["Mogg Fanatic", "Darksteel Myr", "Slippery Bogle"],
    );
    let yes = vec!["Guardian of the Guildpact"];
    assert_eq!(guard, [vec![], yes.clone(), yes], "no colour, two colours");
    // CR 702.13b: intimidate. An artifact, or a creature that shares a colour.
    let boar = blocks(
        &["Bladetusk Boar"],
        &["Darksteel Myr", "Mogg Fanatic", "Typhoid Rats"],
    );
    let yes = vec!["Bladetusk Boar"];
    assert_eq!(boar, [yes.clone(), yes, vec![]]);
    // CR 702.118b: skulk. Not by a greater power.
    let rats = blocks(&["Rancid Rats"], &["Mogg Fanatic", "Elfhame Wurm"]);
    assert_eq!(rats, [vec!["Rancid Rats"], vec![]]);
    // "can't be blocked".
    assert_eq!(blocks(&["Invisible Stalker"], &["Mogg Fanatic"]), [[""; 0]]);
}

#[test]
fn cr_702_14_landwalk_looks_at_the_lands_of_the_defender() {
    assert_eq!(blocks(&["Dwarven Grunt"], &["Mogg Fanatic"]), [[""; 0]]);
    let mut g = rich();
    for id in g.ids(0, Zone::Battlefield).to_vec() {
        if g.name(id) == "Mountain" && g.facts(id).unwrap().controller == YOU {
            g.destroy(id);
        }
    }
    let a = g.bring(ME, "Dwarven Grunt", Zone::Battlefield);
    let b = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    assert_eq!(blocks_of(&mut g, &[a], &[b]), [["Dwarven Grunt"]]);
}

#[test]
fn cr_702_111_menace_needs_two_blockers() {
    let mut g = rich();
    let pirate = g.bring(ME, "Goblin Trailblazer", Zone::Battlefield);
    let [a, b] = [0, 1].map(|_| g.bring(YOU, "Mogg Fanatic", Zone::Battlefield));
    attack(&mut g, &[pirate]);
    both_pass(&mut g);
    assert!(matches!(ask(&g), Ask::Blockers { crowds, .. } if crowds == [pirate]));
    assert!(refused(&g, Answer::Block(vec![(a, pirate)])));
    say(&mut g, Answer::Block(vec![(a, pirate), (b, pirate)]));
}

#[test]
fn cr_702_3_10_and_20_defender_haste_and_vigilance_at_the_attack() {
    let mut g = rich();
    let wall = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    let wurm = g.bring(ME, "Elfhame Wurm", Zone::Battlefield);
    let courier = g.bring(ME, "Torch Courier", Zone::Hand);
    let rats = g.bring(ME, "Typhoid Rats", Zone::Hand);
    for id in [courier, rats] {
        cast_it(&mut g, id, &[]);
        both_pass(&mut g);
    }
    until(&mut g, ME, Step::Attackers);
    let courier = *g.ids(0, Zone::Battlefield).iter().rev().nth(1).unwrap();
    assert_eq!(ask(&g), Ask::Attackers(vec![wall, wurm, courier]));
    say(&mut g, Answer::Attack(vec![wurm, courier]));
    assert!(!g.facts(wurm).unwrap().tapped && g.facts(courier).unwrap().tapped);
}

#[test]
fn cr_510_4_first_strike_kills_before_the_others_strike() {
    let mut g = rich();
    let wolves = g.bring(ME, "Tundra Wolves", Zone::Battlefield);
    let ace = g.bring(ME, "Fencing Ace", Zone::Battlefield);
    let goblin = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    let fanatic = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    attack(&mut g, &[wolves, ace, goblin]);
    let events = block(&mut g, &[(fanatic, wolves)]);
    assert!(events.contains(&Event::Step(Step::FirstDamage)));
    assert!(g.facts(fanatic).is_none(), "dead already");
    assert_eq!((g.step(), g.life(YOU)), (Step::FirstDamage, 19), "the ace");
    both_pass(&mut g);
    assert_eq!(g.step(), Step::Damage);
    assert_eq!(g.life(YOU), 17, "the ace again, and the goblin");
    assert!(g.facts(wolves).is_some() && g.life(ME) == 20);
}

#[test]
fn cr_510_4_without_first_strike_there_is_one_step() {
    let mut g = rich();
    let a = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    attack(&mut g, &[a]);
    both_pass(&mut g);
    both_pass(&mut g);
    assert_eq!((g.step(), g.life(YOU)), (Step::Damage, 19));
}

#[test]
fn cr_702_7c_first_strike_given_or_lost_between_the_two_steps() {
    // Given double strike after the first step, it strikes in the second one only as it would anyway.
    let mut g = rich();
    let wolves = g.bring(ME, "Tundra Wolves", Zone::Battlefield);
    let goblin = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    attack(&mut g, &[wolves, goblin]);
    both_pass(&mut g);
    both_pass(&mut g);
    assert_eq!((g.step(), g.life(YOU)), (Step::FirstDamage, 19));
    // +3/+3 counts for the second step.
    cast(&mut g, "Giant Growth", &[object(goblin)]);
    both_pass(&mut g);
    both_pass(&mut g);
    assert_eq!((g.step(), g.life(YOU)), (Step::Damage, 15));
}

#[test]
fn cr_702_19_trample_gives_the_player_what_the_blockers_do_not_need() {
    let mut g = rich();
    let wurm = g.bring(ME, "Elfhame Wurm", Zone::Battlefield);
    let a = g.bring(YOU, "Typhoid Rats", Zone::Battlefield);
    let b = g.bring(YOU, "Warren Elder", Zone::Battlefield);
    attack(&mut g, &[wurm]);
    block(&mut g, &[(a, wurm), (b, wurm)]);
    assert_eq!(
        ask(&g),
        Ask::Divide {
            attacker: wurm,
            damage: 5,
            among: vec![(a, 1), (b, 2)],
            player: Some(YOU)
        }
    );
    let you = Target::Player(YOU);
    for bad in [
        vec![(object(a), 1), (object(b), 1), (you, 3)],
        vec![(you, 5)],
        vec![(object(a), 1), (object(b), 2), (you, 3)],
        vec![(object(a), 1), (object(b), 2), (Target::Player(ME), 2)],
    ] {
        assert!(refused(&g, Answer::Divide(bad)));
    }
    let other = g.clone();
    say(
        &mut g,
        Answer::Divide(vec![(object(a), 1), (object(b), 2), (you, 2)]),
    );
    assert_eq!(g.life(YOU), 18);
    assert!(g.facts(a).is_none() && g.facts(b).is_none());
    assert!(g.facts(wurm).is_none(), "deathtouch");
    // Nobody has to trample.
    let mut g = other;
    say(&mut g, Answer::Divide(vec![(object(a), 5)]));
    assert_eq!(g.life(YOU), 20);
}

#[test]
fn cr_702_19e_trample_without_any_blocker_left() {
    let mut g = rich();
    let wurm = g.bring(ME, "Elfhame Wurm", Zone::Battlefield);
    let bogle = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    let [a, b] = [0, 1].map(|_| g.bring(YOU, "Mogg Fanatic", Zone::Battlefield));
    attack(&mut g, &[wurm, bogle]);
    both_pass(&mut g);
    say(&mut g, Answer::Block(vec![(a, wurm), (b, bogle)]));
    pass(&mut g);
    for id in [a, b] {
        play(&mut g, Play::Activate(id, 0));
        say(&mut g, Answer::Target(vec![Target::Player(ME)]));
    }
    both_pass(&mut g);
    both_pass(&mut g);
    assert_eq!(g.life(ME), 18);
    both_pass(&mut g);
    assert_eq!(g.step(), Step::Damage);
    assert_eq!(g.life(YOU), 15, "the wurm only: the goblin stays blocked");
}

#[test]
fn cr_702_2c_deathtouch_makes_one_damage_lethal_even_to_trample_over() {
    let mut g = rich();
    let wurm = g.bring(ME, "Elfhame Wurm", Zone::Battlefield);
    let wall = g.bring(YOU, "Guardian of the Guildpact", Zone::Battlefield);
    let seraph = g.bring(YOU, "Seraph of Dawn", Zone::Battlefield);
    cast(&mut g, "Bladebrand", &[object(wurm)]);
    both_pass(&mut g);
    attack(&mut g, &[wurm]);
    block(&mut g, &[(seraph, wurm)]);
    let you = Target::Player(YOU);
    say(&mut g, Answer::Divide(vec![(object(seraph), 1), (you, 4)]));
    assert_eq!(g.life(YOU), 18, "- 4 + 2 of lifelink");
    assert!(g.facts(seraph).is_none() && g.facts(wall).is_some());
}

#[test]
fn cr_702_15b_lifelink_gains_as_much_as_it_deals() {
    let mut g = rich();
    let hawk = g.bring(ME, "Healer's Hawk", Zone::Battlefield);
    attack(&mut g, &[hawk]);
    both_pass(&mut g);
    both_pass(&mut g);
    assert_eq!((g.life(ME), g.life(YOU)), (21, 19));
}

#[test]
fn cr_702_15b_lifelink_saves_a_player_at_the_last_moment() {
    let mut g = rich();
    g.set_life(ME, 1);
    let seraph = g.bring(ME, "Seraph of Dawn", Zone::Battlefield);
    until(&mut g, YOU, Step::Main1);
    let wurm = g.bring(YOU, "Elfhame Wurm", Zone::Battlefield);
    attack(&mut g, &[wurm]);
    block(&mut g, &[(seraph, wurm)]);
    // 5 damage, 4 of them lethal: one goes through while 2 are gained.
    say(
        &mut g,
        Answer::Divide(vec![(object(seraph), 4), (Target::Player(ME), 1)]),
    );
    assert!(!g.finished());
    assert_eq!(g.life(ME), 2);
}

#[test]
fn cr_702_12_indestructible_survives_damage_and_destruction_but_not_zero_toughness() {
    let mut g = rich();
    let myr = g.bring(YOU, "Darksteel Myr", Zone::Battlefield);
    for name in ["Lightning Bolt", "Murder"] {
        cast(&mut g, name, &[object(myr)]);
        both_pass(&mut g);
        assert!(g.facts(myr).is_some(), "{name}");
    }
    cast(&mut g, "Grasp of Darkness", &[object(myr)]);
    both_pass(&mut g);
    assert!(g.facts(myr).is_none(), "CR 704.5f");
}

#[test]
fn cr_702_11_and_16_hexproof_and_protection_hide_from_targets() {
    let mut g = rich();
    let bogle = g.bring(YOU, "Slippery Bogle", Zone::Battlefield);
    let falcon = g.bring(YOU, "Duskrider Falcon", Zone::Battlefield);
    let guard = g.bring(YOU, "Guardian of the Guildpact", Zone::Battlefield);
    let mut aims = |name| {
        let id = g.bring(ME, name, Zone::Hand);
        play(&mut g, Play::Cast(id));
        let t = targets(&g);
        say(&mut g, Answer::Cancel);
        t
    };
    assert_eq!(aims("Flame Slash"), [object(falcon)]);
    let bolt = aims("Lightning Bolt");
    assert_eq!(
        bolt,
        [object(falcon), Target::Player(ME), Target::Player(YOU)]
    );
    assert!(
        !plays(&g)
            .iter()
            .any(|p| matches!(p, Play::Cast(id) if g.name(*id) == "Murder"))
    );
    // Without a target it reaches them, but the protection prevents its damage (CR 702.16e).
    cast(&mut g, "Fiery Cannonade", &[]);
    both_pass(&mut g);
    assert!(g.facts(bogle).is_none() && g.facts(falcon).is_none());
    assert_eq!(g.facts(guard).unwrap().damage, 0);
    // Its controller can still aim at a creature with hexproof.
    let mine = g.bring(ME, "Slippery Bogle", Zone::Battlefield);
    cast(&mut g, "Giant Growth", &[object(mine)]);
}

#[test]
fn cr_702_8_flash_is_cast_like_an_instant() {
    let mut g = rich();
    let commando = g.bring(YOU, "Cathar Commando", Zone::Hand);
    let hawk = g.bring(YOU, "Healer's Hawk", Zone::Hand);
    pass(&mut g);
    assert!(plays(&g).contains(&Play::Cast(commando)));
    assert!(!plays(&g).contains(&Play::Cast(hawk)));
}

#[test]
fn cr_702_73_a_changeling_is_every_creature_type() {
    let mut g = rich();
    let all = g.bring(ME, "Venomous Changeling", Zone::Battlefield);
    let lord = g.bring(ME, "Skirk Prospector", Zone::Battlefield);
    play(&mut g, Play::Activate(lord, 0));
    assert_eq!(
        ask(&g),
        Ask::Sacrifice {
            among: vec![all, lord],
            count: 1
        },
        "a Goblin"
    );
}

#[test]
fn cr_702_31_horsemanship_and_702_18_shroud() {
    let mut g = rich();
    let goblin = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    let insect = g.bring(ME, "Deadly Insect", Zone::Battlefield);
    let blocker = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    let hare = g.bring(ME, "Riding Red Hare", Zone::Hand);
    play(&mut g, Play::Cast(hare));
    assert_eq!(
        targets(&g),
        [object(goblin), object(blocker)],
        "not even mine"
    );
    say(&mut g, Answer::Target(vec![object(goblin)]));
    both_pass(&mut g);
    let can = blocks_of(&mut g, &[goblin, insect], &[blocker]);
    assert_eq!(can, [["Deadly Insect"]]);
}

#[test]
fn a_filter_compares_the_toughness_of_now() {
    let mut g = rich();
    let wurm = g.bring(YOU, "Elfhame Wurm", Zone::Battlefield);
    let goblin = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    let light = g.bring(ME, "Pillar of Light", Zone::Hand);
    play(&mut g, Play::Cast(light));
    assert_eq!(targets(&g), [object(wurm)], "4 is enough");
    say(&mut g, Answer::Cancel);
    cast(&mut g, "Giant Growth", &[object(goblin)]);
    both_pass(&mut g);
    play(&mut g, Play::Cast(light));
    assert_eq!(targets(&g), [object(wurm), object(goblin)]);
}

#[test]
fn cr_506_4_a_creature_still_blocks_when_the_attacker_is_gone() {
    let mut g = rich();
    let goblin = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    let wolves = g.bring(YOU, "Tundra Wolves", Zone::Battlefield);
    attack(&mut g, &[goblin]);
    both_pass(&mut g);
    say(&mut g, Answer::Block(vec![(wolves, goblin)]));
    play(&mut g, Play::Activate(goblin, 0));
    say(&mut g, Answer::Target(vec![Target::Player(YOU)]));
    both_pass(&mut g);
    both_pass(&mut g);
    assert_eq!(g.step(), Step::FirstDamage, "the wolves still fight");
    until(&mut g, ME, Step::Main2);
}

#[test]
fn cr_702_19b_the_damage_already_marked_counts() {
    let mut g = rich();
    let wurm = g.bring(ME, "Elfhame Wurm", Zone::Battlefield);
    let wall = g.bring(YOU, "Seraph of Dawn", Zone::Battlefield);
    cast(&mut g, "Lightning Bolt", &[object(wall)]);
    both_pass(&mut g);
    attack(&mut g, &[wurm]);
    block(&mut g, &[(wall, wurm)]);
    assert!(matches!(ask(&g), Ask::Divide { among, .. } if among == [(wall, 1)]));
}

#[test]
fn cr_704_3_what_deathtouch_kills_waits_for_the_choice_of_a_legend() {
    let mut g = rich();
    let rats = g.bring(ME, "Typhoid Rats", Zone::Battlefield);
    let wurm = g.bring(YOU, "Elfhame Wurm", Zone::Battlefield);
    attack(&mut g, &[rats]);
    both_pass(&mut g);
    say(&mut g, Answer::Block(vec![(wurm, rats)]));
    let dog = "Isamaru, Hound of Konda";
    pass(&mut g);
    let [a, _] = [0, 1].map(|_| g.bring(ME, dog, Zone::Battlefield));
    pass(&mut g);
    assert!(matches!(ask(&g), Ask::Legend(_)));
    say(&mut g, Answer::Choose(vec![a]));
    assert!(g.facts(wurm).is_none() && g.facts(rats).is_none());
}
