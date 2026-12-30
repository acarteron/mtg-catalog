//! What a player sees. Everything sent to a player comes from here: an event is the difference between
//! two views, so it cannot say more than they do.
use crate::{Id, Object, Seat, Table, shared};
use mtg_proto::game::{self as pb, Zone};

const OWN_ZONES: [Zone; 6] = [
    Zone::Library,
    Zone::Hand,
    Zone::Graveyard,
    Zone::Exile,
    Zone::Command,
    Zone::Sideboard,
];

impl Table {
    pub fn view(&self, seat: Seat) -> pb::View {
        pb::View {
            rules_profile: self.profile.clone(),
            mulligan: self.mulligan,
            players: self.seats().map(|s| self.player_view(s)).collect(),
            zones: self
                .seats()
                .flat_map(|s| OWN_ZONES.map(|z| self.zone_view(seat, s, z)))
                .chain([Zone::Battlefield, Zone::Stack].map(|z| self.zone_view(seat, 0, z)))
                .collect(),
            objects: self
                .objects
                .iter()
                .filter(|(_, o)| o.present(seat))
                .map(|(id, o)| self.object_view(seat, *id, o))
                .collect(),
            turn: Some(pb::Turn {
                number: self.turn,
                active: self.active,
                phase: self.phase,
            }),
            outcome: Some(pb::Outcome {
                finished: self.finished,
                winner: self.winner,
            }),
        }
    }

    /// The step from `before` to `after` for one player, without the identifiers and the date.
    pub fn event(before: &Table, after: &Table, happened: &pb::Happened, seat: Seat) -> pb::Event {
        let (old, new) = (before.view(seat), after.view(seat));
        let seen = |v: &pb::View, id: Id| v.objects.binary_search_by_key(&id, |o| o.id).is_ok();
        let only = |v: &pb::View, id: Id| if seen(v, id) { id } else { 0 };
        let mut happened = happened.clone();
        for m in &mut happened.motions {
            (m.from_id, m.to_id) = (only(&old, m.from_id), only(&new, m.to_id));
        }
        happened.ids.retain(|&id| seen(&old, id) || seen(&new, id));
        pb::Event {
            seq: after.seq,
            happened: Some(happened),
            gone: old
                .objects
                .iter()
                .map(|o| o.id)
                .filter(|&id| !seen(&new, id))
                .collect(),
            objects: changed(old.objects, new.objects),
            zones: changed(old.zones, new.zones),
            players: changed(old.players, new.players),
            turn: new.turn.filter(|_| new.turn != old.turn),
            outcome: new.outcome.filter(|_| new.outcome != old.outcome),
            ..Default::default()
        }
    }

    fn player_view(&self, seat: Seat) -> pb::Player {
        let p = self.player(seat);
        pb::Player {
            seat,
            name: p.name.clone(),
            life: p.life,
            counters: p.counters.clone(),
            mulligans: p.mulligans,
            kept: p.kept,
            conceded: p.conceded,
            automatic: p.automatic,
        }
    }

    fn zone_view(&self, reader: Seat, owner: Seat, zone: Zone) -> pb::ZoneView {
        let list = self.list(owner, zone);
        let mut ids: Vec<Id> = list
            .iter()
            .map(|id| {
                if self.objects[id].present(reader) {
                    *id
                } else {
                    0
                }
            })
            .collect();
        ids.truncate(
            ids.iter()
                .rposition(|&id| id != 0)
                .map_or(0, |last| last + 1),
        );
        pb::ZoneView {
            seat: if shared(zone) { 0 } else { owner },
            zone: zone as i32,
            count: list.len() as u32,
            ids,
        }
    }

    fn object_view(&self, reader: Seat, id: Id, o: &Object) -> pb::Object {
        let known = o.known(reader);
        pb::Object {
            id,
            owner: o.owner,
            controller: o.controller,
            zone: o.zone,
            card: known.then(|| self.cards[o.card].clone()),
            tapped: o.tapped,
            face_down: o.face_down,
            turned: known && o.turned,
            counters: o.counters.clone(),
            x: o.x,
            y: o.y,
            attached_to: o.attached_to,
            token: o.token,
            damage: o.damage,
            attacking: o.attacking,
            blocking: o.blocking,
        }
    }

    /// The same table for `seat`, with the cards it cannot identify exchanged. For tests: both must look
    /// the same.
    pub fn scrambled(&self, seat: Seat) -> Table {
        let mut t = self.clone();
        let hidden: Vec<Id> = t
            .objects
            .iter()
            .filter(|(_, o)| !o.known(seat))
            .map(|(id, _)| *id)
            .collect();
        let mut cards: Vec<usize> = hidden.iter().map(|id| t.objects[id].card).collect();
        cards.rotate_left(1.min(hidden.len()));
        for (id, card) in hidden.iter().zip(cards) {
            let o = t.objects.get_mut(id).expect("listed above");
            (o.card, o.turned) = (card, !o.turned);
        }
        t
    }
}

fn changed<T: PartialEq>(old: Vec<T>, new: Vec<T>) -> Vec<T> {
    new.into_iter().filter(|n| !old.contains(n)).collect()
}
