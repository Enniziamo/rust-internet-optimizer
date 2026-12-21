use std::path::PathBuf;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(
    name = "internet-optimizer",
    about = "Diagnose, monitor, and tune your internet connection",
    version
)]
pub struct Cli {
    /// Launch the full-screen dashboard (default when no flag is given).
    #[arg(long)]
    pub tui: bool,

    /// Run diagnostics once and print a plain-text report.
    #[arg(long)]
    pub diagnose: bool,

    /// Benchmark DNS resolvers and exit.
    #[arg(long)]
    pub dns: bool,

    /// Measure download/upload throughput and exit.
    #[arg(long)]
    pub speed: bool,

    /// List available system tweaks and exit.
    #[arg(long)]
    pub list_tweaks: bool,

    /// Revert every tweak recorded as applied.
    #[arg(long)]
    pub revert_all: bool,

    /// Show commands without executing them.
    #[arg(long)]
    pub dry_run: bool,

    /// Write the default configuration file and exit.
    #[arg(long)]
    pub init_config: bool,

    /// Path to a TOML config file.
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Enable verbose logs.
    #[arg(short, long)]
    pub verbose: bool,
}

impl Cli {
    pub fn is_headless(&self) -> bool {
        self.diagnose || self.dns || self.speed || self.list_tweaks || self.revert_all
    }
}
