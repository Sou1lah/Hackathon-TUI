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
        let rank = rank_of.get(&team.id).copied();
        let rank_str = match rank {
            Some(1) => "*1*".to_string(),
            Some(2) => "*2*".to_string(),
            Some(3) => "*3*".to_string(),
            Some(n) => format!("#{n}"),
            None => "-".into(),
        };
        let rank_color = match rank {
            Some(1) => app.theme.ok,
            Some(2 | 3) => app.theme.accent,
            _ => app.theme.fg,
        };
        // Typed criterion: its value on the day it is scored, or which day scores it.
        let crit_str = |crit: usize| {
            let day = (0..crate::judging::DAYS).find(|&d| crate::judging::day_criteria(d).contains(&crit)).unwrap_or(0);
            let max = judging.rubric.get(crit).map_or(0, |c| c.max);
            match judging.score(team.id, day) {
                Some(s) => format!("{}/{max}", s.values.get(crit).copied().unwrap_or(0)),
                None if day == day_idx => format!("-/{max}"),
                None => format!("- (Day {})", day + 1),
            }
        };
        let tot_str = judging
            .total(team.id, day_idx)
            .map(|t| format!("{t}/{}", judging.day_max(day_idx)))
            .unwrap_or_else(|| "-".into());

        rows.push((team_key(&paths, team), vec![
            Cell::from(rank_str).style(Style::default().fg(rank_color).add_modifier(Modifier::BOLD)),
            Cell::from(format!("{:02}", team.id)),
            Cell::from(team.name.clone()),
            Cell::from(team.phone.as_deref().unwrap_or("-").to_string()).style(Style::default().fg(app.theme.dim)),
            Cell::from(presence_text(&judging.tally(team.id, None))),
            Cell::from(crit_str(crate::judging::VALIDATION)),
            Cell::from(crit_str(crate::judging::POWERPOINT)),
            Cell::from(crit_str(crate::judging::CREATIVITY)),
            Cell::from(tot_str).style(Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD)),
            Cell::from(format!("{:.1}%", judging.weighted(team.id)))
                .style(Style::default().fg(app.theme.accent2).add_modifier(Modifier::BOLD)),
        ]));
    }

    let name = |crit: usize| judging.rubric.get(crit).map_or("?", |c| c.name.as_str()).to_string();
    // Mark the field that +/- edits.
    let focus = |crit: usize| {
        if app.score_col == crit && crate::judging::day_criteria(day_idx).contains(&crit) {
            format!("> {}", name(crit))
        } else {
            name(crit)
        }
    };
    let (v, pp, cr) = (focus(crate::judging::VALIDATION), focus(crate::judging::POWERPOINT), focus(crate::judging::CREATIVITY));
    let headers = ["Rank", "ID", "Team", "Phone", "Presence (all nights)", &v as &str, &pp as &str, &cr as &str, "Day Total", "Result"];

    let title = format!(
        "Scoring Board · 25% each: presence, validation, PowerPoint, creativity · Day {} ({}) · d day · c field · +/- points · e type all · L lock · x report · [{}]",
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

/// "6/8" plus who was out, e.g. "6/7 · out 1 boy · 1 girl away ok". Excused girls are not in the /N.
pub(super) fn presence_text(t: &crate::judging::Tally) -> String {
    if t.marked == 0 {
        return "-".into();
    }
    let unknown = t.counted() - t.present - t.boys_out;
    let mut out = Vec::new();
    if t.boys_out > 0 {
        out.push(format!("{} boy{}", t.boys_out, if t.boys_out > 1 { "s" } else { "" }));
    }
    if unknown > 0 {
        out.push(format!("{unknown} ?"));
    }
    if t.counted() == 0 {
        return format!("{} girl{} away ok (full)", t.excused, if t.excused > 1 { "s" } else { "" });
    }
    let mut text = format!("{}/{}", t.present, t.counted());
    if !out.is_empty() {
        text += &format!(" · out {}", out.join(" "));
    }
    if t.excused > 0 {
        text += &format!(" · {} girl{} away ok", t.excused, if t.excused > 1 { "s" } else { "" });
    }
    text
}
