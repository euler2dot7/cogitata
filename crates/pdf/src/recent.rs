//! What was read lately, kept within a budget.
//!
//! A document's fonts are read when a page first uses them and are then
//! wanted again and again - on that page and the next. Kept for good,
//! they add up: a file put together from many others brings fonts of
//! its own on every page. [`Recent`] keeps what was used lately, up to
//! so many bytes, and lets go of what was used longest ago. What is
//! still in use elsewhere lives on there; it is only not found here
//! again, and is read anew.

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

/// How much room a thing takes, in bytes, as nearly as is worth saying.
pub(crate) trait Weighed {
    fn weight(&self) -> usize;
}

struct Entry<V> {
    value: Rc<V>,
    weight: usize,
    /// When it was last asked for (a count of askings).
    used: u64,
}

pub(crate) struct Recent<K, V> {
    budget: usize,
    held: usize,
    asked: u64,
    entries: HashMap<K, Entry<V>>,
}

impl<K, V> std::fmt::Debug for Recent<K, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recent")
            .field("entries", &self.entries.len())
            .field("held", &self.held)
            .field("budget", &self.budget)
            .finish()
    }
}

impl<K: Eq + Hash + Copy, V: Weighed> Recent<K, V> {
    /// A store that holds up to `budget` bytes.
    pub fn new(budget: usize) -> Self {
        Self { budget, held: 0, asked: 0, entries: HashMap::new() }
    }

    /// What is kept under a key; asking for it counts as using it.
    pub fn get(&mut self, key: &K) -> Option<Rc<V>> {
        self.asked += 1;
        let entry = self.entries.get_mut(key)?;
        entry.used = self.asked;
        Some(Rc::clone(&entry.value))
    }

    /// Keep a thing. Room is made for it by letting go of what was
    /// used longest ago; a thing larger than the whole budget is kept
    /// alone.
    pub fn put(&mut self, key: K, value: Rc<V>) {
        self.asked += 1;
        let weight = value.weight();
        if let Some(old) = self.entries.remove(&key) {
            self.held -= old.weight;
        }
        while self.held + weight > self.budget {
            let Some(oldest) = self.entries.iter().min_by_key(|(_, entry)| entry.used).map(|(key, _)| *key)
            else {
                break;
            };
            if let Some(gone) = self.entries.remove(&oldest) {
                self.held -= gone.weight;
            }
        }
        self.held += weight;
        self.entries.insert(key, Entry { value, weight, used: self.asked });
    }

    #[cfg(test)]
    fn keys(&self) -> Vec<K>
    where
        K: Ord,
    {
        let mut keys: Vec<K> = self.entries.keys().copied().collect();
        keys.sort();
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Sized(usize);

    impl Weighed for Sized {
        fn weight(&self) -> usize {
            self.0
        }
    }

    #[test]
    fn what_was_used_longest_ago_goes_first() {
        let mut recent: Recent<u32, Sized> = Recent::new(100);
        for key in 1..=4 {
            recent.put(key, Rc::new(Sized(25)));
        }
        assert_eq!((recent.keys(), recent.held), (vec![1, 2, 3, 4], 100));
        // 1 is used again: 2 is now the oldest, and goes for 5.
        assert!(recent.get(&1).is_some());
        recent.put(5, Rc::new(Sized(25)));
        assert_eq!(recent.keys(), [1, 3, 4, 5]);
        assert!(recent.get(&2).is_none());
        // A large one takes the room of several.
        recent.put(6, Rc::new(Sized(60)));
        assert_eq!((recent.keys(), recent.held), (vec![5, 6], 85));
        // The same key again: the old one does not count twice.
        recent.put(6, Rc::new(Sized(70)));
        assert_eq!((recent.keys(), recent.held), (vec![5, 6], 95));
    }

    #[test]
    fn what_is_larger_than_the_budget_is_kept_alone_and_what_is_in_use_lives_on() {
        let mut recent: Recent<u32, Sized> = Recent::new(100);
        let in_use = Rc::new(Sized(40));
        recent.put(1, Rc::clone(&in_use));
        recent.put(2, Rc::new(Sized(500)));
        assert_eq!((recent.keys(), recent.held), (vec![2], 500));
        assert_eq!((in_use.0, Rc::strong_count(&in_use)), (40, 1), "let go here, alive where it is used");
        recent.put(3, Rc::new(Sized(10)));
        assert_eq!((recent.keys(), recent.held), (vec![3], 10));
    }
}
