//! Judging data for one event: two judging days, presentation slots, slide files,
//! rubric scores and the extra event options shown in Settings.
//! Stored next to teams.json as judging.json. Never touches team repositories.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const DAYS: usize = 2;
/// Rubric indices. Participation is stored as the "Team Work" criterion.
pub const PRESENCE: usize = 0;
pub const PRESENTATION: usize = 1;
pub const FINAL: usize = 2;
pub const PARTICIPATION: usize = 3;

/// Criteria scored on a day, in display order: presence and participation every day,
/// presentation and final result once, on the last day.
pub fn day_criteria(day: usize) -> &'static [usize] {
    if day == 0 {
        &[PRESENCE, PARTICIPATION]
    } else {
        &[PRESENCE, PARTICIPATION, PRESENTATION, FINAL]
    }
}
const SLIDE_EXTS: [&str; 4] = ["pptx", "ppt", "odp", "pdf"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct JudgeDay {
    pub label: String,
    pub date: String,
    pub start: String,
    pub slot_min: u32,
    pub talk_min: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Criterion {
    pub name: String,
    pub max: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DayScore {
    pub values: Vec<u8>,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Judging {
    pub days: [JudgeDay; DAYS],
    pub weights: [u32; DAYS],
    pub rubric: Vec<Criterion>,
    pub slides_dir: String,
    pub viewer: String,
    pub require_pdf: bool,
    pub auto_next: bool,
    pub reveal: bool,
    pub warn_sec: u32,
    /// Short lines shown on the dashboard timeline (meals, games, checkpoints).
    #[serde(default = "default_agenda")]
    pub agenda: Vec<String>,
    /// team id -> one score per judging day
    pub scores: BTreeMap<u8, [DayScore; DAYS]>,
}

fn default_agenda() -> Vec<String> {
    vec![
        "Food 12:30 and 19:30".into(),
        "Games and trivia 16:00".into(),
        "Coffee all day".into(),
    ]
}

impl Default for JudgeDay {
    fn default() -> Self {
        Self {
            label: "Interviews".into(),
            date: "2026-11-27".into(),
            start: "14:00".into(),
            slot_min: 20,
            talk_min: 15,
        }
    }
}

impl Default for Judging {
    fn default() -> Self {
        Self {
            days: [
                JudgeDay::default(),
                JudgeDay {
                    label: "Presentations".into(),
                    date: "2026-11-28".into(),
                    start: "14:30".into(),
                    slot_min: 10,
                    talk_min: 5,
                },
            ],
            weights: [40, 60],
            rubric: vec![
                Criterion { name: "Presence".into(), max: 5 },
                Criterion { name: "Presentation".into(), max: 5 },
                Criterion { name: "Final Project".into(), max: 5 },
                Criterion { name: "Participation".into(), max: 5 },
            ],
            slides_dir: "slides".into(),
            viewer: "xdg-open".into(),
            require_pdf: false,
            auto_next: true,
            reveal: false,
            warn_sec: 60,
            agenda: default_agenda(),
            scores: BTreeMap::new(),
        }
    }
}

/// Settings fields, in display order. Bool fields toggle with Space, the rest edit as text.
pub const FIELDS: [&str; 18] = [
    "Day 1 label",
    "Day 1 date",
    "Day 1 first slot",
    "Day 1 slot length (min)",
    "Day 1 talk timer (min)",
    "Day 2 label",
    "Day 2 date",
    "Day 2 first slot",
    "Day 2 slot length (min)",
    "Day 2 talk timer (min)",
    "Day 1 weight (%)",
    "Day 2 weight (%)",
    "Rubric (name:max, ...)",
    "Slides folder",
    "Slide viewer command",
    "Require PDF backup",
    "Next team after lock",
    "Show leaderboard rank",
];
const LAST_TEXT_FIELD: usize = 14;
const WARN_FIELD_LABEL: &str = "Timer warning (sec)";

pub fn field_count() -> usize {
    FIELDS.len() + 1
}

pub fn field_label(index: usize) -> &'static str {
    FIELDS.get(index).copied().unwrap_or(WARN_FIELD_LABEL)
}

pub fn is_bool_field(index: usize) -> bool {
    (LAST_TEXT_FIELD + 1..FIELDS.len()).contains(&index)
}

fn parse_hm(value: &str) -> Option<u32> {
    let (h, m) = value.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn parse_num(value: &str, min: u32, max: u32) -> Result<u32, String> {
    value
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("must be a number from {min} to {max}"))
}

pub fn parse_rubric(value: &str) -> Result<Vec<Criterion>, String> {
    let rubric = value
        .split(',')
        .filter(|part| !part.trim().is_empty())
        .map(|part| {
            let (name, max) = part.rsplit_once(':').unwrap_or((part, "5"));
            let max = parse_num(max, 1, 10)? as u8;
            let name = name.trim();
            if name.is_empty() {
                return Err("rubric item must have a name".to_string());
            }
            Ok(Criterion { name: name.into(), max })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if rubric.is_empty() {
        return Err("rubric must have at least one item".into());
    }
    Ok(rubric)
}

impl Judging {
    pub fn path(config_path: &Path) -> PathBuf {
        config_path.with_file_name("judging.json")
    }

    pub fn load(config_path: &Path) -> Result<Self, String> {
        let path = Self::path(config_path);
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("invalid JSON in {}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("cannot read {}: {e}", path.display())),
        }
    }

    pub fn save(&self, config_path: &Path) -> Result<(), String> {
        let path = Self::path(config_path);
        let text = serde_json::to_string_pretty(self).map_err(|e| format!("cannot encode judging: {e}"))?;
        fs::write(&path, format!("{text}\n")).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    pub fn max_total(&self) -> u32 {
        self.rubric.iter().map(|c| c.max as u32).sum()
    }

    /// Slot start "HH:MM" for the team at position `order` in the run order of `day`.
    pub fn slot_time(&self, day: usize, order: usize) -> String {
        let d = &self.days[day];
        let minutes = parse_hm(&d.start).unwrap_or(14 * 60) + order as u32 * d.slot_min;
        format!("{:02}:{:02}", (minutes / 60) % 24, minutes % 60)
    }

    pub fn score(&self, team: u8, day: usize) -> Option<&DayScore> {
        self.scores.get(&team).map(|s| &s[day]).filter(|s| !s.values.is_empty())
    }

    pub fn score_mut(&mut self, team: u8, day: usize) -> &mut DayScore {
        let len = self.rubric.len();
        let score = &mut self.scores.entry(team).or_default()[day];
        score.values.resize(len, 0);
        score
    }

    pub fn total(&self, team: u8, day: usize) -> Option<u32> {
        self.score(team, day).map(|s| {
            day_criteria(day)
                .iter()
                .map(|&i| {
                    let max = self.rubric.get(i).map_or(0, |c| c.max);
                    s.values.get(i).copied().unwrap_or(0).min(max) as u32
                })
                .sum()
        })
    }

    pub fn day_max(&self, day: usize) -> u32 {
        day_criteria(day).iter().filter_map(|&i| self.rubric.get(i)).map(|c| c.max as u32).sum()
    }

    /// Result out of 100 over both days (presence and participation twice, presentation and final result once).
    pub fn weighted(&self, team: u8) -> f64 {
        let max = (self.day_max(0) + self.day_max(1)).max(1) as f64;
        let got = self.total(team, 0).unwrap_or(0) + self.total(team, 1).unwrap_or(0);
        got as f64 / max * 100.0
    }

    /// Set the day's criteria in `day_criteria` order. Refused while the day is locked.
    pub fn set_day(&mut self, team: u8, day: usize, nums: &[u8]) -> Result<(), String> {
        let crit = day_criteria(day);
        if nums.len() != crit.len() {
            return Err(format!("enter {} numbers: {}", crit.len(), self.criteria_names(day)));
        }
        let maxes: Vec<u8> = crit.iter().map(|&i| self.rubric.get(i).map_or(0, |c| c.max)).collect();
        let score = self.score_mut(team, day);
        if score.locked {
            return Err(format!("Day {} is locked, press L to unlock", day + 1));
        }
        for ((&i, &n), &max) in crit.iter().zip(nums).zip(&maxes) {
            if let Some(v) = score.values.get_mut(i) {
                *v = n.min(max);
            }
        }
        Ok(())
    }

    /// Add `delta` to one criterion, clamped to 0..=max. Returns the new value.
    pub fn adjust(&mut self, team: u8, day: usize, crit: usize, delta: i8) -> Result<u8, String> {
        let max = self.rubric.get(crit).map(|c| c.max).ok_or("criterion not in rubric")?;
        let score = self.score_mut(team, day);
        if score.locked {
            return Err(format!("Day {} is locked, press L to unlock", day + 1));
        }
        let v = &mut score.values[crit];
        *v = (*v as i16 + delta as i16).clamp(0, max as i16) as u8;
        Ok(*v)
    }

    pub fn criteria_names(&self, day: usize) -> String {
        day_criteria(day)
            .iter()
            .map(|&i| self.rubric.get(i).map_or("?", |c| c.name.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn locked_count(&self, day: usize) -> usize {
        self.scores.values().filter(|s| s[day].locked).count()
    }

    pub fn slides_dir(&self, config_path: &Path) -> PathBuf {
        let base = config_path.parent().unwrap_or(Path::new("."));
        base.join(&self.slides_dir)
    }

    /// Slide files named like `team03*.pptx` / `team03*.pdf` in the slides folder.
    pub fn slide_files(&self, config_path: &Path, team: u8) -> Vec<PathBuf> {
        let prefix = format!("team{team:02}");
        let Ok(entries) = fs::read_dir(self.slides_dir(config_path)) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                name.starts_with(&prefix) && SLIDE_EXTS.contains(&ext.as_str())
            })
            .collect();
        // Deck first, PDF backup after.
        files.sort_by_key(|path| (path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")), path.clone()));
        files
    }

    /// Short label and severity (0 ok, 1 warn, 2 error) for a team's slide files.
    pub fn slide_status(&self, files: &[PathBuf]) -> (&'static str, u8) {
        let is_pdf = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        let deck = files.iter().any(|p| !is_pdf(p));
        let pdf = files.iter().any(is_pdf);
        match (deck, pdf) {
            (false, false) => ("missing", 2),
            (false, true) => ("PDF only", 1),
            (true, false) if self.require_pdf => ("no PDF", 1),
            (true, false) => ("deck", 0),
            (true, true) => ("deck+PDF", 0),
        }
    }

    pub fn field_value(&self, index: usize) -> String {
        let day = |i: usize| &self.days[if i < 5 { 0 } else { 1 }];
        let on = |b: bool| if b { "on" } else { "off" }.to_string();
        match index {
            0 | 5 => day(index).label.clone(),
            1 | 6 => day(index).date.clone(),
            2 | 7 => day(index).start.clone(),
            3 | 8 => day(index).slot_min.to_string(),
            4 | 9 => day(index).talk_min.to_string(),
            10 | 11 => self.weights[index - 10].to_string(),
            12 => self.rubric.iter().map(|c| format!("{}:{}", c.name, c.max)).collect::<Vec<_>>().join(", "),
            13 => self.slides_dir.clone(),
            14 => self.viewer.clone(),
            15 => on(self.require_pdf),
            16 => on(self.auto_next),
            17 => on(self.reveal),
            _ => self.warn_sec.to_string(),
        }
    }

    pub fn set_field(&mut self, index: usize, value: &str) -> Result<(), String> {
        let value = value.trim();
        let day = if index < 5 { 0 } else { 1 };
        match index {
            0 | 5 if !value.is_empty() => self.days[day].label = value.into(),
            1 | 6 => {
                chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
                    .map_err(|_| "date must be YYYY-MM-DD".to_string())?;
                self.days[day].date = value.into();
            }
            2 | 7 => {
                parse_hm(value).ok_or("time must be HH:MM")?;
                self.days[day].start = value.into();
            }
            3 | 8 => self.days[day].slot_min = parse_num(value, 1, 240)?,
            4 | 9 => self.days[day].talk_min = parse_num(value, 1, 240)?,
            10 | 11 => self.weights[index - 10] = parse_num(value, 0, 100)?,
            12 => {
                self.rubric = parse_rubric(value)?;
                let len = self.rubric.len();
                for days in self.scores.values_mut() {
                    for score in days.iter_mut().filter(|s| !s.values.is_empty()) {
                        score.values.resize(len, 0);
                    }
                }
            }
            13 if !value.is_empty() && !value.contains("..") => self.slides_dir = value.into(),
            14 if !value.is_empty() => self.viewer = value.into(),
            15..=17 => return self.toggle(index),
            18 => self.warn_sec = parse_num(value, 0, 600)?,
            _ => return Err("invalid value".into()),
        }
        Ok(())
    }

    pub fn toggle(&mut self, index: usize) -> Result<(), String> {
        match index {
            15 => self.require_pdf = !self.require_pdf,
            16 => self.auto_next = !self.auto_next,
            17 => self.reveal = !self.reveal,
            _ => return Err("press Enter to edit this option".into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_follow_start_and_length() {
        let j = Judging::default();
        assert_eq!(j.slot_time(0, 0), "14:00");
        assert_eq!(j.slot_time(0, 3), "15:00");
        assert_eq!(j.slot_time(1, 2), "14:50");
    }

    #[test]
    fn weighted_score_uses_both_days() {
        let mut j = Judging::default();
        // Day 1 counts only presence + participation, even if other values are set.
        j.score_mut(1, 0).values = vec![5, 5, 5, 5];
        assert_eq!(j.total(1, 0), Some(10));
        assert!((j.weighted(1) - 100.0 / 3.0).abs() < 1e-9);
        j.score_mut(1, 1).values = vec![5, 5, 5, 5];
        assert!((j.weighted(1) - 100.0).abs() < 1e-9);
        assert_eq!(j.total(2, 0), None);
    }

    #[test]
    fn point_editing_respects_day_and_lock() {
        let mut j = Judging::default();
        assert!(j.set_day(1, 0, &[4, 3, 2, 1]).is_err());
        j.set_day(1, 0, &[4, 9]).unwrap();
        assert_eq!(j.score(1, 0).unwrap().values, vec![4, 0, 0, 5]);
        assert_eq!(j.adjust(1, 0, PRESENCE, 3).unwrap(), 5);
        assert_eq!(j.adjust(1, 0, PARTICIPATION, -9).unwrap(), 0);
        j.set_day(1, 1, &[1, 2, 3, 4]).unwrap();
        assert_eq!(j.total(1, 1), Some(10));
        j.score_mut(1, 1).locked = true;
        assert!(j.adjust(1, 1, FINAL, 1).is_err());
    }

    #[test]
    fn fields_validate_and_round_trip() {
        let mut j = Judging::default();
        assert!(j.set_field(2, "25:00").is_err());
        assert!(j.set_field(1, "nope").is_err());
        assert!(j.set_field(13, "../x").is_err());
        j.set_field(12, "Idea:10, Demo").unwrap();
        assert_eq!(j.field_value(12), "Idea:10, Demo:5");
        assert_eq!(j.max_total(), 15);
        j.set_field(16, "").unwrap();
        assert!(!j.auto_next);
        assert!(parse_rubric(" , ").is_err());
        assert_eq!(field_count(), 19);
        assert_eq!(field_label(18), "Timer warning (sec)");
    }

    #[test]
    fn slide_status_flags_missing_pdf() {
        let mut j = Judging::default();
        let deck = vec![PathBuf::from("team01_a.pptx")];
        assert_eq!(j.slide_status(&deck).0, "deck");
        j.require_pdf = true;
        assert_eq!(j.slide_status(&deck).0, "no PDF");
        assert_eq!(j.slide_status(&[]).1, 2);
    }
}
