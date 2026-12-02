use super::*;
use crate::judging::Judging;

pub(super) fn draw(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let Some((paths, config)) = active_config(app) else {
        frame.render_widget(
            Paragraph::new("No event selected.")
                .block(panel(&app.theme, "Scoring Board"))
                .style(Style::default().fg(app.theme.dim).bg(app.theme.bg)),
            area,
        );
        return;
    };

    let judging = Judging::load(&paths.config).unwrap_or_default();
    let day_idx = app.score_day.min(1);
    let day_label = judging.days[day_idx].label.clone();
    let is_locked = judging.locked_count(day_idx) == config.teams.len();

    let mut order: Vec<(u8, u32, f64)> = config
        .teams
        .iter()
        .map(|team| {
            let total = judging.total(team.id, day_idx).unwrap_or(0);
            (team.id, total, judging.weighted(team.id))
        })
        .collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal)));
    let rank_of: std::collections::BTreeMap<u8, usize> = order
        .iter()
        .filter(|(id, _, _)| judging.total(*id, day_idx).is_some())
        .enumerate()
        .map(|(index, (id, _, _))| (*id, index + 1))
        .collect();

    let mut rows = Vec::new();
    for team in &config.teams {
        let (p, pr, proj, tw) = match judging.scores.get(&team.id).and_then(|s| s.get(day_idx)) {
            Some(ds) if !ds.values.is_empty() => {
                let v = &ds.values;
                let p = v.first().copied().unwrap_or(0);
                let pr = v.get(1).copied().unwrap_or(0);
                let proj = v.get(2).copied().unwrap_or(0);
                let tw = v.get(3).copied().unwrap_or(0);
                (p, pr, proj, tw)
            }
            _ => (0, 0, 0, 0),
        };

        let d1_tot = judging.total(team.id, 0);
        let d2_tot = judging.total(team.id, 1);
        let weighted = judging.weighted(team.id);
        let rank = rank_of.get(&team.id).copied();
        let rank_str = match rank {
            Some(1) => "*1*".to_string(),
            Some(2) => "*2*".to_string(),
            Some(3) => "*3*".to_string(),
            Some(n) => format!("#{n}"),
            None => "-".into(),
        };

        let phone_str = team.phone.as_deref().unwrap_or("-").to_string();

        let (p_str, tw_str, pr_str, proj_str, tot_str) = if day_idx == 0 {
            // Day 1: Presence & Participation evaluated; Presentation & Final Result are N/A (Day 2 only)
            let tot = p as u32 + tw as u32;
            (
                format!("{p}/5"),
                format!("{tw}/5"),
                "- (Day 2)".into(),
                "- (Day 2)".into(),
                format!("{tot}/10"),
            )
        } else {
            // Day 2: All 4 evaluated
            let tot = p as u32 + tw as u32 + pr as u32 + proj as u32;
            (
                format!("{p}/5"),
                format!("{tw}/5"),
                format!("{pr}/5"),
                format!("{proj}/5"),
                format!("{tot}/20"),
            )
        };

        let d1_str = d1_tot.map(|s| format!("{s}/{}", judging.day_max(0))).unwrap_or_else(|| "-".into());
        let d2_str = d2_tot.map(|s| format!("{s}/{}", judging.day_max(1))).unwrap_or_else(|| "-".into());
        let w_str = format!("{:.1}%", weighted);

        let rank_color = match rank {
            Some(1) => app.theme.ok,
            Some(2 | 3) => app.theme.accent,
            _ => app.theme.fg,
        };

        rows.push((team_key(&paths, team), vec![
            Cell::from(rank_str).style(Style::default().fg(rank_color).add_modifier(Modifier::BOLD)),
            Cell::from(format!("{:02}", team.id)),
            Cell::from(team.name.clone()),
            Cell::from(phone_str).style(Style::default().fg(app.theme.dim)),
            Cell::from(p_str),
            Cell::from(tw_str),
            Cell::from(pr_str),
            Cell::from(proj_str),
            Cell::from(tot_str).style(Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD)),
            Cell::from(d1_str),
            Cell::from(d2_str),
            Cell::from(w_str).style(Style::default().fg(app.theme.accent2).add_modifier(Modifier::BOLD)),
        ]));
    }

    // Mark the field that +/- edits.
    let focus = |label: &'static str, crit: usize| -> &'static str {
        if app.score_col == crit && crate::judging::day_criteria(day_idx).contains(&crit) {
            match crit {
                crate::judging::PRESENCE => "> Presence",
                crate::judging::PARTICIPATION => "> Participation",
                crate::judging::PRESENTATION => "> Presentation",
                _ => "> Final Result",
            }
        } else {
            label
        }
    };
    let headers = [
        "Rank",
        "ID",
        "Team",
        "Phone",
        focus("Presence", crate::judging::PRESENCE),
        focus("Participation", crate::judging::PARTICIPATION),
        focus("Presentation", crate::judging::PRESENTATION),
        focus("Final Result", crate::judging::FINAL),
        "Day Total",
        "Day 1",
        "Day 2",
        "Result",
    ];

    let title = format!(
        "Scoring Board · Day {} ({}) · d day · c field · +/- points · e type all · L lock · R report · [{}]",
        day_idx + 1,
        day_label,
        if is_locked { "LOCKED" } else { "OPEN" }
    );

    draw_table(
        frame,
        app,
        area,
        rows,
        headers,
        Some(app.selected),
        &title,
    );
}
