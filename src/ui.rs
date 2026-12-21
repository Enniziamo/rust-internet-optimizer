use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Gauge, List, ListItem, Paragraph, Row, Sparkline, Table, Wrap,
};

use crate::app::App;
use crate::app::Screen;

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
const GOOD: Color = Color::Green;
const WARN: Color = Color::Yellow;
const BAD: Color = Color::Red;

pub fn draw(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(3),
        ])
        .split(frame.area());

    draw_tabs(frame, chunks[0], app);
    match app.screen {
        Screen::Dashboard => draw_dashboard(frame, chunks[1], app),
        Screen::Diagnostics => draw_diagnostics(frame, chunks[1], app),
        Screen::Tweaks => draw_tweaks(frame, chunks[1], app),
        Screen::Help => draw_help(frame, chunks[1]),
    }
    draw_status(frame, chunks[2], app);
}

fn draw_tabs(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let tabs = [
        Screen::Dashboard,
        Screen::Diagnostics,
        Screen::Tweaks,
        Screen::Help,
    ];
    let mut spans = vec![Span::raw(" ")];
    for (index, tab) in tabs.iter().enumerate() {
        let active = *tab == app.screen;
        let style = if active {
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(MUTED)
        };
        spans.push(Span::styled(format!(" {} ", tab.label()), style));
        spans.push(Span::raw(" "));
        if index + 1 < tabs.len() {
            spans.push(Span::raw("│"));
        }
        spans.push(Span::raw(" "));
    }
    let monitor = if app.monitoring {
        " ● live"
    } else {
        " ○ paused"
    };
    spans.push(Span::styled(
        monitor,
        Style::default().fg(if app.monitoring { GOOD } else { MUTED }),
    ));

    let widget = Paragraph::new(Line::from(spans)).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" internet-optimizer "),
    );
    frame.render_widget(widget, area);
}

fn draw_dashboard(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(9),
            Constraint::Min(6),
            Constraint::Length(9),
        ])
        .split(area);

    let cards = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Ratio(1, 3),
            Constraint::Ratio(1, 3),
            Constraint::Ratio(1, 3),
        ])
        .split(sections[0]);

    let report = app.report.as_ref();
    let best_latency = report
        .and_then(|r| r.latency.iter().map(|l| l.avg()).reduce(f64::min))
        .or_else(|| app.history.iter().filter_map(|s| s.ms).reduce(f64::min));
    let jitter = report.and_then(|r| r.latency.iter().map(|l| l.jitter()).reduce(f64::min));
    let score = report.map(|r| r.score as f64 / 100.0);

    draw_card(
        frame,
        cards[0],
        "Latency",
        best_latency
            .map(|v| format!("{v:.0} ms"))
            .unwrap_or_else(|| "—".into()),
        "best TCP handshake",
        ACCENT,
        None,
    );
    draw_card(
        frame,
        cards[1],
        "Jitter",
        jitter
            .map(|v| format!("{v:.1} ms"))
            .unwrap_or_else(|| "—".into()),
        "lower is steadier",
        WARN,
        None,
    );
    draw_card(
        frame,
        cards[2],
        "Health score",
        score
            .map(|v| format!("{:.0} / 100", v * 100.0))
            .unwrap_or_else(|| "—".into()),
        match score {
            Some(v) if v >= 0.8 => "excellent",
            Some(v) if v >= 0.6 => "good",
            Some(_) => "needs attention",
            None => "run r to diagnose",
        },
        if score.unwrap_or(0.0) >= 0.6 {
            GOOD
        } else {
            WARN
        },
        score,
    );

    let history_values: Vec<u64> = app
        .history
        .iter()
        .map(|sample| sample.ms.map(|v| v.round() as u64).unwrap_or(0))
        .collect();
    let last_sample = app
        .history
        .back()
        .map(|sample| sample.at.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "no data".to_string());
    let sparkline = Sparkline::default()
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .title(format!(
                    " Latency history — {} samples · last {} ",
                    app.history.len(),
                    last_sample
                )),
        )
        .data(&history_values)
        .style(Style::default().fg(ACCENT));
    frame.render_widget(sparkline, sections[1]);

    let recommendations = report
        .map(|r| r.recommendations.clone())
        .unwrap_or_else(|| vec!["Press 'r' to run a full diagnostic.".to_string()]);
    let items: Vec<ListItem> = recommendations
        .into_iter()
        .map(|line| ListItem::new(Line::from(vec![Span::raw("• "), Span::raw(line)])))
        .collect();
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Recommendations "),
    );
    frame.render_widget(list, sections[2]);
}

