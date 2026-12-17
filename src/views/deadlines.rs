use super::*;
use crate::agenda::{EventChecklist, day_heading};

pub(super) fn draw(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let Some((paths, config)) = active_config(app) else {
        frame.render_widget(
            Paragraph::new("No event selected.")
                .block(panel(&app.theme, "Deadlines Checklist"))
                .style(Style::default().fg(app.theme.dim).bg(app.theme.bg)),
            area,
        );
        return;
    };

    let checklist = EventChecklist::load(&paths.config);
    let today = Local::now().format("%Y-%m-%d").to_string();
    let headings: Vec<String> = (0..4).map(|day| day_heading(&config.start, day)).collect();
    let rows = checklist
        .items
        .iter()
        .map(|item| {
            let heading = headings.get(item.day_idx).cloned().unwrap_or_default();
            let is_today = heading.ends_with(&today);
            let (chk, chk_style) = if item.done {
                ("[x]", Style::default().fg(app.theme.ok).add_modifier(Modifier::BOLD))
            } else {
                ("[ ]", Style::default().fg(app.theme.warn))
            };
            let (status, status_style) = match (item.done, is_today) {
                (true, _) => ("done", Style::default().fg(app.theme.ok)),
                (false, true) => ("today", Style::default().fg(app.theme.warn).add_modifier(Modifier::BOLD)),
                (false, false) => ("open", Style::default().fg(app.theme.dim)),
            };
            let day = if is_today { format!("{heading} *") } else { heading };
            (checklist_key(item, &config.start), vec![
                Cell::from(chk).style(chk_style),
                Cell::from(day).style(Style::default().fg(app.theme.accent)),
                Cell::from(item.time.clone()),
                Cell::from(item.title.clone()),
                Cell::from(status).style(status_style),
            ])
        })
        .collect();

    let done = checklist.items.iter().filter(|i| i.done).count();
    let title = format!(
        "Event Checklist Thu-Sun · {done}/{} done · Space toggle · x report",
        checklist.items.len()
    );
    let widths = vec![
        Constraint::Length(5),
        Constraint::Length(22),
        Constraint::Length(14),
        Constraint::Fill(1),
        Constraint::Length(7),
    ];
    draw_table_sized(frame, app, area, rows, ["Done", "Day", "Time", "Event", "Status"], Some(app.selected), &title, widths);
}
