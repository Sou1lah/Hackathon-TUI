//! Automatic snapshots of an event's data files into `<event dir>/backups/<timestamp>/`.
//!
//! A snapshot is taken only when a file differs from the newest snapshot, and the oldest ones
//! are pruned so the folder stays small. Restore by copying files back from a snapshot folder.

use chrono::Local;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Snapshots kept per event.
pub const KEEP: usize = 60;

/// Copies the existing `files` into a new snapshot folder under `dir/backups`, unless they are
/// identical to the newest snapshot. Returns the new folder, or `None` when nothing changed.
pub fn snapshot(dir: &Path, files: &[PathBuf]) -> Result<Option<PathBuf>, String> {
    let existing: Vec<(String, Vec<u8>)> = files
        .iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().to_string();
            fs::read(path).ok().map(|bytes| (name, bytes))
        })
        .collect();
    if existing.is_empty() {
        return Ok(None);
    }
    let root = dir.join("backups");
    let snapshots = list(&root);
    if let Some(latest) = snapshots.last() {
        let same = existing
            .iter()
            .all(|(name, bytes)| fs::read(latest.join(name)).ok().as_ref() == Some(bytes));
        if same {
            return Ok(None);
        }
    }
    // `<time>-NNN`: the sequence handles several snapshots in one second, and zero padding keeps
    // name order equal to time order (pruning relies on it).
    let stamp = Local::now().format("%Y-%m-%d_%H%M%S").to_string();
    let prefix = format!("{stamp}-");
    let next = snapshots
        .iter()
        .filter_map(|path| path.file_name()?.to_str()?.strip_prefix(&prefix)?.parse::<u32>().ok())
        .max()
        .map_or(1, |n| n + 1);
    let target = root.join(format!("{stamp}-{next:03}"));
    fs::create_dir_all(&target).map_err(|e| format!("cannot create {}: {e}", target.display()))?;
    for (name, bytes) in &existing {
        fs::write(target.join(name), bytes).map_err(|e| format!("cannot write backup {name}: {e}"))?;
    }
    let mut all = list(&root);
    while all.len() > KEEP {
        let _ = fs::remove_dir_all(all.remove(0));
    }
    Ok(Some(target))
}

/// Snapshot folders, oldest first (names sort by time).
pub fn list(root: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = fs::read_dir(root)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|path| path.is_dir())
                .collect()
        })
        .unwrap_or_default();
    folders.sort();
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_only_on_change_and_prunes() {
        let dir = std::env::temp_dir().join(format!("hackmgr-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("teams.json");
        fs::write(&file, "a").unwrap();
        let missing = dir.join("mentor.json");

        let first = snapshot(&dir, &[file.clone(), missing.clone()]).unwrap().expect("first snapshot");
        assert_eq!(fs::read_to_string(first.join("teams.json")).unwrap(), "a");
        assert!(!first.join("mentor.json").exists());
        assert!(snapshot(&dir, &[file.clone()]).unwrap().is_none(), "unchanged data makes no snapshot");

        for i in 0..KEEP + 3 {
            fs::write(&file, format!("v{i}")).unwrap();
            snapshot(&dir, &[file.clone()]).unwrap().expect("changed data makes a snapshot");
        }
        let kept = list(&dir.join("backups"));
        assert_eq!(kept.len(), KEEP);
        assert_eq!(fs::read_to_string(kept.last().unwrap().join("teams.json")).unwrap(), format!("v{}", KEEP + 2));
        fs::remove_dir_all(&dir).unwrap();
    }
}
