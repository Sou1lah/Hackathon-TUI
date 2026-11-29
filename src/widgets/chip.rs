use ratatui::{style::Style, text::Span};

use crate::theme::Theme;

pub fn chip<'a>(label: impl Into<String>, theme: &Theme) -> Span<'a> {
    Span::styled(
        format!(" {} ", label.into()),
        Style::default().fg(theme.accent2).bg(theme.sel),
    )
}
