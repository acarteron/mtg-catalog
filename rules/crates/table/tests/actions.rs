mod common;
use common::*;
use mtg_proto::game::{command::Action as A, *};
use mtg_table::Table;

#[test]
fn a_game_starts_shuffled_with_seven_cards_and_the_seed_decides() {
    let t = start();
    t.check();
    let v = t.view(1);
    assert_eq!(
        (v.players[0].life, v.players[1].name.as_str(), t.seq()),
        (20, "Player 2", 0)
    );
    assert_eq!(
        (
            zone(&v, 1, HAND).count,
            zone(&v, 1, LIB).count,
            zone(&v, 1, SIDE).count
        ),
        (7, 33, 2)
    );
    assert_eq!(t.write(), start().write());
    let mut other = setup(40, Mulligan::London);
    other.seed = seed(2);
    assert_ne!(t.write(), Table::new(&other).unwrap().write());
    let names: Vec<_> = hand(&t, 1).iter().map(|&i| name(&v, i)).collect();
    assert_ne!(names, (0..7).map(|i| format!("p1c{i}")).collect::<Vec<_>>());
}

#[test]
fn a_bad_setup_is_refused() {
    let with = |f: fn(&mut mtg_proto::engine::Setup)| {
        let mut s = setup(40, Mulligan::London);
        f(&mut s);
        Table::new(&s).is_err()
    };
    assert!(with(|s| s.seed.truncate(16)));
    assert!(with(|s| s.seats.truncate(1)));
    assert!(with(|s| s.seats[0].piles[0].zone = HAND));
    assert!(with(|s| s.seats[0].piles[0].count = 5000));
    assert!(with(|s| s.seats[0].piles[0].card = None));
    assert!(with(|s| s.mulligan = 0));
}

#[test]
fn drawing_shows_the_card_to_its_player_only() {
    let mut t = start();
    let before = t.clone();
    let h = act(&mut t, 2, A::Draw(Draw { count: 2 }));
    assert_eq!(
        (t.seq(), h.kind(), h.motions.len()),
        (1, happened::Kind::Draw, 2)
    );
    let (theirs, mine) = (
        Table::event(&before, &t, &h, 2),
        Table::event(&before, &t, &h, 1),
    );
    assert_eq!(theirs.objects.len(), 2);
    assert!(
        theirs
            .objects
            .iter()
            .all(|o| o.card.is_some() && h.motions.iter().any(|m| m.to_id == o.id))
    );
    // The other player learns two numbers.
    assert!(mine.objects.is_empty() && mine.gone.is_empty());
    assert!(
        mine.happened
            .as_ref()
            .unwrap()
            .motions
            .iter()
            .all(|m| m.from_id == 0 && m.to_id == 0 && m.owner == 2)
    );
    assert_eq!(
        mine.zones
            .iter()
            .map(|z| (z.seat, z.zone, z.count, z.ids.len()))
            .collect::<Vec<_>>(),
        [(2, LIB, 31, 0), (2, HAND, 9, 0)]
    );
    let bytes = mtg_proto::Message::encode_to_vec(&mine);
    assert!(
        !bytes.windows(3).any(|w| w == b"p2c"),
        "a name of the other deck leaked"
    );
    assert_eq!(
        refused(&t, 1, A::Draw(Draw { count: 34 })),
        ErrorCode::Illegal
    );
    assert_eq!(
        refused(&t, 1, A::Draw(Draw { count: 0 })),
        ErrorCode::Illegal
    );
}

#[test]
fn a_card_changes_identity_with_its_zone() {
    let mut t = start();
    let id = hand(&t, 1)[0];
    let h = act(
        &mut t,
        1,
        A::Move(Move {
            ids: vec![id],
            to: FIELD,
            x: 300,
            y: 700,
            tapped: true,
            ..Default::default()
        }),
    );
    let new = h.motions[0].to_id;
    assert_ne!(new, id);
    let o = object(&t.view(2), new).unwrap();
    assert_eq!(
        (o.x, o.y, o.tapped, o.controller, o.zone),
        (300, 700, true, 1, FIELD)
    );
    assert_eq!(refused(&t, 1, to(&[id], GRAVE)), ErrorCode::UnknownObject);
    // Its state does not follow it.
    let grave = act(&mut t, 1, to(&[new], GRAVE)).motions[0].to_id;
    let o = object(&t.view(2), grave).unwrap();
    assert_eq!((o.x, o.tapped, o.zone), (0, false, GRAVE));
}

