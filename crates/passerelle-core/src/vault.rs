//! Local secret storage. The first slice uses a private JSON file (0600).
//! The OS keyring is the next step; the interface stays the same.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Vault {
    #[serde(default)]
    entries: BTreeMap<String, String>,
}

impl Vault {
    pub fn load(path: &Path) -> Result<Self> {
        Ok(crate::store::read_json(path)?.unwrap_or_default())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        crate::store::write_json(path, self)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.entries.insert(key.into(), value.into());
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        self.entries.remove(key)
    }

    pub fn has(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The host credential key. Kept separate from the host id so a host can
    /// switch auth without touching its identity.
    pub fn host_key(host_id: &str) -> String {
        format!("host:{host_id}")
    }
}

pub fn load_or_default(path: &Path) -> Result<Vault> {
    Vault::load(path).with_context(|| format!("load vault {}", path.display()))
}
