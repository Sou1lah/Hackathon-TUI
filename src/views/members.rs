use super::*;

pub(super) fn draw(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let members = match member_leaderboard(app) {
        Ok(members) => members,
        Err(error) => {
            frame.render_widget(
                Paragraph::new(error)
                    .block(panel(&app.theme, "Member leaderboard"))
                    .style(Style::default().fg(app.theme.err).bg(app.theme.bg))
                    .wrap(Wrap { trim: true }),
                area,
            );
            return;
        }
    };
    let mut rank = 0usize;
    let rows = members
        .into_iter()
        .map(|member| {
            let rank_text = if member.commits == 0 {
                "-".to_string()
            } else {
                rank += 1;
                match rank {
                    1 => "*1*".to_string(),
                    2 => "*2*".to_string(),
                    3 => "*3*".to_string(),
                    n => format!("#{n}"),
                }
            };
            (member_key(&member), vec![
                Cell::from(rank_text).style(Style::default().fg(app.theme.accent2).add_modifier(Modifier::BOLD)),
                Cell::from(format!("#{:02} {}", member.team_id, member.team_name)),
                Cell::from(member.name),
                Cell::from(if member.github.is_empty() {
                    "-".into()
                } else {
                    format!("@{}", member.github)
                }),
                Cell::from(format!("{}c", member.commits))
                    .style(Style::default().fg(app.theme.accent)),
                Cell::from(ago(member.last)).style(Style::default().fg(app.theme.dim)),
            ])
        })
        .collect();
    draw_table(
        frame,
        app,
        area,
        rows,
        ["Rank", "Team", "Member", "GitHub", "Commits", "Last Active"],
        Some(app.selected),
        "Members leaderboard · commits, then latest activity · r refresh team · R refresh all · x report",
    );
}
