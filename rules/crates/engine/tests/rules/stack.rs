//! Spells and abilities: announcing, paying, targets, resolving (CR 601, 602, 608).
use crate::common::*;
use mtg_engine::*;
use mtg_proto::game::Zone;

const ME_T: Target = Target::Player(ME);
const YOU_T: Target = Target::Player(YOU);

fn hand(g: &Game, seat: Seat) -> usize {
    g.ids(seat, Zone::Hand).len()
}
fn stack(g: &Game) -> Vec<String> {
    names(g, 0, Zone::Stack)
}
fn can(g: &Game, p: Play) -> bool {
    plays(g).contains(&p)
}

#[test]
fn cr_608_2_an_instant_does_its_effect_then_goes_to_the_graveyard() {
    let mut g = rich();
    cast(&mut g, "Lightning Bolt", &[YOU_T]);
    assert_eq!(
        (stack(&g), g.life(YOU)),
        (vec!["Lightning Bolt".into()], 20)
    );
    let events = both_pass(&mut g);
    assert!(
        events.contains(&Event::Damage {
            source: g
                .ids(0, Zone::Stack)
                .first()
                .copied()
                .unwrap_or(source(&events)),
            target: YOU_T,
            amount: 3,
            combat: false
        })
    );
    assert_eq!(g.life(YOU), 17);
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Lightning Bolt"]);
}
fn source(events: &[Event]) -> Id {
    (events.iter())
        .find_map(|e| match e {
            Event::Damage { source, .. } => Some(*source),
            _ => None,
        })
        .unwrap()
}

#[test]
fn cr_601_2_nothing_happens_until_the_whole_play_is_announced() {
    let mut g = rich();
    let before = g.view(YOU);
    let bolt = g.bring(ME, "Lightning Bolt", Zone::Hand);
    let with_card = g.view(YOU);
    assert_ne!(before, with_card);
    let events = play(&mut g, Play::Cast(bolt));
    assert!(events.is_empty());
    assert_eq!(g.view(YOU), with_card, "the other player sees nothing yet");
    let r = g.request().unwrap();
    assert!(r.cancel && r.seat == ME);
    for bad in [
        vec![],
        vec![YOU_T, ME_T],
        vec![object(bolt)],
        vec![object(g.ids(0, Zone::Battlefield)[0])],
    ] {
        assert!(refused(&g, Answer::Target(bad)));
    }
    say(&mut g, Answer::Cancel);
    assert!(can(&g, Play::Cast(bolt)));
    assert!(refused(&g, Answer::Cancel), "nothing to take back");
}

#[test]
fn cr_405_5_the_last_one_resolves_first_and_a_counterspell_stops_it() {
    let mut g = rich();
    let bolt = cast(&mut g, "Lightning Bolt", &[YOU_T]);
    pass(&mut g);
    let counter = cast(&mut g, "Counterspell", &[object(bolt)]);
    pass(&mut g);
    // The first player answers again.
    cast(&mut g, "Counterspell", &[object(counter)]);
    assert_eq!(
        stack(&g),
        ["Lightning Bolt", "Counterspell", "Counterspell"]
    );
    both_pass(&mut g);
    assert_eq!(stack(&g), ["Lightning Bolt"]);
    both_pass(&mut g);
    assert_eq!(g.life(YOU), 17);

    let bolt = cast(&mut g, "Lightning Bolt", &[YOU_T]);
    pass(&mut g);
    cast(&mut g, "Counterspell", &[object(bolt)]);
    let events = both_pass(&mut g);
    assert!(events.contains(&Event::Countered(bolt)));
    assert!(stack(&g).is_empty());
    assert_eq!(g.life(YOU), 17);
}

#[test]
fn a_filter_chooses_the_spells_to_counter() {
    let mut g = rich();
    let bolt = cast(&mut g, "Lightning Bolt", &[YOU_T]);
    pass(&mut g);
    let scatter = g.bring(YOU, "Essence Scatter", Zone::Hand);
    assert!(!can(&g, Play::Cast(scatter)), "not a creature");
    cast(&mut g, "Dispel", &[object(bolt)]);
}

