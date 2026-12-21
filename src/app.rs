use std::collections::VecDeque;
use std::io::{self, Write};
use std::time::Duration;

use anyhow::{Context, Result};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, poll, read};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tokio::sync::mpsc;

use crate::config::Config;
use crate::net::{dns, latency, mtu, speed};
use crate::report::HealthReport;
use crate::tweaks::state::AppliedState;
use crate::tweaks::{self, Tweak};
use crate::ui;

pub type AppTerminal = Terminal<CrosstermBackend<io::Stdout>>;

#[derive(Debug, Clone)]
pub struct Sample {
    pub at: chrono::DateTime<chrono::Local>,
    pub ms: Option<f64>,
}

#[derive(Debug)]
pub enum AppEvent {
    Status(String),
    DiagnosticsDone(HealthReport),
    DnsDone(Vec<dns::DnsResult>),
    SpeedDone(speed::SpeedResult),
    MonitorSample(Option<f64>),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    Diagnostics,
    Tweaks,
    Help,
}

impl Screen {
    pub fn label(self) -> &'static str {
        match self {
            Screen::Dashboard => "Dashboard",
            Screen::Diagnostics => "Diagnostics",
            Screen::Tweaks => "Tweaks",
            Screen::Help => "Help",
        }
    }

    fn next(self) -> Self {
        match self {
            Screen::Dashboard => Screen::Diagnostics,
            Screen::Diagnostics => Screen::Tweaks,
            Screen::Tweaks => Screen::Help,
            Screen::Help => Screen::Dashboard,
        }
    }
}

pub(crate) enum Action {
    Quit,
    RunDiagnostics,
    RunDns,
    RunSpeed,
    ToggleMonitor,
    Apply,
    Revert,
}

pub struct App {
    pub screen: Screen,
    pub config: Config,
    pub dry_run: bool,
    pub status: String,
    pub log: VecDeque<String>,
    pub should_quit: bool,
    pub busy: bool,
    pub report: Option<HealthReport>,
    pub dns_results: Vec<dns::DnsResult>,
    pub speed_result: Option<speed::SpeedResult>,
    pub mtu: Option<u16>,
    pub history: VecDeque<Sample>,
    pub monitoring: bool,
    pub tweaks: Vec<Tweak>,
    pub selected: usize,
    pub applied: AppliedState,
    tx: mpsc::UnboundedSender<AppEvent>,
    monitor: Option<tokio::task::JoinHandle<()>>,
}

impl App {
    pub fn new(config: Config, dry_run: bool, tx: mpsc::UnboundedSender<AppEvent>) -> Self {
        let applied = AppliedState::load().unwrap_or_else(|err| {
            tracing::warn!(%err, "could not load applied tweak state");
            AppliedState::default()
        });
        Self {
            screen: Screen::Dashboard,
            config,
            dry_run,
            status: "Ready. Press r for a full diagnostic.".to_string(),
            log: VecDeque::with_capacity(6),
            should_quit: false,
            busy: false,
            report: None,
            dns_results: Vec::new(),
            speed_result: None,
            mtu: None,
            history: VecDeque::new(),
            monitoring: false,
            tweaks: tweaks::all(),
            selected: 0,
            applied,
            tx,
            monitor: None,
        }
    }

    pub fn set_status(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.log.push_front(self.status.clone());
        self.log.truncate(6);
    }

    pub fn start_monitoring(&mut self) {
        if self.monitoring {
            return;
        }
        let target = self
            .config
            .latency_targets
            .first()
            .cloned()
            .unwrap_or_else(|| "1.1.1.1:443".to_string());
        let interval = Duration::from_secs(self.config.monitor_interval_secs.max(1));
        let tx = self.tx.clone();
        self.monitor = Some(tokio::spawn(async move {
            loop {
                let result = latency::sample(&target, Duration::from_millis(1500)).await;
                let _ = tx.send(AppEvent::MonitorSample(result));
                tokio::time::sleep(interval).await;
            }
        }));
        self.monitoring = true;
        self.set_status("Live monitoring started");
    }

