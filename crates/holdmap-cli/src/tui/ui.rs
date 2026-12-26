//! TUI rendering.

use super::agents_view::{safe_text, wrap_lines};
use super::app::{App, Modal, ProtoFilter, Tab};
use super::theme;
use crate::render::{address_label, what_label};
use holdmap_core::util::{human_bytes, human_duration, now_secs};
use holdmap_core::*;
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Block, BorderType, Cell, Clear, Padding, Paragraph, Row, Scrollbar, ScrollbarOrientation,
    ScrollbarState, Table, Wrap,
};
use ratatui::Frame;

pub(super) const ACCENT: Color = Color::Cyan;
pub(super) const MUTED: Color = Color::DarkGray;
const SPIN: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

fn category_color(e: &PortEntry) -> Color {
    if e.process.is_none() && e.container.is_none() {
        return MUTED;
    }
    match e.framework.as_ref().map(|f| f.category) {
        Some(FrameworkCategory::DevServer | FrameworkCategory::AppServer) => Color::Green,
        Some(FrameworkCategory::Database | FrameworkCategory::Cache | FrameworkCategory::Queue) => {
            Color::Magenta
        }
        Some(FrameworkCategory::Container) => Color::Blue,
        Some(FrameworkCategory::WebServer | FrameworkCategory::Tool) => Color::Cyan,
        Some(FrameworkCategory::System) => MUTED,
        _ if e.is_dev => Color::Green,
        _ => Color::Reset,
    }
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let [header, search, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
    ])
    .areas(f.area());
    draw_header(f, app, header);
    draw_search(f, app, search);
    let wide = body.width >= 120;
    let (list_area, detail_area) = if wide {
        let [l, d] = Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)])
            .areas(body);
        (l, d)
    } else {
        let [l, d] =
            Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(body);
        (l, d)
    };
    if app.tab == Tab::Agents {
        super::agents_ui::draw(f, app, body);
    } else if app.tab == Tab::Needs {
        super::needs_ui::draw(f, app, body);
    } else if app.tab == Tab::Graph {
        super::graph_ui::draw_graph(f, app, list_area, detail_area);
    } else {
        draw_table(f, app, list_area);
        draw_details(f, app, detail_area);
    }
    draw_footer(f, app, footer);
    match &app.modal {
        Modal::Confirm { .. } => draw_confirm(f, app),
        Modal::Explain { .. } => draw_explain(f, app),
        Modal::Help => draw_help(f, app.tab),
        Modal::None => {}
    }
}