#[test]
fn cr_115_5_and_113_an_ability_is_not_a_spell() {
    let mut g = rich();
    let fanatic = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    play(&mut g, Play::Activate(fanatic, 0));
    say(&mut g, Answer::Target(vec![YOU_T]));
    pass(&mut g);
    let counter = g.bring(YOU, "Counterspell", Zone::Hand);
    assert!(!can(&g, Play::Cast(counter)));
}

#[test]
fn cr_608_2b_a_spell_whose_only_target_is_gone_does_nothing() {
    let mut g = rich();
    let fanatic = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    let snag = cast(&mut g, "Vapor Snag", &[object(fanatic)]);
    pass(&mut g);
    play(&mut g, Play::Activate(fanatic, 0));
    say(&mut g, Answer::Target(vec![ME_T]));
    assert!(g.facts(fanatic).is_none(), "sacrificed as a cost");
    both_pass(&mut g);
    assert_eq!(g.life(ME), 19, "the ability lives without its source");
    let events = both_pass(&mut g);
    assert!(events.contains(&Event::Fizzled(snag)));
    assert_eq!(g.life(YOU), 20, "not even the loss of life");
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Vapor Snag"]);
}

#[test]
fn cr_608_2b_hexproof_gained_in_response_makes_the_target_illegal() {
    let mut g = rich();
    let hawk = g.bring(YOU, "Healer's Hawk", Zone::Battlefield);
    cast(&mut g, "Flame Slash", &[object(hawk)]);
    pass(&mut g);
    cast(&mut g, "Shore Up", &[object(hawk)]);
    both_pass(&mut g);
    assert_eq!((g.power(hawk), g.toughness(hawk)), (2, 2));
    both_pass(&mut g);
    assert!(g.facts(hawk).is_some());
}

#[test]
fn cr_608_2b_the_targets_still_legal_are_affected() {
    let mut g = rich();
    let fanatic = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    let ace = g.bring(YOU, "Fencing Ace", Zone::Battlefield);
    let shot = g.bring(ME, "Dual Shot", Zone::Hand);
    play(&mut g, Play::Cast(shot));
    assert!(refused(&g, Answer::Target(vec![object(ace), object(ace)])));
    say(&mut g, Answer::Target(vec![object(fanatic), object(ace)]));
    pass(&mut g);
    play(&mut g, Play::Activate(fanatic, 0));
    say(&mut g, Answer::Target(vec![ME_T]));
    both_pass(&mut g);
    both_pass(&mut g);
    assert!(g.facts(ace).is_none());
}

#[test]
fn up_to_two_targets_may_be_none() {
    let mut g = rich();
    let dread = g.bring(ME, "Feeling of Dread", Zone::Hand);
    // Without any creature, there is nothing to ask.
    cast_it(&mut g, dread, &[]);
    let events = both_pass(&mut g);
    assert!(!events.iter().any(|e| matches!(e, Event::Fizzled(_))));
}

#[test]
fn cr_602_2_an_ability_with_tap_waits_for_the_creature_to_be_settled() {
    let mut g = rich();
    let old = g.bring(ME, "Prodigal Pyromancer", Zone::Battlefield);
    let new = g.bring(ME, "Prodigal Pyromancer", Zone::Hand);
    cast_it(&mut g, new, &[]);
    both_pass(&mut g);
    let new = *g.ids(0, Zone::Battlefield).last().unwrap();
    assert!(can(&g, Play::Activate(old, 0)) && !can(&g, Play::Activate(new, 0)));
    play(&mut g, Play::Activate(old, 0));
    say(&mut g, Answer::Target(vec![YOU_T]));
    assert!(g.facts(old).unwrap().tapped && !can(&g, Play::Activate(old, 0)));
    assert!(g.is_ability(g.ids(0, Zone::Stack)[0]));
    assert_eq!(g.aims(g.ids(0, Zone::Stack)[0]), [YOU_T]);
    both_pass(&mut g);
    assert_eq!(g.life(YOU), 19);
    // Haste (CR 702.10c).
    cast(&mut g, "Assault Strobe", &[object(new)]);
    both_pass(&mut g);
    assert!(!can(&g, Play::Activate(new, 0)));
}