    fn stop_monitoring(&mut self) {
        if let Some(handle) = self.monitor.take() {
            handle.abort();
        }
        self.monitoring = false;
        self.set_status("Live monitoring paused");
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        if key.kind != KeyEventKind::Press {
            return None;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return Some(Action::Quit),
            KeyCode::Tab => {
                self.screen = self.screen.next();
                return None;
            }
            KeyCode::Char('1') => self.screen = Screen::Dashboard,
            KeyCode::Char('2') => self.screen = Screen::Diagnostics,
            KeyCode::Char('3') => self.screen = Screen::Tweaks,
            KeyCode::Char('4') | KeyCode::Char('?') => self.screen = Screen::Help,
            KeyCode::Char('r') if !self.busy => return Some(Action::RunDiagnostics),
            KeyCode::Char('d') if !self.busy => return Some(Action::RunDns),
            KeyCode::Char('s') if !self.busy => return Some(Action::RunSpeed),
            KeyCode::Char('m') => return Some(Action::ToggleMonitor),
            _ => {}
        }

        if self.screen == Screen::Tweaks {
            match key.code {
                KeyCode::Down | KeyCode::Char('j') => {
                    if self.selected + 1 < self.tweaks.len() {
                        self.selected += 1;
                    }
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.selected = self.selected.saturating_sub(1);
                }
                KeyCode::Enter => return Some(Action::Apply),
                KeyCode::Char('u') => return Some(Action::Revert),
                _ => {}
            }
        }
        None
    }

    pub fn run_diagnostics(&mut self) {
        self.busy = true;
        let config = self.config.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let _ = tx.send(AppEvent::Status("Measuring latency and jitter…".into()));
            let mut futures = Vec::new();
            for target in config.latency_targets.clone() {
                let samples = config.latency_samples;
                futures.push(async move {
                    latency::measure(&target, samples, Duration::from_millis(1500)).await
                });
            }
            let latency_results = futures_util::future::join_all(futures).await;

            let _ = tx.send(AppEvent::Status("Benchmarking DNS resolvers…".into()));
            let dns_results = dns::benchmark(
                &config.dns_resolvers,
                &config.dns_domain,
                config.dns_samples,
            )
            .await;

            let _ = tx.send(AppEvent::Status("Measuring throughput…".into()));
            let speed_result = match speed::client(Duration::from_secs(30)) {
                Ok(client) => {
                    match speed::measure(
                        &client,
                        &config.speedtest_base_url,
                        config.download_bytes,
                        config.upload_bytes,
                    )
                    .await
                    {
                        Ok(result) => Some(result),
                        Err(err) => {
                            let _ = tx.send(AppEvent::Error(format!("speed test failed: {err:#}")));
                            None
                        }
                    }
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::Error(format!("{err:#}")));
                    None
                }
            };