fn chip(label: &str, on: bool) -> Span<'static> {
    if on {
        Span::styled(
            format!(" {label} "),
            Style::new().fg(Color::Black).bg(ACCENT).bold(),
        )
    } else {
        Span::styled(format!(" {label} "), theme::muted())
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    if app.tab == Tab::Agents {
        super::agents_ui::draw_header(f, app, area);
        return;
    }
    let mut spans = vec![
        Span::styled(
            " ◉ holdmap ",
            Style::new().fg(Color::Black).bg(ACCENT).bold(),
        ),
        Span::raw(" "),
        chip("Ports", app.tab == Tab::Ports),
        chip("Graph", app.tab == Tab::Graph),
        chip("Agents", app.tab == Tab::Agents),
        chip("Needs", app.tab == Tab::Needs),
        Span::styled(" ⇥  ", theme::muted()),
    ];
    let mut stats: Vec<Span> = Vec::new();
    if app.tab == Tab::Graph {
        stats.push(Span::styled(
            holdmap_core::util::count(app.graph.visible_node_count(), "service", "services"),
            theme::heading(),
        ));
        stats.push(Span::styled(
            format!(
                " · {}",
                holdmap_core::util::count(app.graph.graph.edges.len(), "total link", "total links")
            ),
            theme::muted(),
        ));
    } else if let Some(e) = &app.engine {
        let s = e.snapshot();
        let dev = app.rows.iter().filter(|r| r.is_dev).count();
        let exposed = app
            .rows
            .iter()
            .filter(|r| r.exposure == Exposure::AllInterfaces)
            .count();
        stats.push(Span::styled(
            holdmap_core::util::count(app.rows.len(), "port", "ports"),
            theme::heading(),
        ));
        stats.push(Span::styled(
            format!(" · {dev} dev"),
            Style::new().fg(Color::Green),
        ));
        if exposed > 0 {
            stats.push(Span::styled(
                format!(" · {exposed} exposed"),
                Style::new().fg(Color::Yellow),
            ));
        }
        if s.hidden_sockets > 0 {
            stats.push(Span::styled(
                format!(" · {} hidden", s.hidden_sockets),
                theme::muted(),
            ));
        }
        stats.push(Span::styled(format!(" · {} ms", s.scan_ms), theme::muted()));
    } else {
        stats.push(Span::styled(
            format!("{} scanning…", SPIN[app.spinner % SPIN.len()]),
            theme::muted(),
        ));
    }
    let right = if app.tab == Tab::Graph {
        Line::from(vec![
            chip(
                if app.show_all {
                    "All services"
                } else {
                    "Dev + peers"
                },
                true,
            ),
            Span::raw(" "),
            chip("External", app.graph.show_external),
            Span::styled(
                if app.paused {
                    " ⏸ paused "
                } else if app.scanning {
                    " ⟳ "
                } else {
                    " "
                },
                theme::muted(),
            ),
        ])
    } else {
        Line::from(vec![
            chip(
                if app.show_all {
                    "All sockets"
                } else {
                    "Listening"
                },
                true,
            ),
            Span::raw(" "),
            chip(
                match app.proto {
                    ProtoFilter::Both => "TCP+UDP",
                    ProtoFilter::Tcp => "TCP",
                    ProtoFilter::Udp => "UDP",
                },
                app.proto != ProtoFilter::Both,
            ),
            Span::raw(" "),
            chip("Dev", app.dev_only),
            Span::raw(" "),
            chip("Mine", app.mine_only),
            Span::raw(" "),
            Span::styled(
                if app.paused {
                    "⏸ paused "
                } else if app.scanning {
                    "⟳ "
                } else {
                    "  "
                },
                theme::muted(),
            ),
        ])
    }
    .alignment(Alignment::Right);
    // Stats are listed most-important first; on a narrow terminal the tail is dropped whole
    // rather than cut mid-word under the filter chips.
    // The filter chips are dropped whole when they would overlap the tabs; the footer and
    // `?` still list their keys.
    let fixed: usize = spans.iter().map(Span::width).sum();
    let width = usize::from(area.width);
    let show_right = fixed + right.width() < width;
    let reserved = if show_right { right.width() + 1 } else { 0 };
    spans.extend(fit_spans(stats, width.saturating_sub(fixed + reserved)));
    let left = Line::from(spans);
    f.render_widget(Paragraph::new(left), area);
    if show_right {
        f.render_widget(Paragraph::new(right), area);
    }
}

