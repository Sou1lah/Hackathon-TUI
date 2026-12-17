use super::*;
use crate::judging::Judging;

pub(super) fn draw(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let rows = load_table_rows(app)
        .into_iter()
        .flat_map(|(paths, config)| {
            let judging = Judging::load(&paths.config).unwrap_or_default();
            config.teams.into_iter().map(move |team| {
                let activity = stats(&paths, &team);
                let team_state = if team.repo.trim().is_empty() {
                    "NO REPO"
                } else if activity.last.is_none() {
                    "NO COMMITS"
                } else {
                    state(&paths, &team, &activity)
                };
                let member_style = if team.members.len() > MAX_MEMBERS {
                    app.theme.err
                } else if team.members.len() < MIN_MEMBERS {
                    app.theme.warn
                } else {
                    app.theme.fg
                };
                let slides_files = judging.slide_files(&paths.config, team.id);
                let (slide_stat, slide_sev) = judging.slide_status(&slides_files);
                let (slide_label, slide_color) = match slide_sev {
                    0 => (format!("[OK] {slide_stat}"), app.theme.ok),
                    1 => (format!("[!] {slide_stat}"), app.theme.warn),
                    _ => (format!("[x] {slide_stat}"), app.theme.dim),
                };
                let phone_str = team.phone.as_deref().unwrap_or("-").to_string();

                let pulse_sym = if team_state == "ACTIVE" {
                    ["●", "•", "·", "•"][current_anim_frame(250, 4)]
                } else {
                    "●"
                };
                let state_label = match &team.locked_at {
                    Some(_) => format!("{pulse_sym} {team_state} · locked"),
                    None => format!("{pulse_sym} {team_state}"),
                };

                (team_key(&paths, &team), vec![
                    Cell::from(format!("{:02}", team.id)),
                    Cell::from(team.name),
                    Cell::from(team.seat.unwrap_or_else(|| "-".into())),
                    Cell::from(phone_str).style(Style::default().fg(app.theme.accent)),
                    Cell::from(format!("{}/{}", team.members.len(), MAX_MEMBERS))
                        .style(Style::default().fg(member_style)),
                    Cell::from(if team.repo.is_empty() {
                        "-".into()
                    } else {
                        team.repo
                    }),
                    Cell::from(slide_label).style(Style::default().fg(slide_color)),
                    Cell::from(state_label)
                        .style(Style::default().fg(state_color(&app.theme, team_state))),
                    Cell::from(format!("{}c", activity.commits)).style(Style::default().fg(app.theme.accent)),
                ])
            })
        })
        .collect();
    draw_table(
        frame,
        app,
        area,
        rows,
        ["ID", "Team", "Seat", "Leader Phone", "Members", "Repo", "Presentation", "State", "Commits"],
        Some(app.selected),
        "Teams · Enter details · e edit · n new · D delete · a add repo · r refresh team · R refresh all · x report",
    );
}