            let _ = tx.send(AppEvent::Status("Discovering path MTU…".into()));
            let mtu = mtu::discover(&config.mtu_target).await;
            let report = HealthReport::build(latency_results, dns_results, speed_result, mtu);
            let _ = tx.send(AppEvent::DiagnosticsDone(report));
        });
    }

    pub fn run_dns(&mut self) {
        self.busy = true;
        let config = self.config.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let _ = tx.send(AppEvent::Status("Benchmarking DNS resolvers…".into()));
            let results = dns::benchmark(
                &config.dns_resolvers,
                &config.dns_domain,
                config.dns_samples,
            )
            .await;
            let _ = tx.send(AppEvent::DnsDone(results));
        });
    }

    pub fn run_speed(&mut self) {
        self.busy = true;
        let config = self.config.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let _ = tx.send(AppEvent::Status("Measuring download and upload…".into()));
            let outcome = match speed::client(Duration::from_secs(30)) {
                Ok(client) => {
                    speed::measure(
                        &client,
                        &config.speedtest_base_url,
                        config.download_bytes,
                        config.upload_bytes,
                    )
                    .await
                }
                Err(err) => Err(err),
            };
            match outcome {
                Ok(result) => {
                    let _ = tx.send(AppEvent::SpeedDone(result));
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::Error(format!("speed test failed: {err:#}")));
                }
            }
        });
    }

    pub fn apply_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::Status(message) => self.set_status(message),
            AppEvent::DiagnosticsDone(report) => {
                self.mtu = report.mtu;
                self.dns_results = report.dns.clone();
                self.speed_result = report.speed.clone();
                self.report = Some(report);
                self.busy = false;
                self.set_status("Diagnostics complete — see the Dashboard score");
            }
            AppEvent::DnsDone(results) => {
                self.dns_results = results.clone();
                if let Some(report) = self.report.as_mut() {
                    report.dns = results;
                }
                self.busy = false;
                self.set_status("DNS benchmark complete");
            }
            AppEvent::SpeedDone(result) => {
                self.speed_result = Some(result.clone());
                if let Some(report) = self.report.as_mut() {
                    report.speed = Some(result);
                }
                self.busy = false;
                self.set_status("Speed test complete");
            }
            AppEvent::MonitorSample(value) => {
                self.history.push_back(Sample {
                    at: chrono::Local::now(),
                    ms: value,
                });
                while self.history.len() > self.config.history_size {
                    self.history.pop_front();
                }
            }
            AppEvent::Error(message) => {
                self.busy = false;
                self.set_status(format!("Error: {message}"));
                tracing::error!(%message);
            }
        }
    }

    /// Temporarily leaves the TUI so sudo prompts and command output are usable,
    /// then restores the terminal. Every command is shown before it is run.
    pub fn execute_tweak(&mut self, revert: bool) -> Result<()> {
        let tweak = self
            .tweaks
            .get(self.selected)
            .context("no tweak selected")?
            .clone();
        if !tweak.available {
            self.set_status(format!(
                "Unavailable: {}",
                tweak.reason.as_deref().unwrap_or("not supported here")
            ));
            return Ok(());
        }

        let commands = if revert {
            self.applied
                .tweaks
                .get(tweak.id)
                .map(|saved| saved.revert.clone())
                .unwrap_or_else(|| tweak.revert.clone())
        } else {
            tweak.apply.clone()
        };

        let verb = if revert { "Revert" } else { "Apply" };
        println!("\n{verb}: {}", tweak.title);
        println!("Risk: {}", tweak.risk);
        for command in &commands {
            println!("  $ {command}");
        }
        if self.dry_run {
            println!("Dry run — no commands executed.");
        } else {
            print!("Proceed? [y/N] ");
            io::stdout().flush()?;
            let mut answer = String::new();
            io::stdin().read_line(&mut answer)?;
            if !answer.trim().eq_ignore_ascii_case("y") {
                println!("Cancelled.");
            } else {
                for command in commands.iter().map(|c| {
                    if tweaks::is_root() || c.starts_with("sudo") {
                        c.clone()
                    } else {
                        format!("sudo {c}")
                    }
                }) {
                    println!("  $ {command}");
                    let status = std::process::Command::new("sh")
                        .arg("-c")
                        .arg(&command)
                        .status();
                    match status {
                        Ok(status) if status.success() => {}
                        Ok(status) => {
                            println!("    command exited with {status}");
                            anyhow::bail!("command failed: {command}");
                        }
                        Err(err) => return Err(err).context(format!("running {command}")),
                    }
                }
                if revert {
                    self.applied.remove(tweak.id)?;
                    println!("Reverted. Previous setting restored.");
                } else {
                    self.applied
                        .record(tweak.id, &tweak.title, tweak.revert.clone())?;
                    println!("Applied. Revert is available with 'u'.");
                }
            }
        }
        println!("\nPress Enter to return to the dashboard.");
        let mut dummy = String::new();
        io::stdin().read_line(&mut dummy)?;
        Ok(())
    }

    pub fn leave_tui(terminal: &mut AppTerminal) -> Result<()> {
        disable_raw_mode().ok();
        execute!(io::stdout(), LeaveAlternateScreen)?;
        terminal.show_cursor()?;
        Ok(())
    }

    pub fn enter_tui(terminal: &mut AppTerminal) -> Result<()> {
        execute!(io::stdout(), EnterAlternateScreen)?;
        enable_raw_mode()?;
        terminal.clear()?;
        terminal.hide_cursor()?;
        Ok(())
    }
}

pub async fn run(mut terminal: AppTerminal, config: Config, dry_run: bool) -> Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<AppEvent>();
    let mut app = App::new(config, dry_run, tx);
    App::enter_tui(&mut terminal)?;
    app.start_monitoring();
    terminal.draw(|frame| ui::draw(frame, &app))?;

    let result = loop {
        if poll(Duration::from_millis(80))?
            && let Event::Key(key) = read()?
            && let Some(action) = app.handle_key(key)
        {
            match action {
                Action::Quit => {
                    app.stop_monitoring();
                    break Ok(());
                }
                Action::RunDiagnostics => app.run_diagnostics(),
                Action::RunDns => app.run_dns(),
                Action::RunSpeed => app.run_speed(),
                Action::ToggleMonitor => {
                    if app.monitoring {
                        app.stop_monitoring();
                    } else {
                        app.start_monitoring();
                    }
                }
                Action::Apply | Action::Revert => {
                    let revert = matches!(action, Action::Revert);
                    let result = (|| -> Result<()> {
                        App::leave_tui(&mut terminal)?;
                        let outcome = app.execute_tweak(revert);
                        App::enter_tui(&mut terminal)?;
                        outcome
                    })();
                    if let Err(err) = result {
                        app.set_status(format!("Tweak error: {err:#}"));
                        tracing::error!(%err, "tweak operation failed");
                    }
                    terminal.draw(|frame| ui::draw(frame, &app))?;
                }
            }
        }

        while let Ok(event) = rx.try_recv() {
            app.apply_event(event);
        }
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if app.should_quit {
            break Ok(());
        }
    };

    App::leave_tui(&mut terminal)?;
    result
}
