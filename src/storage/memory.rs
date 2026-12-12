//! In-memory [`KeyValueStore`] for host tests.

use std::collections::HashMap;
use std::fmt;

use super::KeyValueStore;

/// Keeps values in a map and counts writes. `Debug` omits the values, which
/// may contain the Wi-Fi password.
#[derive(Default, Clone)]
pub struct MemoryStore {
    values: HashMap<String, Vec<u8>>,
    writes: usize,
}

impl fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryStore")
            .field("keys", &self.values.keys().collect::<Vec<_>>())
            .field("writes", &self.writes)
            .finish()
    }
}

impl MemoryStore {
    /// Number of successful [`KeyValueStore::set`] calls.
    pub fn writes(&self) -> usize {
        self.writes
    }
}

impl KeyValueStore for MemoryStore {
    fn get(&mut self, key: &str) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(self.values.get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &[u8]) -> anyhow::Result<()> {
        self.values.insert(key.to_owned(), value.to_vec());
        self.writes += 1;
        Ok(())
    }
}
