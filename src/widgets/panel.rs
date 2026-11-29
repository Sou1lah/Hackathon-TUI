use ratatui::{
    style::{Modifier, Style},
    widgets::{Block, Borders},
};

use crate::theme::Theme;

pub fn panel<'a>(theme: &Theme, title: impl Into<ratatui::text::Line<'a>>) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(theme.border_type)
        .border_style(Style::default().fg(theme.border))
        .title_style(
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )
        .title(title)
        .style(Style::default().bg(theme.bg).fg(theme.fg))
}
