//! A list with stable numbers: each new thing in a slot gets a generation that no other has had there.

use foldhash::HashMap;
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

#[derive(Clone, Debug)]
pub(crate) struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    /// What was removed, by text id, so that undoing gives it the same number again.
    gone: HashMap<Arc<str>, (u32, u32)>,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Arena {
            slots: Vec::new(),
            free: Vec::new(),
            gone: HashMap::default(),
        }
    }
}

impl<T> Arena<T> {
    pub fn with_capacity(n: usize) -> Self {
        let mut a = Arena::default();
        a.slots.reserve(n);
        a
    }

    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    pub fn get(&self, (index, generation): (u32, u32)) -> Option<&T> {
        let slot = self.slots.get(index as usize)?;
        (slot.generation == generation).then_some(slot.value.as_ref()?)
    }

    pub fn get_mut(&mut self, (index, generation): (u32, u32)) -> Option<&mut T> {
        let slot = self.slots.get_mut(index as usize)?;
        if slot.generation != generation {
            return None;
        }
        slot.value.as_mut()
    }

    /// The value in a slot, whatever its generation.
    pub fn at(&self, index: u32) -> Option<((u32, u32), &T)> {
        let slot = self.slots.get(index as usize)?;
        Some(((index, slot.generation), slot.value.as_ref()?))
    }

    pub fn slot_count(&self) -> u32 {
        self.slots.len() as u32
    }

    pub fn insert(&mut self, id: &str, value: T) -> (u32, u32) {
        // Something that was removed gets its old number back, when its slot is free. Undoing goes backwards,
        // so whatever took the slot in between has been removed again by then.
        if !self.gone.is_empty()
            && let Some((index, generation)) = self.gone.remove(id)
        {
            let slot = &mut self.slots[index as usize];
            if slot.value.is_none() {
                let at = slot.free_at as usize;
                slot.generation = generation;
                slot.value = Some(value);
                self.free.swap_remove(at);
                if let Some(&moved) = self.free.get(at) {
                    self.slots[moved as usize].free_at = at as u32;
                }
                return (index, generation);
            }
        }
        self.push(value)
    }

    /// Adds without looking for an old number.
    pub fn push(&mut self, value: T) -> (u32, u32) {
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.generation = slot.fresh;
            slot.fresh += 1;
            slot.value = Some(value);
            (index, slot.generation)
        } else {
            self.slots.push(Slot {
                generation: 0,
                fresh: 1,
                free_at: 0,
                value: Some(value),
            });
            (self.slots.len() as u32 - 1, 0)
        }
    }

    pub fn remove(&mut self, (index, generation): (u32, u32), id: Option<Arc<str>>) -> Option<T> {
        let slot = self.slots.get_mut(index as usize)?;
        if slot.generation != generation {
            return None;
        }
        let value = slot.value.take()?;
        slot.free_at = self.free.len() as u32;
        self.free.push(index);
        if let Some(id) = id {
            self.gone.insert(id, (index, generation));
        }
        Some(value)
    }
}