#[test]
fn players_act_on_their_own_things_only_and_learn_nothing_by_trying() {
    let mut t = start();
    let theirs = play(&mut t, 2);
    for a in [
        to(&[theirs], GRAVE),
        A::Tap(Tap {
            ids: vec![theirs],
            tapped: true,
        }),
        A::MarkDamage(MarkDamage {
            id: theirs,
            delta: 1,
        }),
    ] {
        assert_eq!(refused(&t, 1, a), ErrorCode::NotYours);
    }
    // A hidden card and no card give the same answer.
    let hidden = hand(&t, 2)[0];
    let tell = |id| t.act(1, &to(&[id], FIELD), &seed(1)).unwrap_err();
    assert_eq!(
        (tell(hidden).code, tell(hidden).message),
        (tell(99_999).code, tell(99_999).message)
    );
    // Nor can one take a card of one's own library without looking.
    let next = t
        .act(1, &A::Draw(Draw { count: 1 }), &seed(1))
        .unwrap()
        .1
        .motions[0]
        .from_id;
    assert_eq!(refused(&t, 1, to(&[next], HAND)), ErrorCode::UnknownObject);
    assert_eq!(refused(&t, 3, A::Pass(Pass {})), ErrorCode::Illegal);
}

#[test]
fn a_refused_action_changes_nothing_even_halfway() {
    let mut t = start();
    let id = play(&mut t, 1);
    let before = t.write();
    assert_eq!(
        refused(&t, 1, to(&[id, 99_999], GRAVE)),
        ErrorCode::UnknownObject
    );
    assert_eq!(refused(&t, 1, to(&[id, id], GRAVE)), ErrorCode::Illegal);
    assert_eq!(refused(&t, 1, to(&[], GRAVE)), ErrorCode::Illegal);
    assert_eq!(refused(&t, 1, to(&[id], 0)), ErrorCode::Illegal);
    assert_eq!(refused(&t, 1, to(&[id], 77)), ErrorCode::Illegal);
    assert_eq!(t.write(), before);
}

#[test]
fn looking_reordering_and_the_bottom_of_the_library() {
    let mut t = start();
    act(&mut t, 1, A::Look(Look { count: 3 }));
    let v = t.view(1);
    let top = zone(&v, 1, LIB).ids;
    assert_eq!(top.len(), 3);
    assert!(
        zone(&t.view(2), 1, LIB).ids.is_empty(),
        "the other player sees none of them"
    );
    let names: Vec<_> = top.iter().map(|&i| name(&v, i)).collect();
    // First under the library, then the two others on top in the other order.
    act(
        &mut t,
        1,
        A::Move(Move {
            ids: vec![top[0]],
            to: LIB,
            bottom: true,
            ..Default::default()
        }),
    );
    act(&mut t, 1, to(&[top[2], top[1]], LIB));
    let drawn = act(&mut t, 1, A::Draw(Draw { count: 2 }));
    let v = t.view(1);
    assert_eq!(
        drawn
            .motions
            .iter()
            .map(|m| name(&v, m.to_id))
            .collect::<Vec<_>>(),
        [names[2].clone(), names[1].clone()]
    );
    act(&mut t, 1, A::Look(Look { count: 0 }));
    let v = t.view(1);
    let all = zone(&v, 1, LIB).ids;
    assert_eq!(
        (all.len(), name(&v, *all.last().unwrap())),
        (31, names[0].clone())
    );
    // Shuffling hides everything again, under new identities.
    act(&mut t, 1, A::Shuffle(Shuffle {}));
    assert!(zone(&t.view(1), 1, LIB).ids.is_empty());
    act(&mut t, 1, A::Look(Look { count: 0 }));
    assert!(
        zone(&t.view(1), 1, LIB)
            .ids
            .iter()
            .all(|i| !all.contains(i))
    );
    act(&mut t, 1, A::Conceal(Conceal {}));
    assert!(zone(&t.view(1), 1, LIB).ids.is_empty());
}

