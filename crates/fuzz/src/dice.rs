//! Chance that comes out the same for the same seed, on every computer.

/// xorshift64
pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn new(seed: u64) -> Self {
        let mut dice = Self(seed.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        // The first few numbers of seeds beside each other are alike.
        for _ in 0..8 {
            dice.next();
        }
        dice
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// Kept to three decimals, so that saved cases are easy to read.
    pub(crate) fn between(&mut self, a: f64, b: f64) -> f64 {
        let part = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        let v = a + (b - a) * part;
        let short = (v * 1000.0).round() / 1000.0;
        if v.abs() >= 0.1 { short } else { v }
    }

    /// Small and large sizes are as likely as each other.
    pub(crate) fn size(&mut self, a: f64, b: f64) -> f64 {
        let v = self.between(a.ln(), b.ln()).exp();
        if v >= 1.0 {
            (v * 100.0).round() / 100.0
        } else {
            v
        }
    }

    pub(crate) fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }

    pub(crate) fn of<T: Clone>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())].clone()
    }
}