#[test]
fn cr_608_2c_draw_then_discard_sees_the_new_card() {
    let mut g = rich();
    let looter = g.bring(ME, "Merfolk Looter", Zone::Battlefield);
    g.bring(ME, "Lonely Sandbar", Zone::Hand);
    let n = hand(&g, ME);
    play(&mut g, Play::Activate(looter, 0));
    both_pass(&mut g);
    let Ask::Discard { hand: cards, count } = ask(&g) else {
        panic!("{:?}", ask(&g))
    };
    assert_eq!(
        (cards.len(), count, g.request().unwrap().cancel),
        (n + 1, 1, false)
    );
    assert!(refused(&g, Answer::Choose(vec![])));
    say(&mut g, Answer::Choose(vec![cards[n]]));
    assert_eq!(hand(&g, ME), n);
    assert!(stack(&g).is_empty());
    assert_eq!(g.request().unwrap().seat, ME);
}

#[test]
fn cr_702_34_flashback_is_cast_from_the_graveyard_then_exiled() {
    let mut g = rich();
    let think = g.bring(ME, "Think Twice", Zone::Graveyard);
    let bolt = g.bring(ME, "Lightning Bolt", Zone::Graveyard);
    assert!(can(&g, Play::Cast(think)) && !can(&g, Play::Cast(bolt)));
    let n = hand(&g, ME);
    cast_it(&mut g, think, &[]);
    both_pass(&mut g);
    assert_eq!(hand(&g, ME), n + 1);
    assert_eq!(names(&g, ME, Zone::Exile), ["Think Twice"]);
    // Countered, it is exiled too.
    let analysis = g.bring(ME, "Deep Analysis", Zone::Graveyard);
    let on_stack = cast_it(&mut g, analysis, &[ME_T]);
    assert_eq!(g.life(ME), 17, "a part of its cost");
    pass(&mut g);
    cast(&mut g, "Counterspell", &[object(on_stack)]);
    both_pass(&mut g);
    assert_eq!(names(&g, ME, Zone::Exile), ["Think Twice", "Deep Analysis"]);
}

#[test]
fn cr_119_4_life_that_one_does_not_have_cannot_be_paid() {
    let mut g = rich();
    let analysis = g.bring(ME, "Deep Analysis", Zone::Graveyard);
    g.set_life(ME, 2);
    assert!(!can(&g, Play::Cast(analysis)));
    g.set_life(ME, 3);
    assert!(can(&g, Play::Cast(analysis)));
}

#[test]
fn cr_702_29_cycling_discards_the_card_to_draw_another() {
    let mut g = rich();
    let bar = g.bring(ME, "Lonely Sandbar", Zone::Hand);
    let n = hand(&g, ME);
    play(&mut g, Play::Activate(bar, 0));
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Lonely Sandbar"]);
    assert_eq!((hand(&g, ME), stack(&g).len()), (n - 1, 1));
    both_pass(&mut g);
    assert_eq!(hand(&g, ME), n);
}

#[test]
fn cr_614_12_some_lands_enter_tapped() {
    let mut g = rich();
    let lake = g.bring(ME, "Highland Lake", Zone::Hand);
    play(&mut g, Play::Land(lake));
    let lake = *g.ids(0, Zone::Battlefield).last().unwrap();
    assert!(g.facts(lake).unwrap().tapped);
}

#[test]
fn cr_601_2b_an_additional_cost_is_chosen_before_anything_is_paid() {
    let mut g = rich();
    let rites = g.bring(ME, "Village Rites", Zone::Hand);
    assert!(!can(&g, Play::Cast(rites)), "no creature to sacrifice");
    let a = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    let b = g.bring(ME, "Healer's Hawk", Zone::Battlefield);
    g.bring(YOU, "Healer's Hawk", Zone::Battlefield);
    let n = hand(&g, ME);
    play(&mut g, Play::Cast(rites));
    assert_eq!(
        ask(&g),
        Ask::Sacrifice {
            among: vec![a, b],
            count: 1
        }
    );
    say(&mut g, Answer::Choose(vec![b]));
    assert!(g.facts(b).is_none() && stack(&g) == ["Village Rites"]);
    both_pass(&mut g);
    assert_eq!(hand(&g, ME), n + 1);
}

