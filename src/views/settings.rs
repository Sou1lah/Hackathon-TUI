use super::super::{theme, AppState, Theme};
use crate::widgets::panel::panel;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Paragraph, Wrap},
    Frame,
};

pub(super) fn render(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let columns = if area.width < 100 {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Percentage(30),
                Constraint::Percentage(35),
                Constraint::Min(8),
            ])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(30),
                Constraint::Percentage(28),
                Constraint::Percentage(42),
            ])
            .split(area)
    };
    draw_theme_list(frame, app, columns[0]);
    draw_controls(frame, app, columns[1]);
    draw_judging_options(frame, app, columns[2]);
}

fn draw_judging_options(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let judging = app.event.as_ref()
        .and_then(|p| crate::judging::Judging::load(&p.config).ok())
        .unwrap_or_default();

    let mut lines = vec![
        Line::from(Span::styled(
            "Event & Judging Options",
            Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "↑/↓ move · Enter / Space toggle/edit",
            Style::default().fg(app.theme.dim),
        )),
        Line::from(""),
    ];

    let total_fields = crate::judging::field_count();
    for i in 0..total_fields {
        let label = crate::judging::field_label(i);
        let val = judging.field_value(i);
        let is_sel = i == app.settings_index;
        let is_bool = crate::judging::is_bool_field(i);

        let selector = if is_sel { "▌ " } else { "  " };
        let mut spans = vec![
            Span::styled(selector, Style::default().fg(app.theme.accent)),
            Span::styled(
                format!("{:<26} ", label),
                if is_sel {
                    Style::default().fg(app.theme.fg).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(app.theme.fg)
                },
            ),
        ];

        if is_bool {
            let on = val == "on";
            spans.push(Span::styled(
                if on { "[ON]" } else { "[OFF]" },
                Style::default().fg(if on { app.theme.ok } else { app.theme.dim }).add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(
                val,
                Style::default().fg(if is_sel { app.theme.accent2 } else { app.theme.dim }),
            ));
        }

        let line = Line::from(spans);
        lines.push(if is_sel {
            line.style(Style::default().bg(app.theme.sel))
        } else {
            line
        });
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(panel(&app.theme, "Event & Scoring Settings"))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg2))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn draw_theme_list(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let mut lines = Vec::new();
    for name in Theme::NAMES {
        let palette = Theme::builtin(name).unwrap_or_else(|_| Theme::monochrome());
        let active = name == app.theme.name;
        let mut spans = vec![Span::styled(
            if active { "▌ " } else { "  " },
            Style::default().fg(app.theme.accent),
        )];
        for color in [
            palette.bg,
            palette.accent,
            palette.accent2,
            palette.ok,
            palette.warn,
            palette.err,
        ] {
            spans.push(Span::styled("  ", Style::default().bg(color)));
        }
        spans.push(Span::styled(
            format!(" {name}"),
            if active {
                Style::default()
                    .fg(app.theme.fg)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(app.theme.dim)
            },
        ));
        let line = Line::from(spans);
        lines.push(if active {
            line.style(Style::default().bg(app.theme.sel))
        } else {
            line
        });
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel(&app.theme, "Theme"))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg2)),
        area,
    );
}

fn draw_controls(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let accent = app.theme_file.theme.accent.as_deref().unwrap_or("");
    let default_accent = Theme::builtin(&app.theme.name)
        .map(|theme| theme.accent)
        .unwrap_or(app.theme.accent);
    let accents = Theme::ACCENTS.iter().map(|value| {
        let color = if value.is_empty() {
            default_accent
        } else {
            theme::parse_color(value).unwrap_or(app.theme.dim)
        };
        Span::styled(
            if *value == accent { " [●] " } else { "  ●  " },
            Style::default().fg(color),
        )
    });
    let mut lines = vec![
        Line::from(Span::styled(
            "Accent  (a)",
            Style::default().fg(app.theme.dim),
        )),
        Line::from(accents.collect::<Vec<_>>()),
        Line::from(""),
        Line::from(Span::styled(
            "Border  (b)",
            Style::default().fg(app.theme.dim),
        )),
    ];
    for (index, border) in Theme::BORDERS.iter().enumerate() {
        let style = if index == border_index(app.theme_file.theme.border) {
            Style::default()
                .fg(app.theme.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(app.theme.fg)
        };
        lines.push(Line::from(Span::styled(
            format!("({}) {border}", if index == border_index(app.theme_file.theme.border) {
                "•"
            } else {
                " "
            }),
            style,
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "t theme · a accent · b border · j/k option · Space edit · r rule",
        Style::default().fg(app.theme.dim),
    )));
    if let Some(error) = &app.theme_error {
        lines.push(Line::from(Span::styled(
            error.clone(),
            Style::default().fg(app.theme.err),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Event rules",
        Style::default()
            .fg(app.theme.accent)
            .add_modifier(Modifier::BOLD),
    )));
    match app
        .event
        .as_ref()
        .and_then(|paths| super::super::read_config(&paths.config).ok())
    {
        Some(config) if !config.rules.is_empty() => {
            lines.extend(
                config
                    .rules
                    .iter()
                    .map(|rule| Line::from(format!("  {rule}"))),
            );
        }
        Some(_) => lines.push(Line::from(Span::styled(
            "-",
            Style::default().fg(app.theme.dim),
        ))),
        None => lines.push(Line::from(Span::styled(
            "No event selected",
            Style::default().fg(app.theme.dim),
        ))),
    }
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(panel(&app.theme, "Controls"))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg2))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn border_index(border: theme::BorderStyle) -> usize {
    match border {
        theme::BorderStyle::Rounded => 0,
        theme::BorderStyle::Plain => 1,
        theme::BorderStyle::Double => 2,
    }
}

