//! Four-day event checklist (Thursday to Sunday), stored next to teams.json as checklist.json.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ChecklistItem {
    pub id: usize,
    pub day_idx: usize, // 0..4 counted from the event start day (Thu..Sun)
    pub day_name: String,
    pub time: String,
    pub title: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventChecklist {
    pub items: Vec<ChecklistItem>,
}

pub const DAY_NAMES: [&str; 4] = ["Thursday", "Friday", "Saturday", "Sunday"];

/// "Thursday 2026-11-26" for day `day` counted from the event start ("YYYY-MM-DD HH:MM").
pub fn day_heading(start: &str, day: usize) -> String {
    let date = start
        .get(..10)
        .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .map(|d| d + chrono::Days::new(day as u64));
    match date {
        Some(d) => d.format("%A %Y-%m-%d").to_string(),
        None => DAY_NAMES.get(day).copied().unwrap_or("Day").to_string(),
    }
}

impl Default for EventChecklist {
    fn default() -> Self {
        let items = [
                (0, "09:00", "Registration and check-in"),
                (0, "10:30", "Opening and challenge reveal"),
                (0, "12:00", "Team formation and seating"),
                (0, "14:00", "Repositories created and cloned"),
                (0, "20:00", "Welcome dinner"),
                (1, "08:30", "Morning standups"),
                (1, "11:00", "Prototype checkpoint"),
                (1, "14:00", "Day 1 judging: presence and participation"),
                (1, "20:00", "Dinner and trivia break"),
                (2, "03:00", "Slide decks due in slides/ (PPTX + PDF)"),
                (2, "14:00", "Code freeze and submission deadline"),
                (2, "14:30", "Day 2 judging: presentations and final result"),
                (2, "18:00", "Judge deliberation"),
                (3, "10:00", "Final score check and report"),
                (3, "12:30", "Awards ceremony"),
                (3, "14:00", "Photos and farewell"),
                (3, "16:00", "Archive projects and venue teardown"),
        ];
        Self {
            items: items
                .iter()
                .enumerate()
                .map(|(id, &(day_idx, time, title))| ChecklistItem {
                    id,
                    day_idx,
                    day_name: DAY_NAMES[day_idx].into(),
                    time: time.into(),
                    title: title.into(),
                    done: false,
                })
                .collect(),
        }
    }
}

impl EventChecklist {
    pub fn path(config_path: &Path) -> PathBuf {
        config_path.with_file_name("checklist.json")
    }

    pub fn load(config_path: &Path) -> Self {
        let path = Self::path(config_path);
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(data) = serde_json::from_str(&text) {
                return data;
            }
        }
        let default_checklist = Self::default();
        let _ = default_checklist.save(config_path);
        default_checklist
    }

    pub fn save(&self, config_path: &Path) -> Result<(), String> {
        let path = Self::path(config_path);
        let text = serde_json::to_string_pretty(self).map_err(|e| format!("cannot encode checklist: {e}"))?;
        fs::write(&path, format!("{text}\n")).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    pub fn toggle(&mut self, index: usize, config_path: &Path) -> Result<bool, String> {
        if let Some(item) = self.items.get_mut(index) {
            item.done = !item.done;
            let status = item.done;
            self.save(config_path)?;
            Ok(status)
        } else {
            Err("invalid checklist index".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_follow_start_date() {
        assert_eq!(day_heading("2026-11-26 09:00", 0), "Thursday 2026-11-26");
        assert_eq!(day_heading("2026-11-26 09:00", 3), "Sunday 2026-11-29");
        assert_eq!(day_heading("bad", 1), "Friday");
        assert!(EventChecklist::default().items.iter().all(|i| i.day_idx < 4 && !i.done));
    }
}
