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

/// Everyone who committed to any branch of the repo at `dir`: (name, email, commits), most commits
/// first. Grouped by email, so one person with several git names counts once.
pub fn contributors(dir: &Path) -> Vec<(String, String, usize)> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["log", "--all", "--format=%an%x1f%ae"])
        .output();
    let Ok(output) = output else { return Vec::new() };
    let mut people: Vec<(String, String, usize)> = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some((name, email)) = line.split_once('\x1f') else { continue };
        match people.iter_mut().find(|p| p.1.eq_ignore_ascii_case(email)) {
            Some(person) => person.2 += 1,
            None => people.push((name.to_string(), email.to_string(), 1)),
        }
    }
    people.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    people
}

/// File-safe version of a team name: letters, digits, `-`, `_`, `.`; anything else becomes `_`.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .collect();
    let cleaned = cleaned.trim_matches('.').to_string();
    if cleaned.is_empty() { "unnamed".into() } else { cleaned }
}

/// Full copy of a repository at `dir`: a normal clone, so the default branch's files are visible,
/// with every remote branch fetched. Later calls fetch with `--prune` and reset the files, so the
/// copy is overwritten to match the remote.
pub fn backup_repo(url: &str, dir: &Path) -> Result<(), String> {
    let run = |args: &[&str]| -> Result<(), String> {
        let output = std::process::Command::new("git")
            // Give up on a transfer stuck under 1 KB/s for 30 s instead of hanging the backup.
            .args(["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=30"])
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("cannot run git: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
        }
    };
    let path = dir.to_string_lossy();
    let clone = || {
        let _ = fs::remove_dir_all(dir);
        run(&["clone", "--quiet", url, &path])
    };
    if !dir.join(".git").exists() {
        return clone();
    }
    let update = || -> Result<(), String> {
        // The team may have changed its repo URL since the last backup.
        run(&["-C", &path, "remote", "set-url", "origin", url])?;
        run(&["-C", &path, "fetch", "--quiet", "--prune", "origin"])?;
        let _ = run(&["-C", &path, "remote", "set-head", "origin", "-a"]);
        run(&["-C", &path, "reset", "--hard", "--quiet", "origin/HEAD"])?;
        run(&["-C", &path, "clean", "-fdq"])
    };
    // A copy left broken by an interrupted backup is cloned again from scratch.
    update().or_else(|_| clone())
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

    #[test]
    fn backup_repo_shows_files_keeps_branches_and_follows_updates() {
        let dir = std::env::temp_dir().join(format!("hackmgr-repo-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let src = dir.join("src");
        fs::create_dir_all(&src).unwrap();
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .arg("-C")
                .arg(&src)
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        fs::write(src.join("app.txt"), "v1").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "one"]);
        git(&["branch", "backup"]);
        let copy = dir.join(safe_name("Hack aura"));
        let url = src.to_string_lossy().to_string();

        backup_repo(&url, &copy).unwrap();
        assert_eq!(fs::read_to_string(copy.join("app.txt")).unwrap(), "v1", "code files are visible");
        assert!(copy.ends_with("Hack_aura"));

        fs::write(src.join("app.txt"), "v2").unwrap();
        git(&["commit", "-q", "-am", "two"]);
        fs::write(copy.join("stray.txt"), "x").unwrap();
        backup_repo(&url, &copy).unwrap();
        assert_eq!(fs::read_to_string(copy.join("app.txt")).unwrap(), "v2", "second call overwrites with new commits");
        assert!(!copy.join("stray.txt").exists());
        let branches = std::process::Command::new("git")
            .arg("-C")
            .arg(&copy)
            .args(["branch", "-r"])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&branches.stdout).contains("origin/backup"), "other branches are kept");
        assert_eq!(contributors(&copy), vec![("t".to_string(), "t@t".to_string(), 2)]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
