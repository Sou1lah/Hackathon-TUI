use super::*;
use crate::judging::{Judging, Mark};

/// Night roll call: one row per member, marked with single keys instead of paper.
pub(super) fn draw(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let Some((paths, config)) = active_config(app) else {
        frame.render_widget(
            Paragraph::new("No event selected.")
                .block(panel(&app.theme, "Presence"))
                .style(Style::default().fg(app.theme.dim).bg(app.theme.bg)),
            area,
        );
        return;
    };
    let judging = Judging::load(&paths.config).unwrap_or_default();
    let night = presence_night(app, &judging);
    let mark_cell = |mark: Option<Mark>| match mark {
        Some(Mark::Present) => Cell::from("present").style(Style::default().fg(app.theme.ok)),
        Some(Mark::Home) => Cell::from("went home").style(Style::default().fg(app.theme.err)),
        Some(Mark::Absent) => Cell::from("absent").style(Style::default().fg(app.theme.err)),
        None => Cell::from("-").style(Style::default().fg(app.theme.dim)),
    };
    let mut rows = Vec::new();
    for team in &config.teams {
        let t = judging.tally(team.id, Some(night));
        let all = judging.tally(team.id, None);
        for member in &team.members {
            let gender = match judging.gender(team.id, &member.name) {
                "F" => "girl",
                "M" => "boy",
                _ => "-",
            };
            rows.push((format!("{} {}", team.name, member.name), vec![
                Cell::from(format!("#{:02} {}", team.id, team.name)),
                Cell::from(member.name.clone()),
                Cell::from(gender),
                mark_cell(judging.mark(night, team.id, &member.name)),
                mark_cell(judging.mark(night.saturating_sub(1), team.id, &member.name)),
                Cell::from(if t.marked == 0 { "-".into() } else { format!("{}/{}", t.present, t.counted()) })
                    .style(Style::default().fg(app.theme.accent)),
                Cell::from(if all.marked == 0 { "-".into() } else { format!("{}/{}", all.present, all.counted()) }),
            ]));
        }
    }
    let (present, marked) = config.teams.iter().fold((0, 0), |(p, m), team| {
        let t = judging.tally(team.id, Some(night));
        (p + t.present, m + t.counted())
    });
    let label = judging.presence.label(night);
    let prev = judging.presence.label(night.saturating_sub(1));
    let title = format!(
        "Presence · {label} · {present}/{marked} present (girls away excused) · p present · w went home · a absent · Space cycle · P whole team present · f girl · b boy · Bksp clear · n/N night"
    );
    let headers = ["Team", "Member", "Sex", &label as &str, &prev as &str, "Team (this one)", "All nights"];
    draw_table(frame, app, area, rows, headers, Some(app.selected), &title);
}
