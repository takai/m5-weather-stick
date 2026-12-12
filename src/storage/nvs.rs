//! ESP-IDF NVS backend for [`Storage`](super::Storage). ESP-IDF only.

use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};

use super::KeyValueStore;

/// NVS namespace holding all Weather Stick values (at most 15 bytes).
pub const NAMESPACE: &str = "weather_stick";

/// Stores blobs in one namespace of the default NVS partition.
pub struct NvsStore {
    nvs: EspNvs<NvsDefault>,
}

impl NvsStore {
    pub fn new(partition: EspDefaultNvsPartition) -> anyhow::Result<Self> {
        Ok(Self {
            nvs: EspNvs::new(partition, NAMESPACE, true)?,
        })
    }
}

impl KeyValueStore for NvsStore {
    fn get(&mut self, key: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let Some(len) = self.nvs.blob_len(key)? else {
            return Ok(None);
        };
        let mut buf = vec![0; len];
        Ok(self.nvs.get_blob(key, &mut buf)?.map(<[u8]>::to_vec))
    }

    fn set(&mut self, key: &str, value: &[u8]) -> anyhow::Result<()> {
        self.nvs.set_blob(key, value)?;
        Ok(())
    }
}
