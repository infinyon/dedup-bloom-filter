use super::InnerFilter;

/// This is a placeholder filter that doesn't allocate any memory
/// It is intended to be used to remove filters without moving memory
pub struct ZeroFilter;

impl InnerFilter for ZeroFilter {
    // this should never be called
    fn insert(&mut self, _key: Vec<u8>) -> bool {
        unreachable!("ZeroFilter::insert shouldn't ever be called.")
    }

    // Always return false because this filter contains nothing
    fn contains(&self, _key: &[u8]) -> bool {
        false
    }

    // there is nothing to reset
    fn reset(&mut self) {}
}