fn draw_search(f: &mut Frame, app: &App, area: Rect) {
    if app.tab == Tab::Agents {
        super::agents_ui::draw_search(f, app, area);
        return;
    }
    let query = app.active_query();
    let line = if app.searching {
        Line::from(vec![
            Span::styled(" / ", theme::title()),
            Span::raw(query.to_owned()),
            Span::styled(
                "▏",
                Style::new().fg(ACCENT).add_modifier(Modifier::SLOW_BLINK),
            ),
            Span::styled(
                if app.tab == Tab::Graph {
                    "   Enter to keep · Esc to clear · service, project, cluster, :3000, pid:123"
                } else {
                    "   Enter to keep · Esc to clear · try :3000, 3000-3999, proto:udp, vite"
                },
                theme::muted(),
            ),
        ])
    } else if !query.is_empty() {
        Line::from(vec![
            Span::styled(" filter ", theme::muted()),
            Span::styled(query.to_owned(), theme::title()),
            Span::styled("  (/ to edit, Esc to clear)", theme::muted()),
        ])
    } else if app.tab == Tab::Graph {
        Line::from(vec![
            Span::styled(" Press ", theme::muted()),
            Span::styled("/", theme::title()),
            Span::styled(
                " to search services · select a service to see its connections",
                theme::muted(),
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled(" Press ", theme::muted()),
            Span::styled("/", theme::title()),
            Span::styled(" to search · sorted by ", theme::muted()),
            Span::styled(
                format!(
                    "{}{}",
                    app.sort.label(),
                    if app.reverse { " ↓" } else { " ↑" }
                ),
                Style::new().fg(Color::Reset),
            ),
        ])
    };
    f.render_widget(Paragraph::new(line), area);
}

fn draw_table(f: &mut Frame, app: &mut App, area: Rect) {
    app.table_area = area;
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::muted())
        .title(Line::from(vec![
            Span::styled(" Ports ", theme::heading()),
            Span::styled(format!("{} ", app.rows.len()), theme::muted()),
        ]));
    if let Some(err) = &app.error {
        let p = Paragraph::new(Text::from(vec![
            Line::from(Span::styled(
                "Couldn't scan sockets",
                Style::new().fg(Color::Red).bold(),
            )),
            Line::from(err.clone()),
            Line::from(Span::styled("Press r to retry.", theme::muted())),
        ]))
        .block(block)
        .wrap(Wrap { trim: true });
        f.render_widget(p, area);
        return;
    }
    if app.engine.is_none() {
        let p = Paragraph::new(Line::from(Span::styled(
            format!(
                "{} Scanning sockets and processes…",
                SPIN[app.spinner % SPIN.len()]
            ),
            theme::muted(),
        )))
        .block(block);
        f.render_widget(p, area);
        return;
    }
    if app.rows.is_empty() {
        let msg = if app.query.is_empty() && !app.dev_only && !app.mine_only {
            "Nothing is listening. Enjoy the quiet."
        } else {
            "No ports match your filters. Esc clears the search; d/m/t toggle filters."
        };
        let p = Paragraph::new(Text::from(vec![
            Line::raw(""),
            Line::from(Span::styled(msg, theme::muted())),
        ]))
        .alignment(Alignment::Center)
        .block(block);
        f.render_widget(p, area);
        return;
    }
    let header = Row::new(
        ["PORT", "PROTO", "ADDRESS", "PID", "PROCESS", "WHAT"]
            .map(|h| Cell::from(h).style(theme::label())),
    );
    let rows: Vec<Row> = app
        .rows
        .iter()
        .map(|e| {
            let marker = if e.exposure == Exposure::AllInterfaces {
                Span::styled("●", Style::new().fg(Color::Yellow))
            } else {
                Span::styled("●", Style::new().fg(category_color(e)))
            };
            Row::new(vec![
                Cell::from(Line::from(vec![
                    marker,
                    Span::raw(" "),
                    Span::styled(format!(":{}", e.port), theme::port()),
                ])),
                Cell::from(Span::styled(e.protocol.to_string(), theme::muted())),
                Cell::from(Span::styled(
                    address_label(e),
                    if e.exposure == Exposure::AllInterfaces {
                        Style::new().fg(Color::Yellow)
                    } else {
                        theme::muted()
                    },
                )),
                Cell::from(e.pid.map(|p| p.to_string()).unwrap_or_else(|| "–".into())),
                Cell::from(Span::styled(
                    e.process
                        .as_ref()
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| "–".into()),
                    if e.protected {
                        theme::muted()
                    } else {
                        Style::new()
                    },
                )),
                Cell::from(Span::styled(
                    what_label(e),
                    Style::new().fg(category_color(e)),
                )),
            ])
            .height(1)
        })
        .collect();
    let widths = [
        Constraint::Length(9),
        Constraint::Length(5),
        Constraint::Length(16),
        Constraint::Length(8),
        Constraint::Length(16),
        Constraint::Min(10),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .block(block)
        .column_spacing(1)
        .row_highlight_style(
            Style::new()
                .bg(Color::Indexed(236))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(Span::styled("▌", Style::new().fg(ACCENT)));
    f.render_stateful_widget(table, area, &mut app.state);
    let mut sb = ScrollbarState::new(app.rows.len()).position(app.state.selected().unwrap_or(0));
    f.render_stateful_widget(
        Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .thumb_style(theme::muted()),
        area.inner(ratatui::layout::Margin {
            vertical: 1,
            horizontal: 0,
        }),
        &mut sb,
    );
}

/// Keeps the leading spans that fit in `budget` columns, dropping the rest whole.
pub(super) fn fit_spans(spans: Vec<Span<'static>>, budget: usize) -> Vec<Span<'static>> {
    let mut used = 0;
    spans
        .into_iter()
        .take_while(|s| {
            used += s.width();
            used <= budget
        })
        .collect()
}

/// Section heading with a rule that fills the rest of the panel's inner `width` (never wraps).
pub(super) fn section(name: &str, width: u16) -> Line<'static> {
    let label = format!("{} ", name.to_uppercase());
    let rule = usize::from(width).saturating_sub(label.chars().count());
    Line::from(vec![
        Span::styled(label, theme::port()),
        Span::styled("─".repeat(rule), Style::new().fg(Color::Indexed(238))),
    ])
}

pub(super) fn kv(k: &str, v: impl Into<String>) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{k:>9}  "), theme::muted()),
        Span::raw(v.into()),
    ])
}