#[test]
fn revealing_shows_to_everyone_until_concealed_or_moved() {
    let mut t = start();
    let ids = hand(&t, 1);
    act(
        &mut t,
        1,
        A::Reveal(Reveal {
            ids: ids[1..3].to_vec(),
        }),
    );
    let seen = |t: &Table| {
        zone(&t.view(2), 1, HAND)
            .ids
            .into_iter()
            .filter(|&i| i != 0)
            .collect::<Vec<_>>()
    };
    assert_eq!(seen(&t), ids[1..3]);
    assert!(name(&t.view(2), ids[1]).starts_with("p1c"));
    act(&mut t, 1, to(&[ids[1]], LIB));
    assert_eq!(seen(&t), [ids[2]]);
    act(&mut t, 1, A::Conceal(Conceal {}));
    assert!(seen(&t).is_empty());
    assert_eq!(hand(&t, 1).len(), 6);
}

#[test]
fn face_down_cards_are_known_to_their_controller() {
    let mut t = start();
    let id = hand(&t, 1)[0];
    let id = act(
        &mut t,
        1,
        A::Move(Move {
            ids: vec![id],
            to: FIELD,
            face_down: true,
            ..Default::default()
        }),
    )
    .motions[0]
        .to_id;
    assert!(object(&t.view(1), id).unwrap().card.is_some());
    let o = object(&t.view(2), id).unwrap();
    assert!(o.card.is_none() && o.face_down);
    assert_eq!(refused(&t, 2, A::Copy(Copy { id })), ErrorCode::Illegal);
    act(
        &mut t,
        1,
        A::TurnOver(TurnOver {
            id,
            face_down: false,
            turned: true,
        }),
    );
    let o = object(&t.view(2), id).unwrap();
    assert!(o.card.is_some() && o.turned && !o.face_down);
    let other = hand(&t, 1)[0];
    let bad = A::Move(Move {
        ids: vec![other],
        to: GRAVE,
        face_down: true,
        ..Default::default()
    });
    assert_eq!(refused(&t, 1, bad), ErrorCode::Illegal);
    // Exiled from the library without looking: its owner may look at it.
    let h = act(
        &mut t,
        1,
        A::MoveTop(MoveTop {
            seat: 0,
            count: 1,
            to: EXILE,
            face_down: true,
        }),
    );
    assert!(
        object(&t.view(2), h.motions[0].to_id)
            .unwrap()
            .card
            .is_none()
    );
}

#[test]
fn tapping_counters_and_life() {
    let mut t = start();
    let (a, b) = (play(&mut t, 1), play(&mut t, 1));
    act(
        &mut t,
        1,
        A::Tap(Tap {
            ids: vec![a, b],
            tapped: true,
        }),
    );
    act(
        &mut t,
        1,
        A::AddCounters(AddCounters {
            id: a,
            kind: "+1/+1".into(),
            delta: 2,
        }),
    );
    act(&mut t, 1, A::MarkDamage(MarkDamage { id: a, delta: 3 }));
    act(
        &mut t,
        1,
        A::Place(Place {
            id: a,
            x: 1000,
            y: 0,
        }),
    );
    let o = object(&t.view(2), a).unwrap();
    assert_eq!(
        (o.tapped, &o.counters, o.damage, o.x, o.y),
        (true, &counters("+1/+1", 2), 3, 1000, 0)
    );
    act(
        &mut t,
        1,
        A::AddCounters(AddCounters {
            id: a,
            kind: "+1/+1".into(),
            delta: -2,
        }),
    );
    act(&mut t, 1, A::UntapAll(UntapAll {}));
    let o = object(&t.view(2), a).unwrap();
    assert!(!o.tapped && o.counters.is_empty());
    act(&mut t, 1, A::ChangeLife(ChangeLife { delta: -23 }));
    act(
        &mut t,
        1,
        A::AddCounters(AddCounters {
            id: 0,
            kind: "poison".into(),
            delta: 1,
        }),
    );
    let p = &t.view(2).players[0];
    assert_eq!((p.life, &p.counters), (-3, &counters("poison", 1)));
    let add = |id, kind: &str, delta| {
        A::AddCounters(AddCounters {
            id,
            kind: kind.into(),
            delta,
        })
    };
    for bad in [
        add(a, "+1/+1", -1),
        add(a, "", 1),
        add(a, &"x".repeat(41), 1),
        add(a, "a", 1_000_001),
        add(a, "a", 0),
    ] {
        assert_eq!(refused(&t, 1, bad), ErrorCode::Illegal);
    }
    for bad in [
        A::MarkDamage(MarkDamage { id: a, delta: -4 }),
        A::Place(Place {
            id: a,
            x: 1001,
            y: 0,
        }),
        A::ChangeLife(ChangeLife { delta: i32::MIN }),
    ] {
        assert_eq!(refused(&t, 1, bad), ErrorCode::Illegal);
    }
}

