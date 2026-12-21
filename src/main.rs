mod app;
mod cli;
mod config;
mod net;
mod report;
mod tweaks;
mod ui;

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use crossterm::execute;
use crossterm::terminal::{LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tracing::Level;

use crate::cli::Cli;
use crate::config::Config;
use crate::net::{dns, latency, mtu, speed};
use crate::report::HealthReport;
use crate::tweaks::state::AppliedState;

fn main() -> Result<()> {
    let cli = Cli::parse();
    init_logging(cli.verbose)?;
    if cli.init_config {
        let path = Config::config_path()?;
        Config::default().save(Some(&path))?;
        println!("Wrote default config to {}", path.display());
        return Ok(());
    }
    let config = Config::load(cli.config.as_deref())?;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("building async runtime")?;

    if cli.is_headless() {
        return runtime.block_on(headless(&cli, &config));
    }

    enable_raw_mode()?;
    let terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let result = runtime.block_on(app::run(terminal, config, cli.dry_run));
    disable_raw_mode().ok();
    execute!(io::stdout(), LeaveAlternateScreen, crossterm::cursor::Show).ok();
    result
}

fn init_logging(verbose: bool) -> Result<()> {
    let directory = Config::state_dir()?;
    std::fs::create_dir_all(&directory)?;
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("internet-optimizer.log"))?;
    let level = if verbose { Level::DEBUG } else { Level::INFO };
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_ansi(false)
        .with_writer(move || file.try_clone().expect("cloning log file"))
        .init();
    Ok(())
}

async fn headless(cli: &Cli, config: &Config) -> Result<()> {
    if cli.diagnose {
        print_diagnostics(config).await?;
    }
    if cli.dns {
        print_dns(config).await;
    }
    if cli.speed {
        print_speed(config).await?;
    }
    if cli.list_tweaks {
        print_tweaks();
    }
    if cli.revert_all {
        revert_all(cli.dry_run)?;
    }
    Ok(())
}

async fn print_diagnostics(config: &Config) -> Result<()> {
    println!("Measuring latency…");
    let mut futures = Vec::new();
    for target in config.latency_targets.clone() {
        let samples = config.latency_samples;
        futures.push(async move {
            latency::measure(&target, samples, Duration::from_millis(1500)).await
        });
    }
    let latency = futures_util::future::join_all(futures).await;

    println!("Benchmarking DNS resolvers…");
    let dns = dns::benchmark(
        &config.dns_resolvers,
        &config.dns_domain,
        config.dns_samples,
    )
    .await;

    println!("Measuring throughput…");
    let speed = match speed::client(Duration::from_secs(30)) {
        Ok(client) => speed::measure(
            &client,
            &config.speedtest_base_url,
            config.download_bytes,
            config.upload_bytes,
        )
        .await
        .ok(),
        Err(err) => {
            eprintln!("speed test unavailable: {err:#}");
            None
        }
    };

    println!("Discovering path MTU…");
    let mtu = mtu::discover(&config.mtu_target).await;

    let report = HealthReport::build(latency, dns, speed, mtu);
    println!("\n=== Connection report ({}) ===", report.generated_at);
    println!("Health score: {}/100", report.score);
    println!("\nLatency");
    println!(
        "{:<20} {:>10} {:>10} {:>10} {:>8}",
        "Target", "Avg ms", "P95 ms", "Jitter", "Loss"
    );
    for result in &report.latency {
        println!(
            "{:<20} {:>10.1} {:>10.1} {:>10.1} {:>7.0}%",
            result.target,
            result.avg(),
            result.p95(),
            result.jitter(),
            result.loss() * 100.0
        );
    }
    println!("\nDNS");
    println!(
        "{:<20} {:>10} {:>10} {:>6}",
        "Resolver", "Avg ms", "Best ms", "Fails"
    );
    for result in &report.dns {
        println!(
            "{:<20} {:>10.1} {:>10.1} {:>6}",
            result.resolver,
            result.avg(),
            result.best(),
            result.failures
        );
    }
    if let Some(speed) = &report.speed {
        println!(
            "\nThroughput: ↓ {:.1} Mbps   ↑ {:.1} Mbps",
            speed.download_mbps, speed.upload_mbps
        );
    }
    if let Some(mtu) = report.mtu {
        println!("Path MTU: {mtu}");
    }
    println!("\nRecommendations");
    for recommendation in &report.recommendations {
        println!("  • {recommendation}");
    }
    Ok(())
}

async fn print_dns(config: &Config) {
    let results = dns::benchmark(
        &config.dns_resolvers,
        &config.dns_domain,
        config.dns_samples,
    )
    .await;
    println!(
        "{:<20} {:>10} {:>10} {:>6}",
        "Resolver", "Avg ms", "Best ms", "Fails"
    );
    for result in results {
        println!(
            "{:<20} {:>10.1} {:>10.1} {:>6}",
            result.resolver,
            result.avg(),
            result.best(),
            result.failures
        );
    }
}

async fn print_speed(config: &Config) -> Result<()> {
    let client = speed::client(Duration::from_secs(30))?;
    let result = speed::measure(
        &client,
        &config.speedtest_base_url,
        config.download_bytes,
        config.upload_bytes,
    )
    .await?;
    println!(
        "Download: {:.1} Mbps ({} bytes)\nUpload:   {:.1} Mbps ({} bytes)",
        result.download_mbps, result.downloaded_bytes, result.upload_mbps, result.uploaded_bytes
    );
    Ok(())
}

fn print_tweaks() {
    println!("{:<28} {:<8} {:<12} Title", "ID", "Risk", "Status");
    for tweak in tweaks::all() {
        println!(
            "{:<28} {:<8} {:<12} {}",
            tweak.id,
            tweak.risk,
            if tweak.available {
                "available"
            } else {
                "unavailable"
            },
            tweak.title
        );
        if let Some(reason) = &tweak.reason {
            println!("  ↳ {reason}");
        }
    }
}

fn revert_all(dry_run: bool) -> Result<()> {
    let state = AppliedState::load()?;
    if state.tweaks.is_empty() {
        println!("No applied tweaks recorded.");
        return Ok(());
    }
    println!("The following commands will be run to restore previous settings:");
    for (id, saved) in &state.tweaks {
        println!("\n[{id}] {}", saved.title);
        for command in &saved.revert {
            println!("  $ {command}");
        }
    }
    if dry_run {
        return Ok(());
    }
    print!("\nProceed? [y/N] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    if !answer.trim().eq_ignore_ascii_case("y") {
        println!("Cancelled.");
        return Ok(());
    }
    let root = tweaks::is_root();
    for (id, saved) in &state.tweaks {
        for command in &saved.revert {
            let command = if root || command.starts_with("sudo") {
                command.clone()
            } else {
                format!("sudo {command}")
            };
            println!("  $ {command}");
            let status = std::process::Command::new("sh")
                .arg("-c")
                .arg(&command)
                .status()?;
            if !status.success() {
                anyhow::bail!("failed to revert {id}: command exited with {status}");
            }
        }
    }
    let mut state = state;
    state.tweaks.clear();
    state.save()?;
    println!("All recorded tweaks were reverted.");
    Ok(())
}
