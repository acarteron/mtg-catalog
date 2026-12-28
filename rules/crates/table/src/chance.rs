use crate::{Result, ensure};
use rand_chacha::ChaCha20Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

/// Everything random in one action. The generator and the way it is read are fixed: a saved game must
/// give the same result later.
pub struct Chance(ChaCha20Rng);

impl Chance {
    pub fn new(seed: &[u8]) -> Result<Chance> {
        let seed: Option<[u8; 32]> = seed.try_into().ok();
        ensure(seed.is_some(), "the seed must have 32 bytes")?;
        Ok(Chance(ChaCha20Rng::from_seed(seed.unwrap_or_default())))
    }

    /// From 0 to n - 1, each as likely.
    pub fn below(&mut self, n: usize) -> usize {
        let n = n as u64;
        // The last incomplete range would favour the first values.
        let limit = u64::MAX - u64::MAX % n;
        loop {
            let v = self.0.next_u64();
            if v < limit {
                return (v % n) as usize;
            }
        }
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}