#[test]
fn attachments_follow_the_table() {
    let mut t = start();
    let (aura, bear, other) = (play(&mut t, 1), play(&mut t, 1), play(&mut t, 2));
    act(&mut t, 1, A::Attach(Attach { id: aura, to: bear }));
    assert_eq!(
        refused(&t, 1, A::Attach(Attach { id: bear, to: aura })),
        ErrorCode::Illegal
    );
    assert_eq!(
        refused(&t, 1, A::Attach(Attach { id: aura, to: aura })),
        ErrorCode::Illegal
    );
    act(&mut t, 1, to(&[bear], GRAVE));
    assert_eq!(object(&t.view(1), aura).unwrap().attached_to, 0);
    act(
        &mut t,
        1,
        A::Attach(Attach {
            id: aura,
            to: other,
        }),
    );
    act(&mut t, 1, A::Attach(Attach { id: aura, to: 0 }));
    assert_eq!(object(&t.view(1), aura).unwrap().attached_to, 0);
}

#[test]
fn tokens_and_copies_cease_to_exist_outside_the_battlefield() {
    let mut t = start();
    let make = |count, name: &str| {
        A::CreateToken(CreateToken {
            name: name.into(),
            type_line: "Token Creature".into(),
            power: "1".into(),
            toughness: "1".into(),
            count,
            x: 1,
            y: 2,
        })
    };
    let made = act(&mut t, 1, make(3, "Goblin"));
    assert_eq!(made.motions.len(), 3);
    let id = made.motions[0].to_id;
    assert!(object(&t.view(2), id).unwrap().token);
    let copy = act(&mut t, 2, A::Copy(Copy { id })).motions[0].to_id;
    let o = object(&t.view(1), copy).unwrap();
    assert_eq!(
        (o.controller, o.token, o.card.unwrap().name.as_str()),
        (2, true, "Goblin")
    );
    let h = act(&mut t, 1, to(&[id], HAND));
    assert_eq!(
        (h.motions[0].to_id, zone(&t.view(1), 1, HAND).count),
        (0, 7)
    );
    for bad in [
        make(0, "Goblin"),
        make(51, "Goblin"),
        make(1, ""),
        make(1, &"x".repeat(101)),
    ] {
        assert_eq!(refused(&t, 1, bad), ErrorCode::Illegal);
    }
}

#[test]
fn control_can_be_given_and_taken_back_by_the_owner() {
    let mut t = start();
    let id = play(&mut t, 1);
    act(&mut t, 1, A::GiveControl(GiveControl { id, seat: 2 }));
    act(
        &mut t,
        2,
        A::Tap(Tap {
            ids: vec![id],
            tapped: true,
        }),
    );
    let grave = act(&mut t, 2, to(&[id], GRAVE)).motions[0].to_id;
    let o = object(&t.view(1), grave).unwrap();
    assert_eq!((o.owner, o.controller), (1, 1));
    assert!(zone(&t.view(1), 1, GRAVE).ids.contains(&grave));
    let id = play(&mut t, 1);
    act(&mut t, 1, A::GiveControl(GiveControl { id, seat: 2 }));
    act(&mut t, 1, A::GiveControl(GiveControl { id, seat: 1 }));
    assert_eq!(object(&t.view(2), id).unwrap().controller, 1);
    assert_eq!(
        refused(&t, 1, A::GiveControl(GiveControl { id, seat: 3 })),
        ErrorCode::Illegal
    );
}