#[test]
fn cr_605_3b_a_mana_ability_does_not_use_the_stack() {
    let mut g = rich();
    let pet = g.bring(ME, "Blood Pet", Zone::Battlefield);
    play(&mut g, Play::Activate(pet, 0));
    assert!(stack(&g).is_empty());
    assert_eq!(g.pool(ME), [Colour::B]);
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Blood Pet"]);
}

#[test]
fn cr_602_5d_as_a_sorcery() {
    let mut g = rich();
    let mechan = g.bring(ME, "Zookeeper Mechan", Zone::Battlefield);
    assert!(can(&g, Play::Activate(mechan, 0)));
    cast(&mut g, "Lightning Bolt", &[YOU_T]);
    assert!(
        !can(&g, Play::Activate(mechan, 0)),
        "the stack is not empty"
    );
}

#[test]
fn what_is_tapped_as_a_cost_does_not_pay_the_mana_of_the_same_cost() {
    let mut g = rich();
    let capsule = g.bring(ME, "Executioner's Capsule", Zone::Battlefield);
    let goblin = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    play(&mut g, Play::Activate(capsule, 0));
    say(&mut g, Answer::Target(vec![object(goblin)]));
    both_pass(&mut g);
    assert!(g.facts(goblin).is_none());

    // One land, and a mana rock that could pay the rest but for its own {T}.
    let mut g = start();
    g.bring(ME, "Mountain", Zone::Battlefield);
    let rock = g.bring(ME, "Tapping Rock", Zone::Battlefield);
    assert!(!can(&g, Play::Activate(rock, 0)));
    g.bring(ME, "Mountain", Zone::Battlefield);
    play(&mut g, Play::Activate(rock, 0));
    let field = g.ids(0, Zone::Battlefield);
    assert!(
        field.iter().all(|&id| g.facts(id).unwrap().tapped),
        "both lands"
    );
    assert!(g.pool(ME).is_empty());
}

#[test]
fn cr_514_2_a_pump_lasts_until_end_of_turn_and_ends_with_the_damage() {
    let mut g = rich();
    let hawk = g.bring(ME, "Healer's Hawk", Zone::Battlefield);
    cast(&mut g, "Giant Growth", &[object(hawk)]);
    both_pass(&mut g);
    assert_eq!((g.power(hawk), g.toughness(hawk)), (4, 4));
    cast(&mut g, "Lightning Bolt", &[object(hawk)]);
    both_pass(&mut g);
    until(&mut g, YOU, Step::Upkeep);
    assert_eq!((g.power(hawk), g.toughness(hawk)), (1, 1));
    assert_eq!(g.facts(hawk).unwrap().damage, 0);
}

#[test]
fn cr_514_3a_a_death_in_the_cleanup_step_gives_priority_then_another_cleanup() {
    let mut g = start();
    let ghost = g.bring(ME, "Ghost", Zone::Battlefield);
    g.change(ghost, Change::Pump(0, 2));
    until(&mut g, ME, Step::Cleanup);
    assert!(g.facts(ghost).is_none(), "its effect ended");
    assert_eq!(g.request().unwrap().seat, ME);
    let events = both_pass(&mut g);
    assert!(events.contains(&Event::Step(Step::Cleanup)));
    assert_eq!((g.active(), g.step()), (YOU, Step::Upkeep));
}

#[test]
fn cr_611_2c_a_mass_pump_only_affects_what_was_there() {
    let mut g = rich();
    let elder = g.bring(ME, "Warren Elder", Zone::Battlefield);
    play(&mut g, Play::Activate(elder, 0));
    both_pass(&mut g);
    let late = g.bring(ME, "Healer's Hawk", Zone::Battlefield);
    assert_eq!((g.power(elder), g.power(late)), (3, 1));
}

