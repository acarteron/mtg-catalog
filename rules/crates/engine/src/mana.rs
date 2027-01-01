//! Costs, and what to tap to pay them.
use crate::{Colour, Event, Game, Id, Seat};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Sorted. Mana lasts until the end of the step (CR 500.5).
pub(crate) type Pool = Vec<Colour>;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(crate) struct Cost {
    pub generic: usize,
    /// For each symbol, what pays it: one type of mana, or two for a hybrid one.
    pub symbols: Vec<Vec<Colour>>,
}

impl Cost {
    /// None for what is not supported: X, Phyrexian and snow mana, {2/W}.
    pub fn read(text: &str) -> Option<Cost> {
        Cost::of(text.strip_prefix('{')?.strip_suffix('}')?.split("}{"))
    }
    pub fn of<'a>(symbols: impl Iterator<Item = &'a str>) -> Option<Cost> {
        let mut cost = Cost::default();
        for symbol in symbols {
            if let Ok(n) = symbol.parse::<u8>() {
                cost.generic += n as usize;
            } else {
                let pays: Option<Vec<Colour>> = symbol.split('/').map(Colour::of).collect();
                cost.symbols.push(pays?);
            }
        }
        Some(cost)
    }
    pub fn is_nothing(&self) -> bool {
        *self == Cost::default()
    }

    /// Which of these to spend, and as what. Each gives one mana of one of its colours; the first ones
    /// are spent first.
    fn share(&self, units: &[Vec<Colour>]) -> Option<Vec<(usize, Colour)>> {
        // Each unit in turn takes a symbol if the ones before it can still be placed (bipartite
        // matching). So a unit is only left out when it is useless with the ones before it.
        let mut payer: Vec<Option<usize>> = vec![None; self.symbols.len()];
        for unit in 0..units.len() {
            self.place(unit, units, &mut payer, &mut BTreeSet::new());
        }
        let mut spent = vec![];
        for (symbol, unit) in self.symbols.iter().zip(&payer) {
            let unit = (*unit)?;
            let colour = units[unit].iter().find(|c| symbol.contains(c))?;
            spent.push((unit, *colour));
        }
        let free = (0..units.len()).filter(|u| !payer.contains(&Some(*u)));
        spent.extend(free.take(self.generic).map(|u| (u, units[u][0])));
        (spent.len() == self.symbols.len() + self.generic).then_some(spent)
    }

    fn place(
        &self,
        unit: usize,
        units: &[Vec<Colour>],
        payer: &mut [Option<usize>],
        tried: &mut BTreeSet<usize>,
    ) -> bool {
        for (s, symbol) in self.symbols.iter().enumerate() {
            if units[unit].iter().any(|c| symbol.contains(c)) && tried.insert(s) {
                let free = match payer[s] {
                    None => true,
                    Some(other) => self.place(other, units, payer, tried),
                };
                if free {
                    payer[s] = Some(unit);
                    return true;
                }
            }
        }
        false
    }
}

/// What a player can spend now.
pub(crate) struct Funds {
    pool: usize,
    /// The ones after the pool, in the order of `units`.
    sources: Vec<Id>,
    units: Vec<Vec<Colour>>,
}

impl Funds {
    pub fn pay(&self, cost: &Cost) -> bool {
        cost.share(&self.units).is_some()
    }
}

impl Game {
    /// The permanents that the player can tap for mana.
    pub(crate) fn sources(&self, seat: Seat) -> Vec<Id> {
        self.permanents(seat)
            .filter(|&id| {
                let def = self.def(id);
                let sick = def.creature() && !self.ready(id);
                !def.mana.is_empty() && !self.of(id).tapped && !sick
            })
            .collect()
    }

    /// The pool first, then the sources: creatures last, and the ones with the most choices after the
    /// others. `spared` is not tapped for it.
    pub(crate) fn funds(&self, seat: Seat, spared: Id) -> Funds {
        let pool = self.pool(seat);
        let mut sources = self.sources(seat);
        sources.retain(|&id| id != spared);
        sources.sort_by_key(|&id| {
            let def = self.def(id);
            (
                def.creature(),
                def.mana.len(),
                !def.mana.contains(&Colour::C),
                id,
            )
        });
        let units = pool
            .iter()
            .map(|&c| vec![c])
            .chain(
                sources
                    .iter()
                    .map(|&id| self.def(id).mana.iter().copied().collect()),
            )
            .collect();
        Funds {
            pool: pool.len(),
            sources,
            units,
        }
    }

    pub(crate) fn tap_for_mana(&mut self, seat: Seat, id: Id, colour: Colour) {
        self.happen(Event::Tapped(id));
        self.happen(Event::ManaAdded(seat, colour));
    }

    /// The cost must have been checked.
    pub(crate) fn pay(&mut self, seat: Seat, cost: &Cost, spared: Id) {
        let funds = self.funds(seat, spared);
        let spent = cost.share(&funds.units).expect("it can be paid");
        for &(unit, colour) in &spent {
            if let Some(i) = unit.checked_sub(funds.pool) {
                self.tap_for_mana(seat, funds.sources[i], colour);
            }
        }
        for (_, colour) in spent {
            self.happen(Event::ManaSpent(seat, colour));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Colour::*;

    /// Tries everything: each symbol with each unit.
    fn possible(symbols: &[Vec<Colour>], units: &[Vec<Colour>]) -> bool {
        let Some((symbol, others)) = symbols.split_first() else {
            return true;
        };
        (0..units.len()).any(|i| {
            let mut left = units.to_vec();
            let unit = left.remove(i);
            unit.iter().any(|c| symbol.contains(c)) && possible(others, &left)
        })
    }

    #[test]
    fn a_payment_is_found_exactly_when_there_is_one() {
        let sets = [
            vec![W],
            vec![U],
            vec![G],
            vec![C],
            vec![W, U],
            vec![U, G],
            vec![W, G],
            vec![W, U, G],
        ];
        let (mut n, mut paid) = (1u64, 0);
        let mut below = |max: u64| {
            n = n
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (n >> 33) % max
        };
        for _ in 0..20_000 {
            let mut some = |max| -> Vec<Vec<Colour>> {
                (0..below(max))
                    .map(|_| sets[below(8) as usize].clone())
                    .collect()
            };
            let (units, symbols) = (some(6), some(5));
            let generic = below(3) as usize;
            let cost = Cost { generic, symbols };
            let enough = units.len() >= cost.symbols.len() + generic;
            let share = cost.share(&units);
            assert_eq!(
                share.is_some(),
                enough && possible(&cost.symbols, &units),
                "{cost:?} with {units:?}"
            );
            let Some(share) = share else { continue };
            paid += 1;
            let used: BTreeSet<usize> = share.iter().map(|(u, _)| *u).collect();
            assert_eq!(used.len(), cost.symbols.len() + generic, "one use each");
            assert!(share.iter().all(|(u, c)| units[*u].contains(c)));
            for (symbol, (_, colour)) in cost.symbols.iter().zip(&share) {
                assert!(symbol.contains(colour));
            }
        }
        assert!(paid > 1000, "{paid}");
    }

    #[test]
    fn costs_are_read_in_full_or_refused() {
        let cost = Cost::read("{10}{G}{G/W}{C}").unwrap();
        assert_eq!(cost.generic, 10);
        assert_eq!(cost.symbols, [vec![G], vec![G, W], vec![C]]);
        for bad in ["", "{}", "{X}", "{W/P}", "{2/W}", "{S}", "2", "{G} // {W}"] {
            assert_eq!(Cost::read(bad), None, "{bad}");
        }
    }
}
