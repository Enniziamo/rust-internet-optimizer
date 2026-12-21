pub mod state;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl fmt::Display for Risk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Risk::Low => write!(f, "low"),
            Risk::Medium => write!(f, "medium"),
            Risk::High => write!(f, "high"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tweak {
    pub id: &'static str,
    pub title: String,
    pub description: String,
    pub risk: Risk,
    pub available: bool,
    pub reason: Option<String>,
    /// Full shell commands shown to the user before anything runs.
    pub apply: Vec<String>,
    /// Commands that restore the exact pre-change values.
    pub revert: Vec<String>,
}

impl Tweak {
    fn unavailable(id: &'static str, title: &str, reason: impl Into<String>) -> Self {
        Self {
            id,
            title: title.to_string(),
            description: String::new(),
            risk: Risk::Low,
            available: false,
            reason: Some(reason.into()),
            apply: Vec::new(),
            revert: Vec::new(),
        }
    }
}

pub fn all() -> Vec<Tweak> {
    #[cfg(target_os = "linux")]
    {
        linux::tweaks()
    }
    #[cfg(target_os = "macos")]
    {
        macos::tweaks()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        vec![Tweak::unavailable(
            "unsupported-platform",
            "System tweaks",
            "Automatic tweaks currently support Linux and macOS only.",
        )]
    }
}

pub fn run_capture(command: &str) -> Option<String> {
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn command_exists(name: &str) -> bool {
    run_capture(&format!("command -v {name}")).is_some()
}

pub fn is_root() -> bool {
    run_capture("id -u").as_deref() == Some("0")
}

pub fn sysctl_value(key: &str) -> Option<String> {
    run_capture(&format!("sysctl -n {key} 2>/dev/null"))
}

pub fn default_interface() -> Option<String> {
    if let Some(out) = run_capture("ip -o route show default 2>/dev/null") {
        let words: Vec<&str> = out.split_whitespace().collect();
        if let Some(pos) = words.iter().position(|word| *word == "dev")
            && let Some(name) = words.get(pos + 1)
        {
            return Some((*name).to_string());
        }
    }
    if let Some(out) = run_capture("route -n get default 2>/dev/null") {
        for line in out.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.first() == Some(&"interface:")
                && let Some(name) = words.get(1)
            {
                return Some((*name).to_string());
            }
        }
    }
    None
}