#[test]
fn turns_and_combat() {
    let mut t = start();
    let first = t.view(1).turn.unwrap().active;
    let second = 3 - first;
    let (attacker, blocker) = (play(&mut t, first), play(&mut t, second));
    assert_eq!(
        refused(&t, second, A::EndTurn(EndTurn {})),
        ErrorCode::Illegal
    );
    assert_eq!(
        refused(&t, first, A::SetPhase(SetPhase { phase: 0 })),
        ErrorCode::Illegal
    );
    act(
        &mut t,
        first,
        A::SetPhase(SetPhase {
            phase: Phase::Attackers as i32,
        }),
    );
    let attack = |id, seat| {
        A::DeclareAttackers(DeclareAttackers {
            attackers: vec![Attacker { id, seat }],
        })
    };
    let block = |id, attacker| {
        A::DeclareBlockers(DeclareBlockers {
            blockers: vec![Blocker { id, attacker }],
        })
    };
    assert_eq!(
        refused(&t, first, attack(attacker, first)),
        ErrorCode::Illegal
    );
    assert_eq!(
        refused(&t, second, block(blocker, attacker)),
        ErrorCode::Illegal,
        "it does not attack yet"
    );
    act(&mut t, first, attack(attacker, second));
    act(&mut t, second, block(blocker, attacker));
    assert_eq!(object(&t.view(first), blocker).unwrap().blocking, attacker);
    act(
        &mut t,
        second,
        A::MarkDamage(MarkDamage {
            id: blocker,
            delta: 1,
        }),
    );
    // The attacker leaves: nothing keeps pointing at it.
    act(&mut t, first, to(&[attacker], EXILE));
    assert_eq!(object(&t.view(first), blocker).unwrap().blocking, 0);
    act(&mut t, first, A::EndTurn(EndTurn {}));
    let turn = t.view(1).turn.unwrap();
    assert_eq!(
        (turn.number, turn.active, turn.phase()),
        (2, second, Phase::Untap)
    );
    assert_eq!(object(&t.view(first), blocker).unwrap().damage, 0);
}

#[test]
fn mulligans_follow_the_rules_version() {
    let hands = |m: Mulligan| {
        let mut t = Table::new(&setup(40, m)).unwrap();
        let mut sizes = vec![];
        for _ in 0..2 {
            if t.act(1, &A::TakeMulligan(TakeMulligan {}), &seed(1))
                .is_err()
            {
                break;
            }
            act(&mut t, 1, A::TakeMulligan(TakeMulligan {}));
            sizes.push(zone(&t.view(2), 1, HAND).count);
        }
        (t, sizes)
    };
    assert_eq!(hands(Mulligan::Paris).1, [6, 5]);
    assert_eq!(hands(Mulligan::Vancouver).1, [6, 5]);
    assert_eq!(hands(Mulligan::First).1, [7]);
    let (mut t, sizes) = hands(Mulligan::London);
    assert_eq!(sizes, [7, 7]);
    let ids = hand(&t, 1);
    let keep = |n: usize| {
        A::Keep(Keep {
            bottom: ids[..n].to_vec(),
        })
    };
    assert_eq!(refused(&t, 1, keep(1)), ErrorCode::Illegal);
    act(&mut t, 1, keep(2));
    let p = &t.view(2).players[0];
    assert_eq!(
        (p.kept, p.mulligans, zone(&t.view(2), 1, HAND).count),
        (true, 2, 5)
    );
    assert_eq!(
        refused(&t, 1, A::TakeMulligan(TakeMulligan {})),
        ErrorCode::Illegal
    );
    assert_eq!(refused(&t, 1, keep(0)), ErrorCode::Illegal);
}

#[test]
fn chance_comes_from_the_seed() {
    let mut t = start();
    let roll = A::Roll(Roll {
        sides: 6,
        count: 20,
    });
    let h = t.act(1, &roll, &seed(3)).unwrap().1;
    assert_eq!(h, t.act(1, &roll, &seed(3)).unwrap().1);
    assert_ne!(h, t.act(1, &roll, &seed(4)).unwrap().1);
    assert!(h.rolls.len() == 20 && h.rolls.iter().all(|r| (1..=6).contains(r)));
    for (sides, count) in [(1, 1), (6, 0), (6, 21), (1001, 1)] {
        assert_eq!(
            refused(&t, 1, A::Roll(Roll { sides, count })),
            ErrorCode::Illegal
        );
    }
    let h = act(&mut t, 2, A::DiscardRandom(DiscardRandom { count: 2 }));
    assert_eq!((h.motions.len(), zone(&t.view(1), 2, GRAVE).count), (2, 2));
    assert_eq!(
        refused(&t, 2, A::DiscardRandom(DiscardRandom { count: 6 })),
        ErrorCode::Illegal
    );
}

