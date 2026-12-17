use super::*;

pub(super) fn draw(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let rows = load_table_rows(app)
        .into_iter()
        .flat_map(|(paths, config)| {
            config.teams.into_iter().map(move |team| {
                let activity = stats(&paths, &team);
                let team_state = state(&paths, &team, &activity).to_string();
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
                    Cell::from(config.event.clone()),
                    Cell::from(team.name.clone()),
                    Cell::from(if team.repo.is_empty() {
                        "-".into()
                    } else {
                        team.repo.clone()
                    }),
                    Cell::from(team.seat.clone().unwrap_or_else(|| "-".into())),
                    Cell::from(state_label)
                        .style(Style::default().fg(state_color(&app.theme, &team_state))),
                    Cell::from(format!("{}c", activity.commits)).style(Style::default().fg(app.theme.accent)),
                    Cell::from(branch_summary(&activity)),
                ])
            })
        })
        .collect();
    draw_table(
        frame,
        app,
        area,
        rows,
        ["Event", "Team", "Repo", "Seat", "State", "Commits", "Branches"],
        Some(app.selected),
        "Projects · read-only repository references · a add repo · b backup all · r refresh team · R refresh all · x report",
    );
}
