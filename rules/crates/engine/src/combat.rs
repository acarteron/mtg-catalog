//! Attackers, blockers and damage (CR 508 to 510).
use crate::{Event, Game, Hit, Id, Pending, Target};

impl Game {
    pub(crate) fn may_attack(&self) -> impl Iterator<Item = Id> + '_ {
        self.creatures(self.active())
            .filter(|&id| !self.of(id).tapped && self.settled.contains(&id))
    }
    pub(crate) fn may_block(&self) -> impl Iterator<Item = Id> + '_ {
        self.creatures(self.defender())
            .filter(|&id| !self.of(id).tapped)
    }
    pub(crate) fn attackers(&self) -> impl Iterator<Item = Id> + '_ {
        self.creatures(self.active())
            .filter(|&id| self.of(id).attacking != 0)
    }
    pub(crate) fn blockers(&self, attacker: Id) -> Vec<Id> {
        self.creatures(self.defender())
            .filter(|&id| self.of(id).blocking == attacker)
            .collect()
    }
    /// A creature deals damage equal to its power, if it has any (CR 510.1a).
    pub(crate) fn power(&self, id: Id) -> u32 {
        self.def(id).power.max(0) as u32
    }

    /// Announces the damage of each creature, then deals it all. Stops to ask how an attacker divides
    /// its damage, and is called again with the answer in `hits`.
    pub(crate) fn combat_damage(&mut self) {
        let attackers: Vec<Id> = self.attackers().collect();
        for &id in &attackers {
            let amount = self.power(id);
            if amount == 0 || self.hits.iter().any(|h| h.source == id) {
                continue;
            }
            let target = match self.blockers(id)[..] {
                [] if self.blocked.contains(&id) => continue,
                [] => Target::Player(self.of(id).attacking),
                [one] => Target::Object(one),
                _ => {
                    self.pending = Pending::Divide(id);
                    return;
                }
            };
            self.hits.push(Hit {
                source: id,
                target,
                amount,
            });
        }
        let mut hits = std::mem::take(&mut self.hits);
        for &id in &attackers {
            for blocker in self.blockers(id) {
                hits.push(Hit {
                    source: blocker,
                    target: Target::Object(id),
                    amount: self.power(blocker),
                });
            }
        }
        for h in hits.into_iter().filter(|h| h.amount > 0) {
            self.happen(Event::Damage {
                source: h.source,
                target: h.target,
                amount: h.amount,
            });
        }
        self.open(self.active());
    }
}