#[test]
fn talking_then_conceding_ends_the_game() {
    let mut t = start();
    assert_eq!(
        act(
            &mut t,
            1,
            A::Chat(Chat {
                text: "Salut !".into()
            })
        )
        .text,
        "Salut !"
    );
    assert_eq!(
        refused(&t, 1, A::Chat(Chat { text: " ".into() })),
        ErrorCode::Illegal
    );
    assert_eq!(
        refused(
            &t,
            1,
            A::Chat(Chat {
                text: "é".repeat(501)
            })
        ),
        ErrorCode::Illegal
    );
    act(&mut t, 1, A::Concede(Concede {}));
    assert_eq!(
        t.view(1).outcome,
        Some(Outcome {
            finished: true,
            winner: 2
        })
    );
    assert_eq!(
        refused(&t, 2, A::Draw(Draw { count: 1 })),
        ErrorCode::GameOver
    );
    act(
        &mut t,
        2,
        A::Chat(Chat {
            text: "Bien joué".into(),
        }),
    );
}

/// One or two players against a horde, which has the last seat.
fn horde(players: usize) -> Table {
    let mut s = setup(40, Mulligan::London);
    let mut last = s.seats.pop().unwrap();
    if players == 2 {
        s.seats.push(last.clone());
    }
    last.automatic = true;
    s.seats.push(last);
    Table::new(&s).unwrap()
}

#[test]
fn a_horde_has_no_hand_and_never_starts() {
    for n in 0..20 {
        let mut s = setup(40, Mulligan::London);
        s.seats[1].automatic = true;
        s.seed = seed(n);
        let v = Table::new(&s).unwrap().view(1);
        assert_eq!((zone(&v, 2, HAND).count, zone(&v, 2, LIB).count), (0, 40));
        assert!(v.players[1].automatic && v.players[1].kept && !v.players[0].kept);
        assert_eq!(v.turn.unwrap().active, 1);
    }
    let mut nobody = setup(40, Mulligan::London);
    nobody.seats.iter_mut().for_each(|s| s.automatic = true);
    assert!(Table::new(&nobody).is_err());
}

#[test]
fn the_players_act_on_the_cards_of_the_horde() {
    let mut t = horde(2);
    act(
        &mut t,
        3,
        A::MoveTop(MoveTop {
            count: 2,
            to: FIELD,
            ..Default::default()
        }),
    );
    let ids = zone(&t.view(1), 0, FIELD).ids;
    act(
        &mut t,
        1,
        A::Tap(Tap {
            ids: vec![ids[0]],
            tapped: true,
        }),
    );
    act(&mut t, 2, to(&[ids[0]], GRAVE));
    assert_eq!(zone(&t.view(1), 3, GRAVE).count, 1);
    // Damage: the first cards of its library.
    act(
        &mut t,
        1,
        A::MoveTop(MoveTop {
            count: 5,
            to: GRAVE,
            seat: 3,
            ..Default::default()
        }),
    );
    assert_eq!(
        (
            zone(&t.view(1), 3, GRAVE).count,
            zone(&t.view(1), 3, LIB).count
        ),
        (6, 33)
    );
    // Not on those of each other, nor it on theirs.
    let mine = play(&mut t, 1);
    for seat in [2, 3] {
        assert_eq!(refused(&t, seat, to(&[mine], GRAVE)), ErrorCode::NotYours);
    }
    let top = |seat| {
        A::MoveTop(MoveTop {
            count: 1,
            to: GRAVE,
            seat,
            ..Default::default()
        })
    };
    assert_eq!(refused(&t, 1, top(2)), ErrorCode::NotYours);
    assert_eq!(refused(&t, 3, top(1)), ErrorCode::NotYours);
    assert_eq!(refused(&t, 1, top(9)), ErrorCode::Illegal);
}

#[test]
fn the_players_win_or_lose_together_against_the_horde() {
    let mut t = horde(2);
    act(&mut t, 1, A::Concede(Concede {}));
    assert!(!t.finished());
    let mut lost = t.clone();
    act(&mut lost, 2, A::Concede(Concede {}));
    assert_eq!((lost.finished(), lost.winner()), (true, 3));
    act(&mut t, 3, A::Concede(Concede {}));
    assert_eq!((t.finished(), t.winner()), (true, 2));
}

#[test]
fn only_a_horde_announces() {
    let mut t = horde(1);
    let say = || {
        A::Announce(Announce {
            text: "ease fast-loss".into(),
        })
    };
    let h = act(&mut t, 2, say());
    assert_eq!(
        (h.kind(), h.text.as_str()),
        (happened::Kind::Announce, "ease fast-loss")
    );
    assert_eq!(refused(&t, 1, say()), ErrorCode::Illegal);
}