#[test]
fn cr_400_7_a_creature_that_left_is_another_one_when_it_comes_back() {
    let mut g = rich();
    let hawk = g.bring(ME, "Healer's Hawk", Zone::Battlefield);
    cast(&mut g, "Giant Growth", &[object(hawk)]);
    both_pass(&mut g);
    cast(&mut g, "Cloudshift", &[object(hawk)]);
    both_pass(&mut g);
    let new = *g.ids(0, Zone::Battlefield).last().unwrap();
    assert_eq!((g.name(new), g.power(new)), ("Healer's Hawk", 1));
    assert!(g.facts(hawk).is_none() && names(&g, ME, Zone::Exile).is_empty());
    until(&mut g, ME, Step::Attackers);
}

#[test]
fn cr_608_2h_its_controller_is_the_last_known_one() {
    let mut g = rich();
    let myr = g.bring(YOU, "Darksteel Myr", Zone::Battlefield);
    let hawk = g.bring(YOU, "Healer's Hawk", Zone::Battlefield);
    cast(&mut g, "Vapor Snag", &[object(hawk)]);
    both_pass(&mut g);
    assert_eq!((g.life(YOU), g.life(ME)), (19, 20));
    // Its controller gains life although it is not destroyed.
    cast(&mut g, "Nature's Claim", &[object(myr)]);
    both_pass(&mut g);
    assert_eq!((g.life(YOU), g.facts(myr).is_some()), (23, true));
}

#[test]
fn cr_701_14_a_fight_needs_both_creatures() {
    let mut g = rich();
    let wurm = g.bring(ME, "Elfhame Wurm", Zone::Battlefield);
    let rats = g.bring(YOU, "Typhoid Rats", Zone::Battlefield);
    let fanatic = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    cast(&mut g, "Prey Upon", &[object(wurm), object(fanatic)]);
    pass(&mut g);
    play(&mut g, Play::Activate(fanatic, 0));
    say(&mut g, Answer::Target(vec![ME_T]));
    both_pass(&mut g);
    both_pass(&mut g);
    assert_eq!(g.facts(wurm).unwrap().damage, 0);
    cast(&mut g, "Prey Upon", &[object(wurm), object(rats)]);
    both_pass(&mut g);
    assert!(g.facts(wurm).is_none() && g.facts(rats).is_none());
}

#[test]
fn cr_700_2_a_mode_is_chosen_among_the_ones_that_have_targets() {
    let mut g = rich();
    let blast = g.bring(ME, "Blue Elemental Blast", Zone::Hand);
    assert!(!can(&g, Play::Cast(blast)));
    let red = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    g.bring(YOU, "Kobolds of Kher Keep", Zone::Battlefield);
    play(&mut g, Play::Cast(blast));
    assert_eq!(ask(&g), Ask::Mode(vec![1]));
    assert!(refused(&g, Answer::Mode(0)));
    say(&mut g, Answer::Mode(1));
    assert_eq!(targets(&g).len(), 2, "red without a red mana symbol");
    say(&mut g, Answer::Target(vec![object(red)]));
    both_pass(&mut g);
    assert!(g.facts(red).is_none());
}

#[test]
fn cr_701_22_scry_puts_cards_back_unseen_by_the_other_player() {
    let mut g = rich();
    let library = g.ids(ME, Zone::Library).len();
    cast(&mut g, "Preordain", &[]);
    both_pass(&mut g);
    let Ask::Scry(cards) = ask(&g) else { panic!() };
    assert_eq!(cards, g.ids(ME, Zone::Library)[..2]);
    let seen = |g: &Game, seat| {
        let objects = g.view(seat).objects;
        cards
            .iter()
            .all(|id| objects.iter().any(|o| o.id == *id && o.card.is_some()))
    };
    assert!(seen(&g, ME) && !seen(&g, YOU));
    let scry = |top: &[Id], bottom: &[Id]| Answer::Scry {
        top: top.to_vec(),
        bottom: bottom.to_vec(),
    };
    assert!(refused(&g, scry(&cards[..1], &[])));
    assert!(refused(&g, scry(&cards, &cards[..1])));
    let (first, second) = (g.name(cards[0]).to_string(), g.name(cards[1]).to_string());
    say(&mut g, scry(&[cards[1]], &[cards[0]]));
    let names = names(&g, ME, Zone::Library);
    assert_eq!(names.last().unwrap(), &first);
    assert_eq!(
        names.len(),
        library - 2,
        "Preordain itself, then a card drawn"
    );
    let drawn = *g.ids(ME, Zone::Hand).last().unwrap();
    assert_eq!(g.name(drawn), second);
}

