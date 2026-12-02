use super::*;
use std::path::Path;

pub(super) fn draw_events(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let rows = list_events(root)
        .unwrap_or_default()
        .iter()
        .map(|slug| match event_overview(root, slug) {
            Ok((paths, config, progress, needs)) => {
                let phase = event_phase(&config);
                let has_goals = load_mentor(&paths).ok().is_some_and(|mentor| {
                    config.teams.iter().any(|team| {
                        mentor
                            .get(&team.id.to_string())
                            .is_some_and(|data| !data.goals.is_empty())
                    })
                });
                (String::new(), vec![
                    Cell::from(slug.clone()),
                    Cell::from(config.event),
                    Cell::from(config.start),
                    Cell::from(config.deadline),
                    Cell::from(config.teams.len().to_string()),
                    Cell::from(phase).style(Style::default().fg(phase_color(&app.theme, phase))),
                    Cell::from(if has_goals {
                        text_bar(progress as usize, 8)
                    } else {
                        "-".into()
                    })
                    .style(Style::default().fg(if has_goals {
                        app.theme.accent2
                    } else {
                        app.theme.dim
                    })),
                    Cell::from(if needs == 0 {
                        "-".into()
                    } else {
                        needs.to_string()
                    })
                    .style(Style::default().fg(if needs == 0 {
                        app.theme.dim
                    } else {
                        app.theme.err
                    })),
                ])
            }
            Err(error) => (String::new(), vec![
                Cell::from(slug.clone()),
                Cell::from(error),
                Cell::from(""),
                Cell::from(""),
                Cell::from(""),
                Cell::from(""),
                Cell::from(""),
                Cell::from(""),
            ]),
        })
        .collect();
    draw_table(
        frame,
        app,
        area,
        rows,
        [
            "Slug", "Event", "Start", "Deadline", "Teams", "Status", "Goals", "Needs",
        ],
        Some(app.selected),
        "Event picker · Enter switch · c create · m mentor queue",
    );
}

pub(super) fn draw_event(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let Some(paths) = &app.event else {
        frame.render_widget(
            Paragraph::new("No event selected")
                .block(panel(&app.theme, "Event"))
                .style(Style::default().fg(app.theme.dim).bg(app.theme.bg)),
            area,
        );
        return;
    };
    let Ok(config) = read_config(&paths.config) else {
        frame.render_widget(
            Paragraph::new("Unable to read event data")
                .block(panel(&app.theme, "Event"))
                .style(Style::default().fg(app.theme.err).bg(app.theme.bg)),
            area,
        );
        return;
    };
    let mentor = load_mentor(paths).unwrap_or_default();
    let rows = config
        .teams
        .iter()
        .map(|team| {
            let activity = stats(paths, team);
            let data = mentor.get(&team.id.to_string()).cloned().unwrap_or_default();
            let team_state = state(paths, team, &activity);
            (String::new(), vec![
                Cell::from(format!("{:02}", team.id)),
                Cell::from(team.name.clone()),
                Cell::from(team.seat.clone().unwrap_or_else(|| "-".into())),
                Cell::from(team_state)
                    .style(Style::default().fg(state_color(&app.theme, team_state))),
                Cell::from(if data.goals.is_empty() {
                    "-".into()
                } else {
                    text_bar(goal_percent(&data) as usize, 8)
                })
                .style(Style::default().fg(if data.goals.is_empty() {
                    app.theme.dim
                } else {
                    app.theme.accent2
                })),
                Cell::from(activity.commits.to_string()),
                Cell::from(ago(activity.last)),
                Cell::from(activity.spark.clone()),
                Cell::from(flags(&activity)),
                Cell::from(if data.needs { "NEEDS" } else { "-" })
                    .style(Style::default().fg(if data.needs {
                        app.theme.err
                    } else {
                        app.theme.dim
                    })),
            ])
        })
        .collect();
    let title = format!("{} · {} · Enter opens team", config.event, countdown(&config));
    draw_table(
        frame,
        app,
        area,
        rows,
        [
            "ID", "Team", "Seat", "State", "Goals", "Commits", "Last", "12h", "Flags", "Needs",
        ],
        Some(app.selected),
        &title,
    );
}
