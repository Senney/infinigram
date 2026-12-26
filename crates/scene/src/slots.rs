//! Values kept by box or arrow number in a plain list, so that looking one up costs no hashing.

use std::hash::{Hash, Hasher};

/// Reads the two halves of a box or arrow number out of its `Hash`, which writes them one after the other.
#[derive(Default)]
struct Halves(u64);

impl Hasher for Halves {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(b);
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = self.0.rotate_left(32) ^ u64::from(v);
    }
}

#[inline]
fn number(of: impl Hash) -> u64 {
    let mut h = Halves::default();
    of.hash(&mut h);
    h.finish()
}

/// A place in the list, and whose it is.
#[inline]
fn place(key: u64) -> usize {
    (key >> 32) as usize
}

#[derive(Clone, Copy)]
struct Slot<V> {
    key: u64,
    stamp: u32,
    value: V,
}

/// A list by box or arrow number. It is emptied in one step, by moving on to the next stamp.
pub(crate) struct Slots<V> {
    list: Vec<Slot<V>>,
    stamp: u32,
}

impl<V> Default for Slots<V> {
    fn default() -> Self {
        Slots {
            list: Vec::new(),
            stamp: 1,
        }
    }
}

impl<V: Copy + Default> Slots<V> {
    pub fn clear(&mut self) {
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.list.clear();
            self.stamp = 1;
        }
    }

    #[inline]
    pub fn get(&self, id: impl Hash) -> Option<V> {
        let key = number(id);
        let s = self.list.get(place(key))?;
        (s.stamp == self.stamp && s.key == key).then_some(s.value)
    }

    pub fn set(&mut self, id: impl Hash, value: V) {
        let key = number(id);
        let at = place(key);
        // Numbers are handed out in a row from 0, so this only fails for the number that stands for "no box".
        if at >= 1 << 26 {
            return;
        }
        if at >= self.list.len() {
            self.list.resize(
                at + 1,
                Slot {
                    key: 0,
                    stamp: 0,
                    value: V::default(),
                },
            );
        }
        self.list[at] = Slot {
            key,
            stamp: self.stamp,
            value,
        };
    }
}