#[test]
fn cr_101_4_each_player_chooses_then_all_is_sacrificed() {
    let mut g = rich();
    let [a, _b] = [0, 1].map(|_| g.bring(ME, "Mogg Fanatic", Zone::Battlefield));
    let [_c, d] = [0, 1].map(|_| g.bring(YOU, "Mogg Fanatic", Zone::Battlefield));
    cast(&mut g, "Innocent Blood", &[]);
    both_pass(&mut g);
    assert_eq!(g.request().unwrap().seat, ME);
    say(&mut g, Answer::Choose(vec![a]));
    assert!(g.facts(a).is_some(), "not before the other has chosen");
    assert_eq!(g.request().unwrap().seat, YOU);
    say(&mut g, Answer::Choose(vec![d]));
    assert!(g.facts(a).is_none() && g.facts(d).is_none());
    // With a single creature there is nothing to ask.
    cast(&mut g, "Diabolic Edict", &[YOU_T]);
    both_pass(&mut g);
    assert!(g.facts(_c).is_none());
}

#[test]
fn an_ability_may_work_from_the_graveyard() {
    let mut g = rich();
    let skeleton = g.bring(ME, "Sanitarium Skeleton", Zone::Graveyard);
    let specimen = g.bring(ME, "Persistent Specimen", Zone::Graveyard);
    play(&mut g, Play::Activate(skeleton, 0));
    both_pass(&mut g);
    assert!(names(&g, ME, Zone::Hand).contains(&"Sanitarium Skeleton".into()));
    play(&mut g, Play::Activate(specimen, 0));
    both_pass(&mut g);
    let back = *g.ids(0, Zone::Battlefield).last().unwrap();
    assert!(g.name(back) == "Persistent Specimen" && g.facts(back).unwrap().tapped);
    let raise = g.bring(ME, "Raise Dead", Zone::Hand);
    assert!(!can(&g, Play::Cast(raise)), "no creature card there");
}

#[test]
fn a_fog_prevents_the_combat_damage_of_the_turn() {
    let mut g = rich();
    let wurm = g.bring(ME, "Elfhame Wurm", Zone::Battlefield);
    attack(&mut g, &[wurm]);
    cast(&mut g, "Fog", &[]);
    both_pass(&mut g);
    until(&mut g, ME, Step::Main2);
    assert_eq!(g.life(YOU), 20);
    cast(&mut g, "Lightning Bolt", &[YOU_T]);
    both_pass(&mut g);
    assert_eq!(g.life(YOU), 17, "only combat damage");
    until(&mut g, YOU, Step::Main1);
    until(&mut g, ME, Step::Main1);
    attack(&mut g, &[wurm]);
    both_pass(&mut g);
    both_pass(&mut g);
    assert_eq!(g.life(YOU), 12);
}

#[test]
fn a_creature_kept_tapped_skips_one_untap_step() {
    let mut g = rich();
    let wurm = g.bring(YOU, "Elfhame Wurm", Zone::Battlefield);
    cast(&mut g, "Crippling Chill", &[object(wurm)]);
    both_pass(&mut g);
    until(&mut g, YOU, Step::Main1);
    assert!(g.facts(wurm).unwrap().tapped);
    until(&mut g, ME, Step::Main1);
    until(&mut g, YOU, Step::Main1);
    assert!(!g.facts(wurm).unwrap().tapped);
}

#[test]
fn cant_block_this_turn() {
    let mut g = rich();
    let fanatic = g.bring(ME, "Mogg Fanatic", Zone::Battlefield);
    let wurm = g.bring(YOU, "Elfhame Wurm", Zone::Battlefield);
    cast(&mut g, "Renegade Tactics", &[object(wurm)]);
    both_pass(&mut g);
    attack(&mut g, &[fanatic]);
    both_pass(&mut g);
    assert!(matches!(ask(&g), Ask::Priority(_)), "nobody can block");
}

