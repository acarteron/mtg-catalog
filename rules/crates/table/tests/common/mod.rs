#![allow(dead_code)]
use mtg_proto::engine::{Pile, Seat, Setup};
use mtg_proto::game::{command::Action, *};
use mtg_table::Table;
use std::collections::BTreeMap;

pub const LIB: i32 = Zone::Library as i32;
pub const HAND: i32 = Zone::Hand as i32;
pub const FIELD: i32 = Zone::Battlefield as i32;
pub const GRAVE: i32 = Zone::Graveyard as i32;
pub const EXILE: i32 = Zone::Exile as i32;
pub const STACK: i32 = Zone::Stack as i32;
pub const SIDE: i32 = Zone::Sideboard as i32;

pub fn seed(n: u64) -> Vec<u8> {
    let mut s = vec![7; 32];
    s[..8].copy_from_slice(&n.to_le_bytes());
    s
}

/// Two players, `size` cards each, all with a different name: "p1c0", "p1c1"...
pub fn setup(size: u32, mulligan: Mulligan) -> Setup {
    let pile = |seat: u32, i: u32, zone: i32| Pile {
        card: Some(Card {
            scryfall_id: format!("s{seat}-{i}"),
            name: format!("p{seat}c{i}"),
            ..Default::default()
        }),
        count: 1,
        zone,
    };
    let seats = (1..=2)
        .map(|s| Seat {
            automatic: false,
            name: format!("Player {s}"),
            piles: (0..size)
                .map(|i| pile(s, i, LIB))
                .chain([pile(s, 900, SIDE), pile(s, 901, SIDE)])
                .collect(),
        })
        .collect();
    Setup {
        rules_profile: "current".into(),
        mulligan: mulligan as i32,
        life: 20,
        seats,
        seed: seed(1),
    }
}
pub fn start() -> Table {
    Table::new(&setup(40, Mulligan::London)).unwrap()
}

/// Applies a valid action.
pub fn act(t: &mut Table, seat: u32, a: Action) -> Happened {
    let (next, h) = t
        .act(seat, &a, &seed(t.seq() + 100))
        .unwrap_or_else(|e| panic!("{a:?}: {e:?}"));
    *t = next;
    t.check();
    h
}
pub fn refused(t: &Table, seat: u32, a: Action) -> ErrorCode {
    t.act(seat, &a, &seed(5)).expect_err("must be refused").code
}

pub fn zone(v: &View, seat: u32, zone: i32) -> ZoneView {
    v.zones
        .iter()
        .find(|z| z.zone == zone && z.seat == seat)
        .cloned()
        .unwrap()
}
pub fn hand(t: &Table, seat: u32) -> Vec<u32> {
    zone(&t.view(seat), seat, HAND).ids
}
pub fn object(v: &View, id: u32) -> Option<Object> {
    v.objects.iter().find(|o| o.id == id).cloned()
}
pub fn name(v: &View, id: u32) -> String {
    object(v, id)
        .and_then(|o| o.card)
        .map(|c| c.name)
        .unwrap_or_default()
}
pub fn to(ids: &[u32], zone: i32) -> Action {
    Action::Move(Move {
        ids: ids.to_vec(),
        to: zone,
        x: 500,
        y: 500,
        ..Default::default()
    })
}
/// Puts the first card of the hand on the battlefield.
pub fn play(t: &mut Table, seat: u32) -> u32 {
    let id = hand(t, seat)[0];
    act(t, seat, to(&[id], FIELD)).motions[0].to_id
}

/// What a client does with an event.
pub fn follow(v: &mut View, e: &Event) {
    v.objects.retain(|o| !e.gone.contains(&o.id));
    for o in &e.objects {
        v.objects.retain(|old| old.id != o.id);
        v.objects.push(o.clone());
    }
    v.objects.sort_by_key(|o| o.id);
    for z in &e.zones {
        *v.zones
            .iter_mut()
            .find(|old| old.zone == z.zone && old.seat == z.seat)
            .unwrap() = z.clone();
    }
    for p in &e.players {
        *v.players.iter_mut().find(|old| old.seat == p.seat).unwrap() = p.clone();
    }
    v.turn = e.turn.or(v.turn);
    v.outcome = e.outcome.or(v.outcome);
}
pub fn counters(kind: &str, n: i32) -> BTreeMap<String, i32> {
    BTreeMap::from([(kind.to_string(), n)])
}
