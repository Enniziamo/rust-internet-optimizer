use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `host:port` endpoints used for TCP latency and jitter samples.
    pub latency_targets: Vec<String>,
    /// Resolver IPs (optionally with `:port`) used for DNS benchmarks.
    pub dns_resolvers: Vec<String>,
    /// Domain looked up during DNS benchmarks.
    pub dns_domain: String,
    /// Base URL used for the throughput test (Cloudflare by default).
    pub speedtest_base_url: String,
    /// Number of bytes requested for the download test.
    pub download_bytes: u64,
    /// Number of bytes sent for the upload test.
    pub upload_bytes: usize,
    /// Samples collected per latency target.
    pub latency_samples: usize,
    /// Samples collected per DNS resolver.
    pub dns_samples: usize,
    /// Seconds between monitoring samples.
    pub monitor_interval_secs: u64,
    /// Number of monitoring samples kept in memory.
    pub history_size: usize,
    /// Target used for path MTU discovery.
    pub mtu_target: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            latency_targets: vec![
                "1.1.1.1:443".into(),
                "8.8.8.8:443".into(),
                "9.9.9.9:443".into(),
            ],
            dns_resolvers: vec![
                "1.1.1.1".into(),
                "8.8.8.8".into(),
                "9.9.9.9".into(),
                "208.67.222.222".into(),
            ],
            dns_domain: "cloudflare.com".into(),
            speedtest_base_url: "https://speed.cloudflare.com".into(),
            download_bytes: 20_000_000,
            upload_bytes: 5_000_000,
            latency_samples: 8,
            dns_samples: 3,
            monitor_interval_secs: 10,
            history_size: 120,
            mtu_target: "1.1.1.1".into(),
        }
    }
}

impl Config {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let path = match path {
            Some(p) => p.to_path_buf(),
            None => Self::config_path()?,
        };
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("reading config {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("parsing config {}", path.display()))
    }

    pub fn save(&self, path: Option<&Path>) -> Result<()> {
        let path = match path {
            Some(p) => p.to_path_buf(),
            None => Self::config_path()?,
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(self)?;
        std::fs::write(&path, raw).with_context(|| format!("writing config {}", path.display()))
    }

    pub fn config_path() -> Result<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .context("could not determine config directory (set HOME or XDG_CONFIG_HOME)")?;
        Ok(base.join("internet-optimizer").join("config.toml"))
    }

    pub fn state_dir() -> Result<PathBuf> {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("state"))
            })
            .context("could not determine state directory (set HOME or XDG_STATE_HOME)")?;
        Ok(base.join("internet-optimizer"))
    }
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn toml_round_trip_preserves_overrides() {
        let config = Config {
            latency_samples: 3,
            monitor_interval_secs: 5,
            ..Config::default()
        };
        let encoded = toml::to_string(&config).unwrap();
        let decoded: Config = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.latency_samples, 3);
        assert_eq!(decoded.monitor_interval_secs, 5);
        assert_eq!(decoded.dns_resolvers, config.dns_resolvers);
    }
}