#[test]
fn cr_608_2n_a_spell_that_exiles_itself_stays_exiled() {
    let mut g = rich();
    let bolt = g.bring(ME, "Lightning Bolt", Zone::Graveyard);
    cast(&mut g, "Flood of Recollection", &[object(bolt)]);
    both_pass(&mut g);
    assert_eq!(names(&g, ME, Zone::Exile), ["Flood of Recollection"]);
    assert!(names(&g, ME, Zone::Hand).contains(&"Lightning Bolt".into()));
}

#[test]
fn a_player_may_lose_in_the_middle_of_a_resolution_question() {
    let mut g = rich();
    let looter = g.bring(ME, "Merfolk Looter", Zone::Battlefield);
    g.bring(ME, "Lonely Sandbar", Zone::Hand);
    play(&mut g, Play::Activate(looter, 0));
    both_pass(&mut g);
    assert!(matches!(ask(&g), Ask::Discard { .. }));
    let (next, _) = g.answer(YOU, &Answer::Concede, &seed(1)).unwrap();
    next.check();
    assert_eq!(next.winner(), ME);
}

#[test]
fn what_is_already_paid_cannot_be_chosen_again() {
    let mut g = start();
    let altar = g.bring(ME, "Odd Altar", Zone::Battlefield);
    assert!(
        !can(&g, Play::Activate(altar, 0)),
        "itself, and nothing else"
    );
    let other = g.bring(ME, "Manalith", Zone::Battlefield);
    play(&mut g, Play::Activate(altar, 0));
    assert!(matches!(ask(&g), Ask::Sacrifice { among, .. } if among == [other]));

    let mut g = rich();
    let thrill = g.bring(ME, "Thrill of Possibility", Zone::Hand);
    assert!(!can(&g, Play::Cast(thrill)), "no other card to discard");
    let bolt = g.bring(ME, "Lightning Bolt", Zone::Hand);
    play(&mut g, Play::Cast(thrill));
    assert_eq!(
        ask(&g),
        Ask::Discard {
            hand: vec![bolt],
            count: 1
        }
    );
    say(&mut g, Answer::Choose(vec![bolt]));
    assert_eq!(names(&g, ME, Zone::Graveyard), ["Lightning Bolt"]);
}

#[test]
fn cr_602_5_an_ability_once_each_turn_or_only_in_the_turn_of_its_player() {
    let mut g = rich();
    let censor = g.bring(ME, "Dai Li Censor", Zone::Battlefield);
    let goblins = [0, 1].map(|_| g.bring(ME, "Mogg Fanatic", Zone::Battlefield));
    play(&mut g, Play::Activate(censor, 0));
    say(&mut g, Answer::Choose(vec![goblins[0]]));
    both_pass(&mut g);
    assert!(!can(&g, Play::Activate(censor, 0)));
    until(&mut g, YOU, Step::Upkeep);
    pass(&mut g);
    assert!(can(&g, Play::Activate(censor, 0)), "another turn");

    let mut g = rich();
    let mage = g.bring(ME, "Zuran Enchanter", Zone::Battlefield);
    assert!(can(&g, Play::Activate(mage, 0)));
    until(&mut g, YOU, Step::Upkeep);
    pass(&mut g);
    assert!(!can(&g, Play::Activate(mage, 0)));
}

#[test]
fn a_target_is_mine_or_another_when_the_card_says_so() {
    let mut g = rich();
    let courier = g.bring(ME, "Torch Courier", Zone::Battlefield);
    assert!(!can(&g, Play::Activate(courier, 0)), "another creature");
    let yours = g.bring(YOU, "Mogg Fanatic", Zone::Battlefield);
    play(&mut g, Play::Activate(courier, 0));
    assert_eq!(targets(&g), [object(yours)]);
    say(&mut g, Answer::Cancel);
    let shift = g.bring(ME, "Cloudshift", Zone::Hand);
    play(&mut g, Play::Cast(shift));
    assert_eq!(targets(&g), [object(courier)], "a creature you control");
    say(&mut g, Answer::Cancel);
    let raise = g.bring(ME, "Raise Dead", Zone::Hand);
    g.bring(YOU, "Mogg Fanatic", Zone::Graveyard);
    assert!(!can(&g, Play::Cast(raise)), "from your graveyard");
}
