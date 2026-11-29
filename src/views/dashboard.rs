use super::*;
use std::path::Path;

pub(super) fn draw(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let Some((paths, config)) = active_config(app) else {
        frame.render_widget(
            Paragraph::new("No event selected. Press e to open the events list or c to create one.")
                .block(panel(&app.theme, "Dashboard"))
                .style(Style::default().fg(app.theme.dim).bg(app.theme.bg)),
            area,
        );
        return;
    };
    if area.width < 100 {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Percentage(15),
                Constraint::Percentage(16),
                Constraint::Percentage(14),
                Constraint::Percentage(18),
                Constraint::Percentage(18),
                Constraint::Percentage(9),
                Constraint::Min(10),
            ])
            .split(area);
        draw_countdown(frame, app, &config, rows[0]);
        draw_overview(frame, app, &config, rows[1]);
        draw_timeline(frame, app, &config, rows[2]);
        draw_readiness(frame, app, &config, rows[3]);
        draw_team_health(frame, app, &paths, &config, rows[4]);
        draw_mentors(frame, app, root, &config, rows[5]);
        draw_activity(frame, app, &paths, &config, rows[6]);
        return;
    }

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(27),
            Constraint::Percentage(22),
            Constraint::Percentage(27),
            Constraint::Min(8),
        ])
        .split(area);
    let top = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(rows[0]);
    draw_countdown(frame, app, &config, top[0]);
    draw_overview(frame, app, &config, top[1]);
    let middle = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(rows[1]);
    draw_timeline(frame, app, &config, middle[0]);
    draw_readiness(frame, app, &config, middle[1]);
    draw_team_health(frame, app, &paths, &config, rows[2]);
    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(rows[3]);
    draw_mentors(frame, app, root, &config, bottom[0]);
    draw_activity(frame, app, &paths, &config, bottom[1]);
}
