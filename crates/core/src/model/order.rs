//! The order of the fields that are present in a box, an arrow or a picture.

use std::iter;

use super::codes::FieldCode;

/// Five bits for each field that is present, in the order the file has them, so that saving keeps that order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Order(pub(super) u128);

/// Stands for the next field this version does not know.
pub(crate) const EXTRA: u8 = 31;
const SLOTS: u32 = 25;
/// Leaves room for every known field.
const EXTRA_SLOTS: usize = 8;

impl Order {
    fn len(self) -> u32 {
        (128 - self.0.leading_zeros()).div_ceil(5)
    }

    pub(crate) fn codes(self) -> impl Iterator<Item = u8> {
        let mut rest = self.0;
        iter::from_fn(move || {
            (rest != 0).then(|| {
                let code = (rest & 31) as u8;
                rest >>= 5;
                code
            })
        })
    }

    pub(crate) fn has(self, code: impl FieldCode) -> bool {
        self.has_number(code.number())
    }

    fn has_number(self, number: u8) -> bool {
        // All 25 slots are compared at once: a slot equal to `number` becomes zero.
        const ONES: u128 = {
            let mut v = 0;
            let mut i = 0;
            while i < SLOTS {
                v |= 1 << (i * 5);
                i += 1;
            }
            v
        };
        let x = self.0 ^ (ONES * u128::from(number));
        x.wrapping_sub(ONES) & !x & (ONES << 4) != 0
    }

    /// Adds a field at the end, unless it is there already.
    pub(crate) fn push(&mut self, code: impl FieldCode) {
        if !self.has(code) {
            self.append(code.number());
        }
    }

    /// Adds a place for a field this version does not know.
    pub(crate) fn push_extra(&mut self) {
        if self.codes().filter(|&c| c == EXTRA).count() < EXTRA_SLOTS {
            self.append(EXTRA);
        }
    }

    fn append(&mut self, number: u8) {
        if self.len() < SLOTS {
            self.0 |= u128::from(number) << (self.len() * 5);
        }
    }

    fn remove_slot(&mut self, at: usize) {
        let below = (1u128 << (at * 5)) - 1;
        self.0 = (self.0 & below) | ((self.0 >> 5) & !below);
    }

    pub(crate) fn remove(&mut self, code: impl FieldCode) {
        if let Some(at) = self.codes().position(|c| c == code.number()) {
            self.remove_slot(at);
        }
    }

    /// Removes the place of the nth unknown field.
    pub(crate) fn remove_extra(&mut self, nth: usize) {
        let at = self
            .codes()
            .enumerate()
            .filter(|(_, c)| *c == EXTRA)
            .nth(nth);
        if let Some((at, _)) = at {
            self.remove_slot(at);
        }
    }
}
