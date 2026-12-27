//! A list with stable numbers: each new thing in a slot gets a generation that no other has had there. The slots are
//! kept in chunks that a copy of the list shares until one of the two changes them, so that copying a large diagram,
//! as for its recovery file, takes well under a frame.

use foldhash::HashMap;
use std::iter;
use std::sync::Arc;

#[derive(Clone, Debug)]
struct Slot<T> {
    /// Of what is in the slot.
    generation: u32,
    /// The first generation not used yet.
    fresh: u32,
    /// Where the slot is in the free list, while it is free.
    free_at: u32,
    value: Option<T>,
}

const CHUNK: usize = 256;

/// The stable number of one thing in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Handle {
    /// The slot it is in.
    pub index: u32,
    /// Tells it from others that were in that slot.
    pub generation: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct Arena<T> {
    /// Each of [`CHUNK`] slots, those from `used` on still empty.
    chunks: Vec<Arc<[Slot<T>]>>,
    used: u32,
    free: Vec<u32>,
    /// What was removed, by text id, so that undoing gives it the same number again.
    gone: Arc<HashMap<Arc<str>, Handle>>,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self {
            chunks: Vec::new(),
            used: 0,
            free: Vec::new(),
            gone: Arc::default(),
        }
    }
}

impl<T: Clone> Arena<T> {
    pub(super) fn with_capacity(n: usize) -> Self {
        let mut a = Self::default();
        a.chunks.reserve(n.div_ceil(CHUNK));
        a
    }

    pub(super) fn len(&self) -> usize {
        self.slot_count() as usize - self.free.len()
    }

    fn slot(&self, index: u32) -> Option<&Slot<T>> {
        let index = index as usize;
        let slot = self.chunks.get(index / CHUNK)?.get(index % CHUNK)?;
        (index < self.used as usize).then_some(slot)
    }

    /// A slot to change. Its chunk is copied first if a copy of the list still shares it.
    fn slot_mut(&mut self, index: u32) -> &mut Slot<T> {
        let index = index as usize;
        &mut Arc::make_mut(&mut self.chunks[index / CHUNK])[index % CHUNK]
    }

    pub(super) fn get(&self, Handle { index, generation }: Handle) -> Option<&T> {
        let slot = self.slot(index)?;
        (slot.generation == generation).then_some(slot.value.as_ref()?)
    }

    pub(super) fn get_mut(&mut self, Handle { index, generation }: Handle) -> Option<&mut T> {
        if self.slot(index)?.generation != generation {
            return None;
        }
        self.slot_mut(index).value.as_mut()
    }

    /// The value in a slot, whatever its generation.
    pub(super) fn at(&self, index: u32) -> Option<(Handle, &T)> {
        let slot = self.slot(index)?;
        let generation = slot.generation;
        Some((Handle { index, generation }, slot.value.as_ref()?))
    }

    pub(super) fn slot_count(&self) -> u32 {
        self.used
    }

    pub(super) fn insert(&mut self, id: &str, value: T) -> Handle {
        // Something that was removed gets its old number back, when its slot is free. Undoing goes backwards,
        // so whatever took the slot in between has been removed again by then.
        if self.gone.contains_key(id)
            && let Some(Handle { index, generation }) = Arc::make_mut(&mut self.gone).remove(id)
        {
            let slot = self.slot_mut(index);
            if slot.value.is_none() {
                let at = slot.free_at as usize;
                slot.generation = generation;
                slot.value = Some(value);
                self.free.swap_remove(at);
                if let Some(&moved) = self.free.get(at) {
                    self.slot_mut(moved).free_at = at as u32;
                }
                return Handle { index, generation };
            }
        }
        self.push(value)
    }

    /// Adds without looking for an old number.
    pub(super) fn push(&mut self, value: T) -> Handle {
        if let Some(index) = self.free.pop() {
            let slot = self.slot_mut(index);
            slot.generation = slot.fresh;
            slot.fresh += 1;
            slot.value = Some(value);
            let generation = slot.generation;
            Handle { index, generation }
        } else {
            let index = self.slot_count();
            if (index as usize).is_multiple_of(CHUNK) {
                let empty = || Slot {
                    generation: 0,
                    fresh: 1,
                    free_at: 0,
                    value: None,
                };
                self.chunks
                    .push(iter::repeat_with(empty).take(CHUNK).collect());
            }
            self.used += 1;
            self.slot_mut(index).value = Some(value);
            Handle {
                index,
                generation: 0,
            }
        }
    }

    pub(super) fn remove(
        &mut self,
        Handle { index, generation }: Handle,
        id: Option<Arc<str>>,
    ) -> Option<T> {
        if self.slot(index)?.generation != generation {
            return None;
        }
        let free_at = self.free.len() as u32;
        let slot = self.slot_mut(index);
        let value = slot.value.take()?;
        slot.free_at = free_at;
        self.free.push(index);
        if let Some(id) = id {
            Arc::make_mut(&mut self.gone).insert(id, Handle { index, generation });
        }
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_shares_its_chunks_until_one_of_them_changes() {
        let mut a = Arena::default();
        let all: Vec<_> = (0..3 * CHUNK).map(|i| a.push(i)).collect();
        a.remove(all[10], Some("ten".into()));
        let copy = a.clone();
        let shared = |a: &Arena<usize>, c: usize| Arc::ptr_eq(&a.chunks[c], &copy.chunks[c]);
        assert!((0..3).all(|c| shared(&a, c)));

        *a.get_mut(all[CHUNK + 1]).expect("there") = 7;
        assert!(shared(&a, 0) && !shared(&a, 1) && shared(&a, 2));
        assert_eq!(copy.get(all[CHUNK + 1]), Some(&(CHUNK + 1)));

        // The old number comes back, and the next one starts a chunk.
        assert_eq!(a.insert("ten", 100), all[10]);
        let next = Handle {
            index: 3 * CHUNK as u32,
            generation: 0,
        };
        assert_eq!(a.push(5), next);
        assert_eq!((a.len(), copy.len()), (3 * CHUNK + 1, 3 * CHUNK - 1));
        assert_eq!(copy.get(all[10]), None);
        assert_eq!(a.get(all[10]), Some(&100));
    }
}
