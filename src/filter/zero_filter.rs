use super::InnerFilter;

/// This is a placeholder filter that doesn't allocate any memory
/// It is intended to be used to remove filters without moving memory
pub struct ZeroFilter;

impl InnerFilter for ZeroFilter {
    fn insert(&mut self, _key: Vec<u8>) -> bool {
        false
    }

    fn contains(&self, _key: &[u8]) -> bool {
        false
    }
}