fn plan_lines(plan: &ActionPlan) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    if let Some(b) = &plan.blocked {
        let (label, color) = match b.kind {
            BlockKind::NeedsElevation => ("Needs elevation", Color::Yellow),
            BlockKind::NothingToStop => ("Nothing to stop", MUTED),
            _ => ("Blocked", Color::Red),
        };
        out.push(Line::from(vec![
            Span::styled(format!("{label}: "), Style::new().fg(color).bold()),
            Span::raw(safe_text(&b.message)),
        ]));
        return out;
    }
    for (i, s) in plan.steps.iter().enumerate() {
        out.push(Line::from(vec![
            Span::styled(format!(" {}. ", i + 1), Style::new().fg(ACCENT)),
            Span::raw(safe_text(&s.describe())),
        ]));
    }
    for w in &plan.warnings {
        out.push(Line::from(Span::styled(
            format!(" ! {}", safe_text(w)),
            Style::new().fg(Color::Yellow),
        )));
    }
    out
}

fn draw_details(f: &mut Frame, app: &mut App, area: Rect) {
    let title = match app.selected() {
        Some(e) => format!(
            " :{} · {} ",
            e.port,
            e.framework
                .as_ref()
                .map(|f| f.name.clone())
                .unwrap_or_else(|| e.protocol.to_string())
        ),
        None => " Details ".into(),
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::muted())
        .title(Span::styled(title, theme::title()))
        .padding(Padding::horizontal(1));
    let Some(e) = app.selected().cloned() else {
        f.render_widget(
            Paragraph::new(Span::styled(
                "Select a port to see who owns it and why.",
                theme::muted(),
            ))
            .block(block),
            area,
        );
        return;
    };
    let w = block.inner(area).width;
    let ex = app.explanation();
    let mut lines: Vec<Line> = Vec::new();
    if let Some(ex) = &ex {
        lines.push(Line::from(Span::styled(
            ex.headline.clone(),
            theme::heading(),
        )));
        lines.push(Line::raw(""));
    }
    if let Some(p) = &e.process {
        lines.push(section("Process", w));
        lines.push(kv("Process", format!("{} (PID {})", p.name, p.pid)));
        if let Some(u) = &e.user {
            lines.push(kv("User", u.clone()));
        }
        let cmd = p.command();
        let cmd = if cmd.chars().count() > 140 {
            format!("{}…", cmd.chars().take(139).collect::<String>())
        } else {
            cmd
        };
        lines.push(kv("Command", cmd));
        lines.push(kv(
            "Uptime",
            human_duration(now_secs().saturating_sub(p.start_time)),
        ));
        if p.memory_bytes > 0 {
            lines.push(kv("RAM", human_bytes(p.memory_bytes)));
        }
        lines.push(Line::raw(""));
        if let Some(pr) = &e.project {
            lines.push(section("Project", w));
            lines.push(kv(
                "Project",
                format!(
                    "{}{}",
                    pr.name,
                    pr.git_branch
                        .as_ref()
                        .map(|b| format!("  on branch {b}"))
                        .unwrap_or_default()
                ),
            ));
            lines.push(kv("Path", tilde(&pr.root)));
            lines.push(Line::raw(""));
        } else if let Some(cwd) = &p.cwd {
            lines.push(section("Project", w));
            lines.push(kv("Cwd", tilde(cwd)));
            lines.push(Line::raw(""));
        }
    }
    if let Some(c) = &e.container {
        lines.push(section("Container", w));
        lines.push(kv("Container", format!("{} ({})", c.name, c.runtime)));
        lines.push(kv("Image", c.image.clone()));
        lines.push(kv("Mapping", format!("{} → {}", e.port, c.private_port)));
        lines.push(Line::raw(""));
    }
    lines.push(section("Network", w));
    lines.push(Line::from(vec![
        Span::styled(format!("{:>9}  ", "Address"), theme::muted()),
        Span::styled(
            e.addresses.join(", "),
            if e.exposure == Exposure::AllInterfaces {
                Style::new().fg(Color::Yellow)
            } else {
                Style::new()
            },
        ),
        Span::styled(
            if e.exposure == Exposure::AllInterfaces {
                "  reachable from your network"
            } else {
                ""
            },
            Style::new().fg(Color::Yellow),
        ),
    ]));
    if let Some(ex) = &ex {
        lines.push(Line::raw(""));
        lines.push(section("Plan", w));
        lines.push(Line::from(vec![
            Span::styled("→ ", Style::new().fg(ACCENT)),
            Span::styled(ex.recommendation.clone(), Style::new().fg(ACCENT)),
        ]));
        if let Some(plan) = &ex.plan {
            lines.extend(plan_lines(plan));
        }
    }
    if let Some(b) = &app.busy {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            format!("{} {b}", SPIN[app.spinner % SPIN.len()]),
            theme::title(),
        )));
        for l in app.stop_log.iter().rev().take(6).rev() {
            lines.push(Line::from(Span::styled(format!("  · {l}"), theme::muted())));
        }
    }
    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

