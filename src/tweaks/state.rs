use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::Config;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTweak {
    pub title: String,
    pub revert: Vec<String>,
    pub applied_at: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AppliedState {
    pub tweaks: BTreeMap<String, SavedTweak>,
}

impl AppliedState {
    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        serde_json::from_str(&raw).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        std::fs::create_dir_all(path.parent().context("state path has no parent")?)?;
        let raw = serde_json::to_string_pretty(self)?;
        std::fs::write(&path, raw).with_context(|| format!("writing {}", path.display()))
    }

    pub fn record(&mut self, id: &str, title: &str, revert: Vec<String>) -> Result<()> {
        self.tweaks.insert(
            id.to_string(),
            SavedTweak {
                title: title.to_string(),
                revert,
                applied_at: chrono::Utc::now().timestamp(),
            },
        );
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        self.tweaks.remove(id);
        self.save()
    }

    fn path() -> Result<PathBuf> {
        Ok(Config::state_dir()?.join("applied.json"))
    }
}
