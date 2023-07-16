use std::collections::BTreeSet as StdBTreeSet;

use super::InnerFilter;

pub struct BTreeSet(StdBTreeSet<Vec<u8>>);

impl BTreeSet {
    pub fn new() -> Self {
        Self(StdBTreeSet::new())
    }
}

impl InnerFilter for BTreeSet {
    fn insert(&mut self, key: Vec<u8>) -> bool {
        self.0.insert(key)
    }

    fn contains(&self, key: &[u8]) -> bool {
        self.0.contains(key)
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Default for BTreeSet {
    fn default() -> Self {
        Self::new()
    }
}