pub(super) fn key(k: &str) -> Span<'static> {
    Span::styled(
        format!(" {k} "),
        Style::new()
            .fg(Color::White)
            .bg(Color::Indexed(238))
            .add_modifier(Modifier::BOLD),
    )
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    if let Some(t) = &app.toast {
        let style = if t.ok {
            Style::new().fg(Color::Green).bold()
        } else {
            Style::new().fg(Color::Red).bold()
        };
        f.render_widget(
            Paragraph::new(Span::styled(format!(" {}", safe_text(&t.text)), style)),
            area,
        );
        return;
    }
    if app.tab == Tab::Agents {
        super::agents_ui::draw_footer(f, app, area);
        return;
    }
    if app.tab == Tab::Needs {
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" ↑↓ ", theme::title()),
                Span::raw("move  "),
                Span::styled(" Enter ", theme::title()),
                Span::raw("open  "),
                Span::styled(" x ", theme::title()),
                Span::raw("stop  "),
                Span::styled(" Tab ", theme::title()),
                Span::raw("ports  "),
                Span::styled(" ? ", theme::title()),
                Span::raw("help  "),
                Span::styled(" q ", theme::title()),
                Span::raw("quit"),
            ])),
            area,
        );
        return;
    }
    let groups: &[&[(&str, &str)]] = if app.searching {
        &[
            &[("Enter", "keep filter"), ("Esc", "clear")],
            &[("↑↓", "move")],
        ]
    } else if app.tab == Tab::Graph {
        &[
            &[("↑↓", "move"), ("/", "search"), ("Tab", "agents")],
            &[("x", "stop"), ("C", "stop cluster"), ("o", "open")],
            &[("h", "external"), ("a", "all")],
            &[("?", "help"), ("q", "quit")],
        ]
    } else {
        &[
            &[
                ("↑↓", "move"),
                ("/", "search"),
                ("e", "explain"),
                ("Tab", "graph"),
            ],
            &[("x", "stop"), ("X", "kill"), ("o", "open")],
            &[("s", "sort"), ("t", "proto"), ("d", "dev"), ("a", "all")],
            &[("?", "help"), ("q", "quit")],
        ]
    };
    let mut spans = vec![Span::raw(" ")];
    for (gi, g) in groups.iter().enumerate() {
        if gi > 0 {
            spans.push(Span::styled(" │ ", Style::new().fg(Color::Indexed(238))));
        }
        for (i, (k, label)) in g.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw(" "));
            }
            spans.push(key(k));
            spans.push(Span::styled(format!(" {label}"), theme::muted()));
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let [v] = Layout::vertical([Constraint::Length(h.min(area.height))])
        .flex(Flex::Center)
        .areas(area);
    let [r] = Layout::horizontal([Constraint::Length(w.min(area.width))])
        .flex(Flex::Center)
        .areas(v);
    r
}