fn draw_card(
    frame: &mut Frame,
    area: ratatui::layout::Rect,
    title: &str,
    value: String,
    subtitle: &str,
    color: Color,
    ratio: Option<f64>,
) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(format!(" {title} "));
    if let Some(ratio) = ratio {
        let gauge = Gauge::default()
            .block(block)
            .gauge_style(Style::default().fg(color))
            .ratio(ratio.clamp(0.0, 1.0))
            .label(value)
            .use_unicode(true);
        frame.render_widget(gauge, area);
    } else {
        let paragraph = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                value,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(subtitle, Style::default().fg(MUTED))),
        ])
        .block(block)
        .alignment(Alignment::Center);
        frame.render_widget(paragraph, area);
    }
}

fn draw_diagnostics(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(38),
            Constraint::Percentage(34),
            Constraint::Min(0),
        ])
        .split(area);

    let latency_rows = app
        .report
        .as_ref()
        .map(|r| r.latency.as_slice())
        .unwrap_or(&[]);
    let rows: Vec<Row> = latency_rows
        .iter()
        .map(|l| {
            Row::new(vec![
                Cell::from(l.target.clone()),
                Cell::from(format!("{:.1}", l.avg())),
                Cell::from(format!("{:.1}", l.p95())),
                Cell::from(format!("{:.1}", l.jitter())),
                Cell::from(format!("{:.0}%", l.loss() * 100.0)),
            ])
        })
        .collect();
    let latency_table = Table::new(
        rows,
        [
            Constraint::Ratio(3, 8),
            Constraint::Ratio(1, 8),
            Constraint::Ratio(1, 8),
            Constraint::Ratio(1, 8),
            Constraint::Ratio(2, 8),
        ],
    )
    .header(
        Row::new(vec!["Target", "Avg ms", "P95 ms", "Jitter", "Loss"])
            .style(Style::default().add_modifier(Modifier::BOLD)),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Latency & jitter "),
    );
    frame.render_widget(latency_table, sections[0]);

    let dns_rows: Vec<Row> = app
        .dns_results
        .iter()
        .map(|d| {
            Row::new(vec![
                Cell::from(d.resolver.clone()),
                Cell::from(format!("{:.1}", d.avg())),
                Cell::from(format!("{:.1}", d.best())),
                Cell::from(d.failures.to_string()),
            ])
        })
        .collect();
    let dns_table = Table::new(
        dns_rows,
        [
            Constraint::Ratio(2, 5),
            Constraint::Ratio(1, 5),
            Constraint::Ratio(1, 5),
            Constraint::Ratio(1, 5),
        ],
    )
    .header(
        Row::new(vec!["Resolver", "Avg ms", "Best ms", "Fails"])
            .style(Style::default().add_modifier(Modifier::BOLD)),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" DNS resolvers "),
    );
    frame.render_widget(dns_table, sections[1]);

    let mut lines = Vec::new();
    if let Some(speed) = &app.speed_result {
        lines.push(Line::from(vec![
            Span::styled("Download  ", Style::default().fg(MUTED)),
            Span::styled(
                format!("{:.1} Mbps", speed.download_mbps),
                Style::default().fg(GOOD),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::styled("Upload    ", Style::default().fg(MUTED)),
            Span::styled(
                format!("{:.1} Mbps", speed.upload_mbps),
                Style::default().fg(ACCENT),
            ),
        ]));
    } else {
        lines.push(Line::from(Span::styled(
            "No speed test yet — press 's'",
            Style::default().fg(MUTED),
        )));
    }
    lines.push(Line::from(vec![
        Span::styled("Path MTU  ", Style::default().fg(MUTED)),
        Span::raw(
            app.mtu
                .map(|m| m.to_string())
                .unwrap_or_else(|| "unknown".into()),
        ),
    ]));
    let summary = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title(" Throughput "))
        .wrap(Wrap { trim: false });
    frame.render_widget(summary, sections[2]);
}

