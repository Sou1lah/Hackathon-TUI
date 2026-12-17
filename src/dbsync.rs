//! Live import of accepted teams from the registration database (Supabase) into `teams.json`.
//!
//! A background thread calls `fetch_teams`; the UI thread calls `merge` and writes the file,
//! so `teams.json` keeps a single writer inside the TUI.
//!
//! Read-only: the database is never modified. The only request this module can make is the
//! `GET` built by `request_args` (no body, no other method), checked by a test below.

use crate::{Config, Member, Team};
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Clone)]
pub struct DbConfig {
    url: String,
    key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteMember {
    #[serde(default)]
    full_name: String,
    #[serde(default)]
    is_leader: bool,
    #[serde(default)]
    phone_number: Option<String>,
    #[serde(default)]
    created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteTeam {
    id: String,
    #[serde(default)]
    team_name: String,
    #[serde(default)]
    team_members: Vec<RemoteMember>,
}

/// What a merge changed, for the status line.
#[derive(Debug, Default, PartialEq)]
pub struct MergeReport {
    pub added: Vec<String>,
    pub updated: usize,
}

impl MergeReport {
    pub fn changed(&self) -> bool {
        !self.added.is_empty() || self.updated > 0
    }
}

/// Reads the Supabase URL and server key from the environment, then `.env` and `web/.env.local`.
pub fn load_db_config(root: &Path) -> Option<DbConfig> {
    let mut values = std::collections::BTreeMap::new();
    for file in [root.join("web/.env.local"), root.join(".env")] {
        for line in fs::read_to_string(file).unwrap_or_default().lines() {
            if let Some((key, value)) = line.trim().split_once('=') {
                if !key.starts_with('#') {
                    values.insert(key.trim().to_string(), value.trim().trim_matches('"').to_string());
                }
            }
        }
    }
    let pick = |names: &[&str]| {
        names.iter().find_map(|name| {
            std::env::var(name)
                .ok()
                .or_else(|| values.get(*name).cloned())
                .filter(|value| !value.is_empty())
        })
    };
    Some(DbConfig {
        url: pick(&["SUPABASE_URL", "NEXT_PUBLIC_SUPABASE_URL"])?,
        key: pick(&["SUPABASE_SECRET_KEY", "SUPABASE_SERVICE_ROLE_KEY"])?,
    })
}

/// curl arguments for the one request this module makes: a plain GET of accepted teams.
fn request_args(base_url: &str) -> Vec<String> {
    let url = format!(
        "{}/rest/v1/teams?select=id,team_name,created_at,team_members(full_name,is_leader,phone_number,email,created_at)&is_accepted=eq.true&order=created_at",
        base_url.trim_end_matches('/')
    );
    // `-K -`: the key is read from stdin so it never shows up in `ps`.
    ["-sS", "--fail", "--max-time", "15", "--proto", "=https", "--request", "GET", "-K", "-", &url]
        .map(String::from)
        .to_vec()
}

/// Accepted teams with their members, oldest registration first, plus the raw JSON reply
/// (kept on disk as a local mirror of the registrations).
pub fn fetch_teams(db: &DbConfig) -> Result<(Vec<RemoteTeam>, String), String> {
    let mut child = Command::new("curl")
        .args(request_args(&db.url))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = write!(
            stdin,
            "header = \"apikey: {0}\"\nheader = \"Authorization: Bearer {0}\"\n",
            db.key
        );
    }
    let output = child.wait_with_output().map_err(|e| format!("curl failed: {e}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() { "request failed".into() } else { detail });
    }
    let raw = String::from_utf8_lossy(&output.stdout).to_string();
    let teams = serde_json::from_str(&raw).map_err(|e| format!("unexpected database reply: {e}"))?;
    Ok((teams, raw))
}

/// Adds new accepted teams and refreshes names, members and leader phone of known ones.
/// Local-only fields (number, repo, seat, project, GitHub handles) are kept, and teams missing
/// from the database are never removed.
pub fn merge(config: &mut Config, remote: &[RemoteTeam]) -> MergeReport {
    let mut report = MergeReport::default();
    for remote_team in remote {
        if config.deleted_teams.iter().any(|team| team.db_id.as_deref() == Some(remote_team.id.as_str())) {
            continue;
        }
        let name = remote_team.team_name.trim().to_string();
        let index = config
            .teams
            .iter()
            .position(|team| team.db_id.as_deref() == Some(remote_team.id.as_str()))
            .or_else(|| {
                config
                    .teams
                    .iter()
                    .position(|team| team.db_id.is_none() && team.name.trim().eq_ignore_ascii_case(&name))
            });

        let mut people = remote_team.team_members.clone();
        people.sort_by(|a, b| b.is_leader.cmp(&a.is_leader).then(a.created_at.cmp(&b.created_at)));
        let leader_phone = people
            .first()
            .filter(|member| member.is_leader)
            .and_then(|member| member.phone_number.clone())
            .map(|phone| phone.trim().to_string())
            .filter(|phone| !phone.is_empty());

        match index {
            // Edited in the TUI: local values win.
            Some(index) if config.teams[index].edited => {}
            Some(index) => {
                let team = &mut config.teams[index];
                let before = (team.db_id.clone(), team.name.clone(), member_names(&team.members), team.phone.clone());
                // Add-only: fill empty fields and append new people, never overwrite local data.
                team.db_id = Some(remote_team.id.clone());
                if team.name.trim().is_empty() && !name.is_empty() {
                    team.name = name;
                }
                for person in &people {
                    let person_name = person.full_name.trim();
                    if !person_name.is_empty()
                        && !team.members.iter().any(|m| m.name.trim().eq_ignore_ascii_case(person_name))
                    {
                        team.members.push(Member { name: person_name.into(), github: String::new() });
                    }
                }
                if team.phone.as_deref().is_none_or(|phone| phone.trim().is_empty()) {
                    team.phone = leader_phone;
                }
                if before != (team.db_id.clone(), team.name.clone(), member_names(&team.members), team.phone.clone()) {
                    report.updated += 1;
                }
            }
            None => {
                let used = config.teams.iter().chain(&config.deleted_teams).map(|team| team.id);
                let Some(id) = used.max().unwrap_or(0).checked_add(1) else {
                    continue;
                };
                config.teams.push(Team {
                    id,
                    name: name.clone(),
                    db_id: Some(remote_team.id.clone()),
                    members: keep_handles(&[], &people),
                    phone: leader_phone,
                    ..Team::default()
                });
                report.added.push(name);
            }
        }
    }
    report
}

fn member_names(members: &[Member]) -> Vec<String> {
    members.iter().map(|member| member.name.clone()).collect()
}

/// Database members in order, keeping the GitHub handle typed locally for the same person.
fn keep_handles(local: &[Member], people: &[RemoteMember]) -> Vec<Member> {
    people
        .iter()
        .map(|person| {
            let name = person.full_name.trim().to_string();
            let github = local
                .iter()
                .find(|member| member.name.trim().eq_ignore_ascii_case(&name))
                .map(|member| member.github.clone())
                .unwrap_or_default();
            Member { name, github }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, leader: bool, phone: Option<&str>, at: &str) -> RemoteMember {
        RemoteMember {
            full_name: name.into(),
            is_leader: leader,
            phone_number: phone.map(Into::into),
            created_at: at.into(),
        }
    }

    fn remote(id: &str, name: &str, members: Vec<RemoteMember>) -> RemoteTeam {
        RemoteTeam { id: id.into(), team_name: name.into(), team_members: members }
    }

    fn config(teams: Vec<Team>) -> Config {
        Config { teams, ..Config::default() }
    }

    #[test]
    fn adds_new_team_with_next_number_and_leader_first() {
        let mut cfg = config(vec![Team { id: 3, name: "Old".into(), ..Team::default() }]);
        let report = merge(
            &mut cfg,
            &[remote("u1", " New ", vec![person("B", false, None, "2"), person("A", true, Some("0550"), "3")])],
        );
        assert_eq!(report.added, vec!["New".to_string()]);
        let team = &cfg.teams[1];
        assert_eq!((team.id, team.name.as_str(), team.phone.as_deref()), (4, "New", Some("0550")));
        assert_eq!(member_names(&team.members), vec!["A", "B"]);
        assert_eq!(team.db_id.as_deref(), Some("u1"));
    }

    #[test]
    fn links_by_name_keeps_local_fields_and_is_idempotent() {
        let mut cfg = config(vec![Team {
            id: 7,
            name: "NOVA".into(),
            repo: "https://github.com/x/y".into(),
            seat: Some("A1".into()),
            members: vec![Member { name: "Sara".into(), github: "sara-dev".into() }],
            ..Team::default()
        }]);
        let data = [remote("u9", "Nova", vec![person("sara", true, None, "1")])];
        let first = merge(&mut cfg, &data);
        assert_eq!(first, MergeReport { added: vec![], updated: 1 });
        let team = &cfg.teams[0];
        assert_eq!((team.id, team.repo.as_str(), team.seat.as_deref()), (7, "https://github.com/x/y", Some("A1")));
        assert_eq!(team.members[0].github, "sara-dev");
        assert!(!merge(&mut cfg, &data).changed());
    }

    #[test]
    fn sync_never_overwrites_local_values() {
        let mut cfg = config(vec![Team {
            id: 2,
            name: "My Name".into(),
            db_id: Some("u5".into()),
            phone: Some("0555".into()),
            members: vec![Member { name: "Typed By Hand".into(), github: "me".into() }],
            ..Team::default()
        }]);
        let report = merge(&mut cfg, &[remote("u5", "Db Name", vec![person("Lina", true, Some("0666"), "1")])]);
        let team = &cfg.teams[0];
        assert_eq!((team.name.as_str(), team.phone.as_deref()), ("My Name", Some("0555")));
        assert_eq!(member_names(&team.members), vec!["Typed By Hand", "Lina"]);
        assert_eq!(team.members[0].github, "me");
        assert_eq!(report.updated, 1);
        assert!(!merge(&mut cfg, &[remote("u5", "Db Name", vec![person("Lina", true, Some("0666"), "1")])]).changed());
    }

    #[test]
    fn database_request_is_read_only() {
        let args = request_args("https://example.supabase.co/");
        let method = args.iter().position(|arg| arg == "--request").map(|i| args[i + 1].as_str());
        assert_eq!(method, Some("GET"));
        for forbidden in ["-d", "--data", "--data-raw", "--json", "-F", "--form", "-T", "--upload-file", "-X"] {
            assert!(!args.iter().any(|arg| arg == forbidden), "{forbidden} would allow writes");
        }
        assert!(args.last().unwrap().starts_with("https://example.supabase.co/rest/v1/teams?select="));
    }

    #[test]
    fn never_removes_local_teams() {
        let mut cfg = config(vec![Team { id: 1, name: "Gone".into(), ..Team::default() }]);
        merge(&mut cfg, &[]);
        assert_eq!(cfg.teams.len(), 1);
    }

    #[test]
    fn keeps_edited_teams_and_skips_deleted_teams() {
        let extra = Member { name: "Omar".into(), github: String::new() };
        let mut cfg = config(vec![Team { id: 1, name: "Mine".into(), db_id: Some("u1".into()), members: vec![extra], edited: true, ..Team::default() }]);
        cfg.deleted_teams.push(Team { id: 5, db_id: Some("u2".into()), ..Team::default() });
        merge(&mut cfg, &[remote("u1", "A", vec![person("Lina", true, None, "1")]), remote("u2", "B", vec![]), remote("u3", "C", vec![])]);
        assert_eq!((cfg.teams[0].name.as_str(), member_names(&cfg.teams[0].members)), ("Mine", vec!["Omar".to_string()]));
        let ids: Vec<u8> = cfg.teams.iter().map(|team| team.id).collect();
        assert_eq!(ids, vec![1, 6], "deleted u2 stays gone and its id 5 is not reused");
    }
}