fn draw_confirm(f: &mut Frame, app: &mut App) {
    let Modal::Confirm {
        plan,
        headline,
        agent_stops,
        scroll,
        max_scroll,
        ..
    } = &mut app.modal
    else {
        return;
    };
    let blocked = plan.is_blocked();
    let title = if blocked {
        " Can't stop this safely "
    } else if agent_stops.is_some() {
        " Review service stops "
    } else if plan
        .steps
        .iter()
        .any(|step| matches!(step, Step::SignalProcesses { force: true, .. }))
    {
        " Force kill? "
    } else if plan.target.starts_with("cluster ") {
        " Stop cluster? "
    } else {
        " Review stop "
    };
    let color = if blocked { Color::Yellow } else { Color::Red };
    let mut lines = vec![
        Line::from(Span::styled(safe_text(headline), theme::heading())),
        Line::raw(""),
    ];
    if let Some(stops) = agent_stops {
        lines.push(Line::from(Span::styled(
            "The agent session and its own ports stay running.",
            theme::title(),
        )));
        lines.push(Line::from(Span::styled(
            "Every service below is checked again before any stop starts.",
            theme::muted(),
        )));
        for reviewed in stops.plans() {
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                format!("{} · {}", reviewed.target(), safe_text(&reviewed.name)),
                theme::heading(),
            )));
            lines.extend(plan_lines(&reviewed.plan));
        }
    } else {
        lines.extend(plan_lines(plan));
    }
    let available_height = if f.area().height >= 10 {
        f.area().height - 2
    } else {
        f.area().height
    };
    let height = (lines.len() as u16)
        .saturating_add(6)
        .max(12)
        .min(available_height);
    let area = centered(f.area(), 92, height);
    f.render_widget(Clear, area);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(color))
        .title(Span::styled(title, Style::new().fg(color).bold()))
        .padding(Padding::horizontal(if area.width > 10 { 1 } else { 0 }));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let risk = match plan.risk {
        Risk::Low => Span::styled("low risk", Style::new().fg(Color::Green)),
        Risk::Medium => Span::styled("medium risk", Style::new().fg(Color::Yellow)),
        Risk::High => Span::styled("HIGH RISK", Style::new().fg(Color::Red).bold()),
    };
    let mut footer = vec![Line::from(vec![
        key("Enter/n"),
        Span::styled(if blocked { " close" } else { " cancel" }, theme::muted()),
    ])];
    if !blocked {
        footer[0].spans.extend([
            Span::raw("  "),
            Span::styled(" y ", Style::new().fg(Color::White).bg(Color::Red).bold()),
            Span::raw(" stop"),
        ]);
    }
    footer.push(Line::from(vec![
        risk,
        Span::styled(" · PgUp/PgDn scroll review", theme::muted()),
    ]));
    let footer = wrap_lines(footer, inner.width);
    let footer_height = (footer.len() as u16).min(inner.height);
    let [body, actions] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(footer_height)]).areas(inner);
    let lines = wrap_lines(lines, body.width.saturating_sub(1));
    *max_scroll = lines
        .len()
        .saturating_sub(usize::from(body.height))
        .min(usize::from(u16::MAX)) as u16;
    *scroll = (*scroll).min(*max_scroll);
    let line_count = lines.len();
    f.render_widget(Paragraph::new(lines).scroll((*scroll, 0)), body);
    if *max_scroll > 0 && body.width > 1 {
        let mut scrollbar = ScrollbarState::new(line_count)
            .position(usize::from(*scroll))
            .viewport_content_length(usize::from(body.height));
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None),
            body,
            &mut scrollbar,
        );
    }
    f.render_widget(Paragraph::new(footer), actions);
}

fn draw_explain(f: &mut Frame, app: &mut App) {
    let scroll = match &app.modal {
        Modal::Explain { scroll } => *scroll,
        _ => 0,
    };
    let Some(ex) = app.explanation() else { return };
    let area = centered(f.area(), 100, f.area().height.saturating_sub(4));
    f.render_widget(Clear, area);
    let mut lines = vec![
        Line::from(Span::styled(ex.headline.clone(), theme::heading())),
        Line::raw(""),
    ];
    for d in &ex.details {
        lines.push(Line::from(Span::styled(
            format!("• {d}"),
            Style::new().fg(Color::Gray),
        )));
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled("Recommended: ", theme::title()),
        Span::raw(ex.recommendation.clone()),
    ]));
    if let Some(plan) = &ex.plan {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled("Plan", theme::heading())));
        lines.extend(plan_lines(plan));
    }
    if !ex.commands.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled("Commands", theme::heading())));
        for c in &ex.commands {
            lines.push(Line::from(vec![
                Span::styled(" $ ", theme::muted()),
                Span::styled(c.clone(), Style::new().fg(Color::Green)),
            ]));
        }
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        key("x"),
        Span::styled(" stop   ", theme::muted()),
        key("↑↓"),
        Span::styled(" scroll   ", theme::muted()),
        key("any"),
        Span::styled(" close", theme::muted()),
    ]));
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .title(Span::styled(
            format!(" Why is :{} busy? ", ex.port),
            theme::title(),
        ))
        .padding(Padding::uniform(1));
    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        area,
    );
}