fn draw_tweaks(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Min(0)])
        .split(area);

    let items: Vec<ListItem> = app
        .tweaks
        .iter()
        .enumerate()
        .map(|(index, tweak)| {
            let selected = index == app.selected;
            let applied = app.applied.tweaks.contains_key(tweak.id);
            let marker = if applied {
                "●"
            } else if tweak.available {
                "○"
            } else {
                "×"
            };
            let prefix = if selected { "▶ " } else { "  " };
            let text = format!("{prefix}{marker} {}  [{}]", tweak.title, tweak.risk);
            let style = if !tweak.available {
                Style::default().fg(MUTED)
            } else if selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(ACCENT)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            ListItem::new(Line::from(Span::styled(text, style)))
        })
        .collect();
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .title(" Available tweaks "),
    );
    frame.render_widget(list, columns[0]);

    let tweak = app.tweaks.get(app.selected);
    let mut lines = Vec::new();
    if let Some(tweak) = tweak {
        lines.push(Line::from(Span::styled(
            tweak.title.clone(),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(""));
        if tweak.available {
            lines.push(Line::from(Span::styled(
                format!("Risk: {}", tweak.risk),
                Style::default().fg(match tweak.risk {
                    crate::tweaks::Risk::Low => GOOD,
                    crate::tweaks::Risk::Medium => WARN,
                    crate::tweaks::Risk::High => BAD,
                }),
            )));
            lines.push(Line::from(tweak.description.clone()));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Commands:",
                Style::default().fg(MUTED),
            )));
            for command in &tweak.apply {
                lines.push(Line::from(format!("  $ {command}")));
            }
            if app.applied.tweaks.contains_key(tweak.id) {
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    "Applied — press 'u' to restore the previous values.",
                    Style::default().fg(GOOD),
                )));
            }
        } else {
            lines.push(Line::from(Span::styled(
                tweak.reason.clone().unwrap_or_default(),
                Style::default().fg(WARN),
            )));
        }
    }
    let details = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title(" Details "))
        .wrap(Wrap { trim: false });
    frame.render_widget(details, columns[1]);
}

fn draw_help(frame: &mut Frame, area: ratatui::layout::Rect) {
    let help = vec![
        (
            "r",
            "Full diagnostic: latency, jitter, DNS, throughput, MTU",
        ),
        ("d", "Benchmark DNS resolvers only"),
        ("s", "Measure download and upload throughput"),
        ("m", "Start / pause live latency monitoring"),
        ("Tab", "Switch between screens"),
        ("1 – 4", "Jump directly to a screen"),
        ("↑ / ↓", "Select a tweak (Diagnostics → Tweaks)"),
        ("Enter", "Preview and apply the selected tweak"),
        ("u", "Revert the selected tweak to its previous values"),
        ("q / Esc", "Quit"),
    ];
    let lines: Vec<Line> = help
        .iter()
        .map(|(key, description)| {
            Line::from(vec![
                Span::styled(
                    format!("  {key:<8}"),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::raw(*description),
            ])
        })
        .collect();
    let widget = Paragraph::new(lines)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .title(" Keyboard shortcuts "),
        )
        .wrap(Wrap { trim: false });
    frame.render_widget(widget, area);
}

fn draw_status(frame: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let hint = if app.busy {
        "working…".to_string()
    } else {
        "r diagnose  d dns  s speed  m monitor  Tab screens  q quit".to_string()
    };
    let line = Line::from(vec![
        Span::styled(app.status.clone(), Style::default().fg(WARN)),
        Span::raw("   "),
        Span::styled(hint, Style::default().fg(MUTED)),
    ]);
    frame.render_widget(
        Paragraph::new(line).block(Block::default().borders(Borders::TOP)),
        area,
    );
}
