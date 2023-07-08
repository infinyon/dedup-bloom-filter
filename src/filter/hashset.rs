use std::collections::HashSet as StdHashSet;

use xxhash_rust::xxh3::Xxh3Builder;

use super::FilterImpl;

pub struct HashSet(StdHashSet<Vec<u8>, Xxh3Builder>);

impl HashSet {
    pub fn with_capacity(cap: usize) -> Self {
        Self(StdHashSet::with_capacity_and_hasher(
            cap,
            Xxh3Builder::default(),
        ))
    }
}

impl FilterImpl for HashSet {
    fn insert(&mut self, key: Vec<u8>) -> bool {
        self.0.insert(key)
    }

    fn contains(&self, key: &[u8]) -> bool {
        self.0.contains(key)
    }
}