fn draw_help(f: &mut Frame, tab: Tab) {
    if tab == Tab::Agents {
        super::agents_ui::draw_help(f);
        return;
    }
    let area = centered(f.area(), 84, 27);
    f.render_widget(Clear, area);
    let rows: &[(&str, &str)] = if tab == Tab::Graph {
        &[
            ("↑ ↓ / j k", "Move service selection (PgUp/PgDn, g/G)"),
            ("/", "Search services, projects, clusters, :3000, pid:123"),
            (
                "Enter / e",
                "Explain the selected service's first local port",
            ),
            ("x", "Review a graceful stop of the service's local port"),
            ("X", "Review a force kill of the service's local port"),
            ("C", "Review stopping its cluster in dependency order"),
            ("Tab / v", "Next tab: Agents"),
            ("Shift+Tab", "Previous tab: Ports (selection follows)"),
            ("h", "Show/hide external hosts"),
            ("o / c", "Open / copy the selected service's local URL"),
            ("a", "Dev services and peers ↔ all services"),
            ("r / F5", "Refresh now (auto every 2 s)"),
            ("p", "Pause auto-refresh"),
            ("Ctrl+u", "Clear the current search while editing"),
            ("paste", "Text only while searching; ignored elsewhere"),
            ("q / Esc", "Quit (Esc clears an active filter first)"),
        ]
    } else {
        &[
            ("↑ ↓ / j k", "Move selection (PgUp/PgDn, g/G)"),
            ("/", "Search: text, :3000, 3000-3999, proto:udp, pid:123"),
            ("Enter / e", "Explain why the port is busy"),
            (
                "x / Del",
                "Stop gracefully (SIGTERM → SIGKILL) with confirmation",
            ),
            ("X", "Force kill (SIGKILL) with confirmation"),
            (
                "Tab / v",
                "Switch Ports → Graph → Agents (selection follows)",
            ),
            (
                "C",
                "Stop the selected service's cluster in dependency order",
            ),
            ("h", "Graph: show/hide external hosts"),
            ("o", "Open http://localhost:<port> in the browser"),
            ("c", "Copy URL to clipboard (OSC 52)"),
            ("s / S", "Cycle sort key / reverse"),
            ("t", "Protocol: TCP+UDP → TCP → UDP"),
            ("d", "Only dev servers"),
            ("m", "Only my processes"),
            ("a", "Listening only ↔ all sockets"),
            ("r / F5", "Refresh now (auto every 2 s)"),
            ("p", "Pause auto-refresh"),
            ("q / Esc", "Quit"),
        ]
    };
    let mut lines: Vec<Line> = rows
        .iter()
        .map(|(k, v)| {
            Line::from(vec![
                Span::styled(format!("{k:>11}  "), theme::key()),
                Span::raw(*v),
            ])
        })
        .collect();
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        "Colours: green dev · magenta data · blue container · yellow exposed",
        theme::muted(),
    )));
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .title(Span::styled(" Keys ", theme::title()))
        .padding(Padding::uniform(1));
    f.render_widget(Paragraph::new(lines).block(block), area);
}

#[cfg(test)]
mod tests {
    use super::{fit_spans, section};
    use ratatui::text::Span;

    #[test]
    fn header_stats_drop_whole_items_when_narrow() {
        let stats = || {
            vec![
                Span::raw("12 ports"),
                Span::raw(" · 3 dev"),
                Span::raw(" · 24 ms"),
            ]
        };
        let w = |v: Vec<Span<'static>>| v.iter().map(Span::width).sum::<usize>();
        assert_eq!(w(fit_spans(stats(), 100)), 8 + 8 + 8);
        assert_eq!(w(fit_spans(stats(), 20)), 16);
        assert_eq!(fit_spans(stats(), 10).len(), 1);
        assert!(fit_spans(stats(), 3).is_empty());
    }

