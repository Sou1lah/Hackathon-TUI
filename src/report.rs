//! One-key plain-text event report. Each run writes a new timestamped file to
//! `<event dir>/reports/`, so older reports are kept.

use chrono::Local;
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::agenda::{EventChecklist, day_heading};
use crate::judging::{Judging, day_criteria};

const RULE: &str = "--------------------------------------------------------------------------------";
const DOUBLE: &str = "================================================================================";

pub fn generate_text_report(config_path: &Path) -> Result<PathBuf, String> {
    let now = Local::now();
    let config: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(config_path).map_err(|e| format!("cannot read {}: {e}", config_path.display()))?,
    )
    .map_err(|e| format!("invalid config JSON: {e}"))?;
    let text = |key: &str| config.get(key).and_then(|v| v.as_str()).unwrap_or("-").to_string();
    let event = text("event");
    let start = text("start");

    let judging = Judging::load(config_path)?;
    let checklist = EventChecklist::load(config_path);
    let teams = config.get("teams").and_then(|v| v.as_array()).cloned().unwrap_or_default();

    let mut r = String::new();
    let mut line = |s: String| {
        r.push_str(&s);
        r.push('\n');
    };
    line(DOUBLE.into());
    line(format!("  {} - EVENT REPORT", event.to_uppercase()));
    line(DOUBLE.into());
    line(format!("Generated: {}", now.format("%Y-%m-%d %H:%M:%S")));
    line(format!("Kickoff:   {start}"));
    line(format!("Deadline:  {}", text("deadline")));
    line(format!("Teams:     {}", teams.len()));
    line(String::new());

    line("[1] SCORING".into());
    line(RULE.into());
    for day in 0..2 {
        line(format!(
            "Day {} ({}): {} = max {}",
            day + 1,
            judging.days[day].label,
            judging.criteria_names(day).replace(", ", " + "),
            judging.day_max(day)
        ));
    }
    line(format!(
        "Result: {} equal shares; Presence = members present / marked over all nights",
        judging.rubric.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")
    ));
    line(String::new());

    line("[2] TEAMS".into());
    line(RULE.into());
    let mut ranked: Vec<(u8, f64)> = teams
        .iter()
        .map(|t| t.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u8)
        .map(|id| (id, judging.weighted(id)))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (team, (id, pct)) in ranked.iter().filter_map(|(id, pct)| {
        teams
            .iter()
            .find(|t| t.get("id").and_then(|v| v.as_u64()) == Some(*id as u64))
            .map(|t| (t, (*id, *pct)))
    }) {
        let get = |key: &str| team.get(key).and_then(|v| v.as_str()).unwrap_or("-");
        let members: Vec<&str> = team
            .get("members")
            .and_then(|v| v.as_array())
            .map(|m| m.iter().filter_map(|m| m.get("name").and_then(|n| n.as_str())).collect())
            .unwrap_or_default();
        let (slides, _) = judging.slide_status(&judging.slide_files(config_path, id));
        line(format!("Team #{id:02}: {}   {pct:.1}%", get("name")));
        line(format!("  Project: {}", team.get("project").and_then(|v| v.as_str()).unwrap_or(get("name"))));
        line(format!("  Seat: {}  |  Phone: {}", get("seat"), get("phone")));
        line(format!("  Repo:    {}", get("repo")));
        line(format!("  Members: {}", members.join(", ")));
        line(format!("  Slides:  {slides}"));
        let t = judging.tally(id, None);
        line(format!(
            "  Presence: {}/{} (boys out: {}; girls away, excused: {})",
            t.present,
            t.counted(),
            t.boys_out,
            t.excused
        ));
        for day in 0..2 {
            let detail = match judging.score(id, day) {
                Some(s) => {
                    let parts: Vec<String> = day_criteria(day)
                        .iter()
                        .filter_map(|&i| judging.rubric.get(i).map(|c| (i, c)))
                        .map(|(i, c)| format!("{} {}/{}", c.name, s.values.get(i).copied().unwrap_or(0), c.max))
                        .collect();
                    format!(
                        "{} = {}/{}{}",
                        parts.join(", "),
                        judging.total(id, day).unwrap_or(0),
                        judging.day_max(day),
                        if s.locked { " [locked]" } else { "" }
                    )
                }
                None => "not scored".into(),
            };
            line(format!("  Day {}:   {detail}", day + 1));
        }
        line(String::new());
    }

    line("[3] EVENT CHECKLIST".into());
    line(RULE.into());
    let done = checklist.items.iter().filter(|i| i.done).count();
    line(format!("{done}/{} done", checklist.items.len()));
    for day in 0..4 {
        line(format!("=== {} ===", day_heading(&start, day)));
        for item in checklist.items.iter().filter(|i| i.day_idx == day) {
            line(format!("  [{}] {} {}", if item.done { "x" } else { " " }, item.time, item.title));
        }
    }
    line(DOUBLE.into());

    let dir = config_path.parent().unwrap_or(Path::new(".")).join("reports");
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join(format!("report-{}.txt", now.format("%Y%m%d-%H%M%S")));
    fs::write(&path, r).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}
