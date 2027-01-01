//! Attackers, blockers and damage (CR 508 to 510), with the keywords that change them (CR 702).
use crate::{Ask, Game, Hit, Id, Pending, Seat, Step, Target, Trait};
use mtg_oracle::ir::CardType;
use mtg_proto::game::Zone;

impl Game {
    /// Neither the attack nor {T} has to wait (CR 302.6, 702.10).
    pub(crate) fn ready(&self, id: Id) -> bool {
        self.settled.contains(&id) || self.has(id, &Trait::Haste)
    }
    pub(crate) fn may_attack(&self) -> impl Iterator<Item = Id> + '_ {
        self.creatures(self.active()).filter(|&id| {
            !self.of(id).tapped
                && self.ready(id)
                && !self.has(id, &Trait::Defender)
                && !self.has(id, &Trait::CantAttack)
        })
    }
    /// Each creature that can block, with the attackers it can block.
    pub(crate) fn may_block(&self) -> Vec<(Id, Vec<Id>)> {
        let attackers: Vec<Id> = self.attackers().collect();
        self.creatures(self.defender())
            .filter(|&id| !self.of(id).tapped && !self.has(id, &Trait::CantBlock))
            .map(|id| {
                let can = attackers.iter().copied().filter(|&a| self.can_block(id, a));
                (id, can.collect())
            })
            .filter(|(_, can): &(Id, Vec<Id>)| !can.is_empty())
            .collect()
    }

    fn can_block(&self, blocker: Id, attacker: Id) -> bool {
        let (has, def) = (|t| self.has(blocker, t), self.def(blocker));
        let artifact = def.is(CardType::Artifact);
        // CR 702.28b: it works both ways.
        if has(&Trait::Shadow) != self.has(attacker, &Trait::Shadow) {
            return false;
        }
        self.traits(attacker).all(|t| match t {
            Trait::CantBeBlocked => false,
            Trait::Flying => has(&Trait::Flying) || has(&Trait::Reach),
            Trait::Horsemanship => has(&Trait::Horsemanship),
            Trait::Fear => artifact || def.colours.contains(&crate::Colour::B),
            Trait::Intimidate => {
                let colours = &self.def(attacker).colours;
                artifact || def.colours.iter().any(|c| colours.contains(c))
            }
            Trait::Skulk => self.power(blocker) <= self.power(attacker),
            Trait::Landwalk(land) => !self
                .permanents(self.defender())
                .any(|id| self.def(id).land() && self.def(id).subtypes.contains(land)),
            Trait::Protection(from) => !self.comes(from, &self.known(blocker)),
            _ => true,
        })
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
    /// The attackers and the blockers, even of an attacker that is no longer there.
    pub(crate) fn fighters(&self) -> impl Iterator<Item = Id> + '_ {
        let field = self.ids(0, Zone::Battlefield).iter().copied();
        field.filter(|&id| self.of(id).attacking != 0 || self.blocking.contains(&id))
    }
    pub(crate) fn strikes_first(&self, id: Id) -> bool {
        self.has(id, &Trait::FirstStrike) || self.has(id, &Trait::DoubleStrike)
    }

    /// What it deals in this combat damage step (CR 510.1a, 510.4).
    fn blow(&self, id: Id) -> u32 {
        let now = match self.step {
            Step::FirstDamage => self.struck.contains(&id),
            _ => !self.struck.contains(&id) || self.has(id, &Trait::DoubleStrike),
        };
        if now { self.power(id).max(0) as u32 } else { 0 }
    }
    /// What the blocker needs to be destroyed (CR 702.2c, 702.19b).
    fn lethal(&self, attacker: Id, blocker: Id) -> u32 {
        let left = i64::from(self.toughness(blocker)) - i64::from(self.of(blocker).damage);
        let left = left.clamp(0, u32::MAX.into()) as u32;
        if self.has(attacker, &Trait::Deathtouch) {
            left.min(1)
        } else {
            left
        }
    }
    /// The player that an attacker may also hit although it is blocked.
    fn trampled(&self, attacker: Id) -> Option<Seat> {
        let tramples = self.has(attacker, &Trait::Trample);
        tramples.then(|| self.of(attacker).attacking)
    }
    pub(crate) fn division(&self, attacker: Id) -> Ask {
        Ask::Divide {
            attacker,
            damage: self.blow(attacker),
            among: self
                .blockers(attacker)
                .into_iter()
                .map(|b| (b, self.lethal(attacker, b)))
                .collect(),
            player: self.trampled(attacker),
        }
    }

    /// Announces the damage of each creature, then deals it all. Stops to ask how an attacker divides
    /// its damage, and is called again with the answer in `hits`.
    pub(crate) fn combat_damage(&mut self) {
        let attackers: Vec<Id> = self.attackers().collect();
        for &id in &attackers {
            let amount = self.blow(id);
            if amount == 0 || self.hits.iter().any(|h| h.source == id) {
                continue;
            }
            let player = self.trampled(id);
            let target = match self.blockers(id)[..] {
                [] if self.blocked.contains(&id) && player.is_none() => continue,
                [] => Target::Player(self.of(id).attacking),
                [one] if player.is_none() || amount <= self.lethal(id, one) => Target::Object(one),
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
                    amount: self.blow(blocker),
                });
            }
        }
        // What a creature is does not change while the damage is dealt.
        for h in hits {
            self.hurt(h.source, h.target, h.amount, true);
        }
        self.open(self.active());
    }
}