    #[test]
    fn section_rule_fills_the_panel_width_exactly() {
        for w in [12u16, 30, 57, 120] {
            assert_eq!(section("Network", w).width(), usize::from(w));
        }
    }

    #[test]
    fn section_rule_never_overflows_a_tiny_panel() {
        let l = section("Container", 4);
        assert_eq!(l.width(), "CONTAINER ".len());
    }

    #[test]
    fn graph_search_renders_visible_filter_and_recoverable_empty_state() {
        use super::super::app::{App, Tab};
        use super::super::graph::tests::sample;
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut app = App::empty(false);
        app.tab = Tab::Graph;
        app.query = "hidden-ports-filter".into();
        app.graph.set_graph(sample());
        app.graph.set_query("missing-service".into());
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        terminal.draw(|frame| super::draw(frame, &mut app)).unwrap();
        let visible = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect::<String>();
        assert!(visible.contains("missing-service"));
        assert!(visible.contains("No services match this search. Press Esc to clear it."));
        assert!(!visible.contains("hidden-ports-filter"));
        assert!(!visible.contains("TCP+UDP"));
        assert!(!visible.contains("sorted by"));
        assert!(app.table_area.width > 0);
    }

    #[test]
    fn narrow_header_keeps_every_tab_whole_instead_of_overlapping_the_filters() {
        use super::super::app::{App, Tab};
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;
        for (width, chips) in [(60u16, false), (120, true)] {
            let mut app = App::empty(false);
            app.tab = Tab::Ports;
            let mut terminal = Terminal::new(TestBackend::new(width, 20)).unwrap();
            terminal.draw(|frame| super::draw(frame, &mut app)).unwrap();
            let buffer = terminal.backend().buffer();
            let header: String = (0..width)
                .map(|x| buffer.cell((x, 0)).unwrap().symbol().to_owned())
                .collect();
            assert!(
                header.contains("Ports") && header.contains("Graph") && header.contains("Agents"),
                "{header}"
            );
            assert_eq!(header.contains("Listening"), chips, "{header}");
        }
    }

    #[test]
    fn confirmation_preserves_cancel_and_risk_on_short_terminals_and_scrolls_full_review() {
        use super::super::app::{App, Modal};
        use holdmap_core::{ActionPlan, Protocol, Risk, Step, StopOptions, Target};
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;
        for (width, height) in [(80, 24), (40, 10), (32, 8)] {
            let mut app = App::empty(false);
            app.modal = Modal::Confirm {
                plan: Box::new(ActionPlan {
                    target: "3000".into(),
                    owners: Vec::new(),
                    summary: "Review".into(),
                    steps: (3000..3030)
                        .map(|port| Step::VerifyFree {
                            port,
                            protocol: Protocol::Tcp,
                            timeout_ms: 5000,
                        })
                        .collect(),
                    blocked: None,
                    warnings: vec!["Unique final warning\x1b\u{202e}".into()],
                    risk: Risk::High,
                    allow_protected: false,
                }),
                headline: "Service\x1b[31m\u{202e}".into(),
                agent_stops: None,
                scroll: 0,
                max_scroll: 0,
                reviewed_target: Some((Target::Port(3000), StopOptions::default())),
            };
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| super::draw(frame, &mut app)).unwrap();
            let visible = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert!(visible.contains("cancel"), "{width}x{height}: {visible}");
            assert!(visible.contains("HIGH RISK"), "{width}x{height}: {visible}");
            assert!(!visible.contains('\x1b'));
            assert!(!visible.contains('\u{202e}'));
            let Modal::Confirm {
                scroll, max_scroll, ..
            } = &mut app.modal
            else {
                unreachable!()
            };
            assert!(*max_scroll > 0);
            *scroll = *max_scroll;
            terminal.draw(|frame| super::draw(frame, &mut app)).unwrap();
            let visible = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert!(
                visible.contains("Unique final warning"),
                "{width}x{height}: {visible}"
            );
            assert!(visible.contains("cancel"));
        }
    }
}
