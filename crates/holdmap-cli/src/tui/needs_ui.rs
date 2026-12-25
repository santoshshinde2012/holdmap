//! Needs you tab: the same attention rules as `holdmap needs`, Home and MCP `list_needs`.

use super::agents_view::safe_text;
use super::app::App;
use super::theme;
use super::ui::{ACCENT, MUTED};
use holdmap_core::attention::Urgency;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    let [list_area, detail_area] = ratatui::layout::Layout::vertical([
        ratatui::layout::Constraint::Min(4),
        ratatui::layout::Constraint::Length(6),
    ])
    .areas(area);
    let items: Vec<ListItem> = if app.needs.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "Nothing needs you right now.",
            theme::muted(),
        )))]
    } else {
        app.needs
            .iter()
            .map(|item| {
                let mark = match item.severity {
                    Urgency::High => Span::styled(
                        "high  ",
                        Style::new()
                            .fg(ratatui::style::Color::Red)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Urgency::Medium => Span::styled(
                        "medium",
                        Style::new()
                            .fg(ratatui::style::Color::Yellow)
                            .add_modifier(Modifier::BOLD),
                    ),
                };
                ListItem::new(Line::from(vec![
                    mark,
                    Span::raw(" "),
                    Span::raw(safe_text(&item.title)),
                ]))
            })
            .collect()
    };
    let mut state = ListState::default();
    if !app.needs.is_empty() {
        state.select(Some(app.needs_idx.min(app.needs.len() - 1)));
    }
    f.render_stateful_widget(
        List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Needs you ")
                    .border_style(Style::new().fg(ACCENT)),
            )
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED)),
        list_area,
        &mut state,
    );
    let detail = app
        .needs
        .get(app.needs_idx)
        .map(|item| safe_text(&item.detail))
        .unwrap_or_else(|| "Exposed ports, unpinned MCP servers, analyzer findings, leftover servers, rising RAM and changed skills or configs appear here.".into());
    f.render_widget(
        Paragraph::new(detail).wrap(Wrap { trim: true }).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Why ")
                .border_style(Style::new().fg(MUTED)),
        ),
        detail_area,
    );
}
