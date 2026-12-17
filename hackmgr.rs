use chrono::{DateTime, Local, NaiveDateTime};
use clap::{Args, Parser, Subcommand, ValueEnum};
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use ratatui::{Frame, Terminal, backend::CrosstermBackend};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write, stdout},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[path = "src/theme.rs"]
mod theme;
#[path = "src/views/mod.rs"]
mod views;
#[path = "src/widgets/mod.rs"]
mod widgets;
#[path = "src/judging.rs"]
mod judging;
#[path = "src/agenda.rs"]
mod agenda;
#[path = "src/report.rs"]
mod report;
#[path = "src/dbsync.rs"]
mod dbsync;
#[path = "src/backup.rs"]
mod backup;

use theme::{BorderStyle, Theme, ThemeFile};

const MAX_TEAMS: u8 = 10;
const MAX_MEMBERS: usize = 4;
const MIN_MEMBERS: usize = 2;
const STALE_HOURS: i64 = 3;
const SPARK: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
const DEFAULT_START: &str = "2026-11-26 09:00";
const DEFAULT_DEADLINE: &str = "2026-11-28 14:00";

type AppResult<T> = Result<T, String>;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Member {
    #[serde(default)]
    name: String,
    #[serde(default)]
    github: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Team {
    id: u8,
    #[serde(default)]
    name: String,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    repo: String,
    #[serde(default)]
    members: Vec<Member>,
    #[serde(default)]
    seat: Option<String>,
    #[serde(default)]
    phone: Option<String>,
    /// Registration database id, set once the team is linked to a database row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    db_id: Option<String>,
    /// When set, the repo is frozen: no fetch or sync, so its commits stay as they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    locked_at: Option<String>,
    /// Edited in the TUI: the registration database sync no longer changes this team.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    edited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    event: String,
    start: String,
    deadline: String,
    days: Vec<String>,
    fetch_every_sec: u64,
    teams: Vec<Team>,
    #[serde(default)]
    theme: String,
    #[serde(default)]
    rules: Vec<String>,
    /// Mentor (coach) names for this event.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mentors: Vec<String>,
    /// Pull accepted teams from the registration database while the TUI runs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    db_sync: bool,
    /// Teams deleted in the TUI. Kept so the database sync does not bring them back
    /// and their ids are never reused (mentor notes, scores and repos are keyed by id).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    deleted_teams: Vec<Team>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            event: "Hackathon".into(),
            start: DEFAULT_START.into(),
            deadline: DEFAULT_DEADLINE.into(),
            days: vec!["4".into(), "5".into(), "6".into()],
            fetch_every_sec: 60,
            theme: "cyan".into(),
            rules: Vec::new(),
            mentors: Vec::new(),
            db_sync: false,
            deleted_teams: Vec::new(),
            teams: (1..=MAX_TEAMS)
                .map(|id| Team {
                    id,
                    name: format!("Team {id:02}"),
                    ..Team::default()
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Goal {
    #[serde(default)]
    t: String,
    #[serde(default)]
    done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Note {
    #[serde(default)]
    ts: String,
    #[serde(default)]
    text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct MentorTeam {
    #[serde(default)]
    goals: Vec<Goal>,
    #[serde(default)]
    notes: Vec<Note>,
    #[serde(default)]
    needs: bool,
}

#[derive(Debug, Clone)]
struct EventPaths {
    root: PathBuf,
    slug: String,
    config: PathBuf,
    repos: PathBuf,
    hooks: PathBuf,
    mentor: PathBuf,
}

impl EventPaths {
    fn open(root: &Path, slug: &str) -> AppResult<Self> {
        if !list_events(root)?.iter().any(|entry| entry == slug) {
            return Err(format!("no event with slug {slug}"));
        }
        let candidate = root.join("events").join(slug);
        let dir = if candidate.join("teams.json").is_file() {
            candidate
        } else {
            root.to_path_buf()
        };
        Ok(Self {
            root: root.to_path_buf(),
            slug: slug.into(),
            config: dir.join("teams.json"),
            repos: dir.join("repos"),
            hooks: dir.join("hooks"),
            mentor: dir.join("mentor.json"),
        })
    }

    fn repo_dir(&self, team: &Team) -> PathBuf {
        self.repos.join(format!("team{:02}", team.id))
    }
}

#[derive(Debug, Clone)]
struct Stats {
    commits: usize,
    authors: BTreeMap<String, usize>,
    author_last: BTreeMap<String, i64>,
    last: Option<i64>,
    msg: String,
    days: BTreeMap<String, usize>,
    spark: String,
    /// Remote branches (name, last commit time), newest first.
    branches: Vec<(String, i64)>,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            commits: 0,
            authors: BTreeMap::new(),
            author_last: BTreeMap::new(),
            last: None,
            msg: "-".into(),
            days: BTreeMap::from([("4".into(), 0), ("5".into(), 0), ("6".into(), 0)]),
            spark: String::new(),
            branches: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiScreen {
    Dashboard,
    Home,
    Queue,
    Event,
    Team,
    Members,
    Teams,
    Scores,
    Deadlines,
    Projects,
    Settings,
    Presence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptKind {
    Goal,
    Note,
    EventName,
    EventStart,
    EventDeadline,
    Rule,
    Score,
    OptionValue,
    /// Repository URL for the given team id.
    RepoUrl(u8),
    /// "y" confirms deleting the team's repo link and local copy.
    RepoDelete(u8),
    /// "Name" or "Name, github" for a new member of the given team.
    AddMember(u8),
    /// "y" confirms deleting the team from the event.
    DeleteTeam(u8),
    /// New value for row `.1` of the team editor of team `.0`.
    EditField(u8, usize),
    /// Name of a new team.
    NewTeam,
}

/// Results from background threads, applied on the UI thread.
enum BgEvent {
    Db(Result<(Vec<dbsync::RemoteTeam>, String), String>),
    Repo { team_id: u8, url: String, result: Result<String, String> },
    Refreshed(Result<String, String>),
}

/// Database sync state shown in the top bar.
struct DbStatus {
    ok: bool,
    at: Instant,
}

struct AppState {
    screen: UiScreen,
    event: Option<EventPaths>,
    selected: usize,
    team_id: Option<u8>,
    team_popup: bool,
    /// Team editor popup: team id and focused row.
    editor: Option<(u8, usize)>,
    goal_index: usize,
    prompt: Option<(PromptKind, String)>,
    /// Byte offset of the text cursor in `prompt`; `None` means the end.
    prompt_cursor: Option<usize>,
    event_draft_name: String,
    event_draft_start: String,
    event_draft_deadline: String,
    status: String,
    quit: bool,
    help: bool,
    theme: Theme,
    theme_file: ThemeFile,
    theme_path: PathBuf,
    theme_error: Option<String>,
    score_day: usize,
    /// Rubric index focused for +/- point editing on the Scores tab.
    score_col: usize,
    /// Night shown on the Presence tab; 0 means the latest night with marks.
    presence_night: u8,
    settings_index: usize,
    /// Live row filter for table tabs, typed after `/`.
    filter: String,
    filter_typing: bool,
    bg_tx: mpsc::Sender<BgEvent>,
    /// Long-running background job shown with a spinner in the footer.
    busy: Option<String>,
    db: Option<DbStatus>,
    /// Asks the database thread to poll now instead of waiting for the next interval.
    db_wake: Option<mpsc::Sender<()>>,
    last_backup: Instant,
}

/// Tabs whose table can be filtered with `/`.
fn filterable(screen: UiScreen) -> bool {
    matches!(
        screen,
        UiScreen::Members
            | UiScreen::Teams
            | UiScreen::Scores
            | UiScreen::Deadlines
            | UiScreen::Projects
            | UiScreen::Presence
    )
}

/// Rows of the Presence tab after the filter: (team id, team name, member name).
fn presence_rows(app: &AppState, paths: &EventPaths) -> AppResult<Vec<(u8, String, String)>> {
    let config = read_config(&paths.config)?;
    Ok(config
        .teams
        .iter()
        .flat_map(|t| t.members.iter().map(move |m| (t.id, t.name.clone(), m.name.clone())))
        .filter(|(_, team, member)| matches_filter(&app.filter, &format!("{team} {member}")))
        .collect())
}

/// Night shown on the Presence tab: the chosen one, else the latest night with marks, else 1.
fn presence_night(app: &AppState, judging: &judging::Judging) -> u8 {
    if app.presence_night > 0 {
        app.presence_night
    } else {
        judging.presence.nights.keys().next_back().copied().unwrap_or(1)
    }
}

/// Presence tab keys. Returns false when the key is not one of them.
fn presence_key(app: &mut AppState, key: KeyEvent) -> AppResult<bool> {
    use judging::Mark;
    let paths = app.event.clone().ok_or("no event selected")?;
    let mut judging = judging::Judging::load(&paths.config)?;
    let night = presence_night(app, &judging);
    let rows = presence_rows(app, &paths)?;
    let row = rows.get(app.selected.min(rows.len().saturating_sub(1))).cloned();
    let advance = |app: &mut AppState| app.selected = (app.selected + 1).min(rows.len().saturating_sub(1));
    match key.code {
        KeyCode::Char('n') | KeyCode::Char('N') => {
            let next = if key.code == KeyCode::Char('n') { night.saturating_add(1) } else { night.saturating_sub(1) };
            app.presence_night = next.clamp(1, 9);
            app.status = judging.presence.label(app.presence_night);
            return Ok(true);
        }
        KeyCode::Char('p' | 'w' | 'a' | ' ') | KeyCode::Enter if row.is_some() => {
            let (team, _, member) = row.unwrap();
            let current = judging.mark(night, team, &member);
            let mark = match key.code {
                KeyCode::Char('p') | KeyCode::Enter => Some(Mark::Present),
                KeyCode::Char('w') => Some(Mark::Home),
                KeyCode::Char('a') => Some(Mark::Absent),
                _ => match current {
                    None => Some(Mark::Present),
                    Some(Mark::Present) => Some(Mark::Home),
                    Some(Mark::Home) => Some(Mark::Absent),
                    Some(Mark::Absent) => None,
                },
            };
            judging.set_mark(night, team, &member, mark);
            judging.save(&paths.config)?;
            let t = judging.tally(team, Some(night));
            app.status = format!("Night {night}: {member} {:?} · team {}/{}", mark.map_or("unmarked".into(), |m| format!("{m:?}")), t.present, t.marked);
            if key.code != KeyCode::Char(' ') {
                advance(app);
            }
        }
        KeyCode::Backspace | KeyCode::Delete if row.is_some() => {
            let (team, _, member) = row.unwrap();
            judging.set_mark(night, team, &member, None);
            judging.save(&paths.config)?;
            app.status = format!("Night {night}: {member} cleared");
        }
        KeyCode::Char('P') if row.is_some() => {
            let (team, name, _) = row.unwrap();
            let config = read_config(&paths.config)?;
            for member in &team_by_id(&config, team)?.members {
                judging.set_mark(night, team, &member.name, Some(Mark::Present));
            }
            judging.save(&paths.config)?;
            let t = judging.tally(team, Some(night));
            app.status = format!("Night {night}: {name} all present {}/{}", t.present, t.marked);
            // Jump to the next team's first member.
            while rows.get(app.selected + 1).is_some_and(|r| r.0 == team) {
                app.selected += 1;
            }
            advance(app);
        }
        KeyCode::Char(c @ ('f' | 'b')) if row.is_some() => {
            let (team, _, member) = row.unwrap();
            let want = if c == 'f' { "F" } else { "M" };
            let new = if judging.gender(team, &member) == want { "" } else { want };
            judging.set_gender(team, &member, new);
            judging.save(&paths.config)?;
            app.status = format!("{member}: {}", match new { "F" => "girl", "M" => "boy", _ => "gender cleared" });
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Case-insensitive substring match; an empty filter matches everything.
fn matches_filter(filter: &str, key: &str) -> bool {
    filter.is_empty() || key.to_lowercase().contains(&filter.to_lowercase())
}

/// Text a team row is searched by on the Teams, Projects and Scores tabs.
fn team_key(paths: &EventPaths, team: &Team) -> String {
    let members: Vec<String> = team
        .members
        .iter()
        .map(|member| format!("{} {}", member.name, member.github))
        .collect();
    format!(
        "#{:02} {} {} {} {} {} {} {}",
        team.id,
        team.name,
        team.project.as_deref().unwrap_or(""),
        team.seat.as_deref().unwrap_or(""),
        team.phone.as_deref().unwrap_or(""),
        team.repo,
        state(paths, team, &stats(paths, team)),
        members.join(" ")
    )
}

fn member_key(member: &MemberContribution) -> String {
    format!("#{:02} {} {} {}", member.team_id, member.team_name, member.name, member.github)
}

/// Searches the day heading as shown on screen (derived from the event start), not the stored day name.
fn checklist_key(item: &agenda::ChecklistItem, start: &str) -> String {
    format!(
        "{} {} {} {}",
        agenda::day_heading(start, item.day_idx),
        item.time,
        item.title,
        if item.done { "done" } else { "open" }
    )
}

/// Teams of the active event that pass the current filter, in file order.
fn visible_teams(app: &AppState, paths: &EventPaths) -> AppResult<Vec<Team>> {
    let config = read_config(&paths.config)?;
    Ok(config
        .teams
        .into_iter()
        .filter(|team| matches_filter(&app.filter, &team_key(paths, team)))
        .collect())
}

#[derive(Debug, Clone)]
struct MemberContribution {
    team_id: u8,
    team_name: String,
    name: String,
    github: String,
    commits: usize,
    last: Option<i64>,
}

fn normalized_author(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn member_commit_summary(stats: &Stats, member: &Member) -> (usize, Option<i64>) {
    let aliases = [
        normalized_author(&member.name),
        normalized_author(member.github.trim_start_matches('@')),
    ];
    let mut commits = 0;
    let mut last = None;
    for (author, count) in &stats.authors {
        let normalized = normalized_author(author);
        if aliases
            .iter()
            .any(|alias| !alias.is_empty() && *alias == normalized)
        {
            commits += count;
            if let Some(timestamp) = stats.author_last.get(author) {
                last = Some(last.map_or(*timestamp, |current: i64| current.max(*timestamp)));
            }
        }
    }
    (commits, last)
}

fn member_leaderboard(app: &AppState) -> AppResult<Vec<MemberContribution>> {
    let Some(paths) = app.event.as_ref() else {
        return Ok(Vec::new());
    };
    let config = read_config(&paths.config)?;
    let mut members = Vec::new();
    for team in &config.teams {
        let activity = stats(paths, team);
        for member in &team.members {
            let (commits, last) = member_commit_summary(&activity, member);
            members.push(MemberContribution {
                team_id: team.id,
                team_name: team.name.clone(),
                name: member.name.clone(),
                github: member.github.clone(),
                commits,
                last,
            });
        }
    }
    sort_member_contributions(&mut members);
    Ok(members)
}

fn sort_member_contributions(members: &mut [MemberContribution]) {
    members.sort_by(|left, right| {
        right
            .commits
            .cmp(&left.commits)
            .then_with(|| right.last.cmp(&left.last))
            .then_with(|| left.team_id.cmp(&right.team_id))
            .then_with(|| left.name.cmp(&right.name))
    });
}

#[derive(Parser)]
#[command(
    name = "hackmgr",
    about = "Read-only hackathon monitor and mentor dashboard"
)]
struct Cli {
    #[arg(long, global = true, help = "Select an event by slug")]
    event: Option<String>,
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    Init,
    Team(TeamArgs),
    Member(MemberArgs),
    Setup,
    Sync(TeamIdArgs),
    Status,
    Watch(WatchArgs),
    Ids,
    Tui,
    Event {
        #[command(subcommand)]
        command: EventCommand,
    },
    Goal(GoalArgs),
    Note(NoteArgs),
    Flag {
        id: u8,
    },
    Fetch(TeamIdArgs),
    Pull(TeamIdArgs),
    Fork(ForkArgs),
    Queue,
    Present {
        id: u8,
    },
    Score(ScoreCliArgs),
    /// Snapshot the event's data files into <event>/backups/ now
    Backup,
}

#[derive(Args)]
struct ScoreCliArgs {
    id: u8,
    #[arg(long, default_value_t = 1)]
    day: usize,
    /// Day 1: validation. Day 2: PowerPoint creativity. Presence comes from the night roll calls.
    #[arg(required = true)]
    points: Vec<u8>,
}

#[derive(Args)]
struct TeamArgs {
    id: u8,
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    repo: Option<String>,
    #[arg(long)]
    phone: Option<String>,
}

#[derive(Args)]
struct MemberArgs {
    id: u8,
    name: String,
    #[arg(long, default_value = "")]
    github: String,
}

#[derive(Args)]
struct TeamIdArgs {
    id: Option<u8>,
}

#[derive(Args)]
struct WatchArgs {
    id: u8,
    #[arg(long, default_value_t = 45)]
    every: u64,
}

#[derive(Subcommand)]
enum EventCommand {
    Create {
        slug: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        start: String,
        #[arg(long)]
        deadline: String,
    },
    List,
    Use {
        slug: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum GoalOp {
    Add,
    Done,
    Undo,
}

#[derive(Args)]
struct GoalArgs {
    id: u8,
    op: GoalOp,
    arg: String,
}

#[derive(Args)]
struct NoteArgs {
    id: u8,
    arg: String,
}

#[derive(Args)]
struct ForkArgs {
    id: Option<u8>,
    #[arg(long)]
    github: bool,
}

fn project_root() -> AppResult<PathBuf> {
    Ok(std::env::var_os("HACKMGR_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR"))))
}

fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for ch in value.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            dash = false;
        } else if !slug.is_empty() && !dash {
            slug.push('-');
            dash = true;
        }
    }
    slug.trim_matches('-').to_string()
}

fn legacy_slug(root: &Path) -> AppResult<Option<String>> {
    let config = root.join("teams.json");
    if !config.is_file() {
        return Ok(None);
    }
    let cfg = read_config(&config)?;
    Ok(Some(slugify(&cfg.event)))
}

fn list_events(root: &Path) -> AppResult<Vec<String>> {
    let mut events = Vec::new();
    if let Some(slug) = legacy_slug(root)? {
        events.push(slug);
    }
    let events_dir = root.join("events");
    if events_dir.is_dir() {
        for entry in fs::read_dir(events_dir).map_err(|e| format!("cannot list events: {e}"))? {
            let entry = entry.map_err(|e| format!("cannot read event entry: {e}"))?;
            if entry.path().join("teams.json").is_file() {
                events.push(entry.file_name().to_string_lossy().to_string());
            }
        }
    }
    events.sort();
    events.dedup();
    Ok(events)
}

fn pick_event(root: &Path, requested: Option<&str>) -> AppResult<String> {
    let events = list_events(root)?;
    if let Some(slug) = requested {
        if events.iter().any(|event| event == slug) {
            return Ok(slug.into());
        }
        return Err(format!(
            "no event with slug {slug}; available: {}",
            if events.is_empty() {
                "(none)".into()
            } else {
                events.join(", ")
            }
        ));
    }
    let active = root.join(".active-event");
    if let Ok(slug) = fs::read_to_string(active) {
        let slug = slug.trim();
        if events.iter().any(|event| event == slug) {
            return Ok(slug.into());
        }
    }
    if let Some(slug) = legacy_slug(root)? {
        return Ok(slug);
    }
    events
        .into_iter()
        .next()
        .ok_or_else(|| "no events configured; run: hackmgr init".into())
}

fn read_config(path: &Path) -> AppResult<Config> {
    let content =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&content).map_err(|e| format!("invalid JSON in {}: {e}", path.display()))
}

fn write_config(path: &Path, config: &Config) -> AppResult<()> {
    let content =
        serde_json::to_string_pretty(config).map_err(|e| format!("cannot encode config: {e}"))?;
    fs::write(path, format!("{content}\n"))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn parse_local_time(value: &str) -> AppResult<DateTime<Local>> {
    let naive = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M")
        .map_err(|_| format!("invalid date {value:?}; expected YYYY-MM-DD HH:MM"))?;
    naive
        .and_local_timezone(Local)
        .single()
        .ok_or_else(|| format!("ambiguous or invalid local time: {value}"))
}

fn create_event(root: &Path, slug: &str, name: &str, start: &str, deadline: &str) -> AppResult<()> {
    if slug.is_empty()
        || !slug
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        || slug.starts_with('-')
        || slug.ends_with('-')
        || slug.contains("--")
    {
        return Err("event slug must contain lowercase letters, digits, and single hyphens".into());
    }
    let start_at = parse_local_time(start)?;
    let deadline_at = parse_local_time(deadline)?;
    if deadline_at <= start_at {
        return Err("deadline must be later than start".into());
    }
    if list_events(root)?.iter().any(|event| event == slug) {
        return Err(format!("event already exists: {slug}"));
    }
    let dir = root.join("events").join(slug);
    if dir.exists() {
        return Err(format!("event workspace already exists: {}", dir.display()));
    }
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create event directory: {e}"))?;
    let config = Config {
        event: name.into(),
        start: start.into(),
        deadline: deadline.into(),
        ..Config::default()
    };
    write_config(&dir.join("teams.json"), &config)?;
    fs::write(root.join(".active-event"), format!("{slug}\n"))
        .map_err(|e| format!("cannot select event: {e}"))?;
    println!("created event {slug}");
    Ok(())
}

fn load_mentor(paths: &EventPaths) -> AppResult<BTreeMap<String, MentorTeam>> {
    if !paths.mentor.is_file() {
        return Ok(BTreeMap::new());
    }
    let content = fs::read_to_string(&paths.mentor)
        .map_err(|e| format!("cannot read {}: {e}", paths.mentor.display()))?;
    serde_json::from_str(&content)
        .map_err(|e| format!("invalid mentor data {}: {e}", paths.mentor.display()))
}

fn save_mentor(paths: &EventPaths, mentor: &BTreeMap<String, MentorTeam>) -> AppResult<()> {
    let content = serde_json::to_string_pretty(mentor)
        .map_err(|e| format!("cannot encode mentor data: {e}"))?;
    fs::write(&paths.mentor, format!("{content}\n"))
        .map_err(|e| format!("cannot write {}: {e}", paths.mentor.display()))
}

fn mentor_team<'a>(
    mentor: &'a mut BTreeMap<String, MentorTeam>,
    team_id: u8,
) -> &'a mut MentorTeam {
    mentor.entry(team_id.to_string()).or_default()
}

fn team_by_id(config: &Config, id: u8) -> AppResult<&Team> {
    config
        .teams
        .iter()
        .find(|team| team.id == id)
        .ok_or_else(|| format!("no team with id {id}"))
}

fn team_by_id_mut(config: &mut Config, id: u8) -> AppResult<&mut Team> {
    config
        .teams
        .iter_mut()
        .find(|team| team.id == id)
        .ok_or_else(|| format!("no team with id {id}"))
}

// The TUI redraws every 150 ms and several panels read every team's history, so read-only
// queries are cached briefly instead of spawning git per team per frame.
static GIT_CACHE: Mutex<BTreeMap<String, (Instant, AppResult<String>)>> = Mutex::new(BTreeMap::new());
const GIT_CACHE_TTL: Duration = Duration::from_secs(5);

fn clear_git_cache() {
    GIT_CACHE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn git_cached(paths: &EventPaths, team: &Team, args: &[&str]) -> AppResult<String> {
    let key = format!("{}\0{}", paths.repo_dir(team).display(), args.join("\0"));
    if let Some((at, result)) = GIT_CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        if at.elapsed() < GIT_CACHE_TTL {
            return result.clone();
        }
    }
    let result = git(paths, team, args);
    GIT_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, (Instant::now(), result.clone()));
    result
}

fn git(paths: &EventPaths, team: &Team, args: &[&str]) -> AppResult<String> {
    // Anything that is not a pure read may change history: drop cached reads.
    if !matches!(args.first(), Some(&("log" | "symbolic-ref" | "rev-parse" | "for-each-ref"))) {
        clear_git_cache();
    }
    let dir = paths.repo_dir(team);
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("TZ", "Africa/Algiers")
        .stdin(Stdio::null());
    let output = command
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() {
            format!("git {} failed", args.join(" "))
        } else {
            detail
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn run_git_at(dir: &Path, args: &[&str]) -> AppResult<String> {
    clear_git_cache();
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("TZ", "Africa/Algiers")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() {
            format!("git {} failed", args.join(" "))
        } else {
            detail
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

struct LockGuard {
    path: PathBuf,
}

impl LockGuard {
    fn acquire(path: PathBuf) -> AppResult<Self> {
        for _ in 0..600 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    let _ = write!(file, "{}", std::process::id());
                    return Ok(Self { path });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if lock_is_stale(&path) {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                Err(error) => return Err(format!("cannot lock {}: {error}", path.display())),
            }
        }
        Err(format!("timed out waiting for lock {}", path.display()))
    }
}

/// A lock is stale when its owner process is gone (killed or crashed), or when it is an
/// old-style empty lock older than a minute.
fn lock_is_stale(path: &Path) -> bool {
    let owner = fs::read_to_string(path).ok().and_then(|text| text.trim().parse::<u32>().ok());
    match owner {
        Some(pid) => !Path::new(&format!("/proc/{pid}")).exists(),
        None => fs::metadata(path)
            .and_then(|meta| meta.modified())
            .is_ok_and(|time| time.elapsed().unwrap_or_default() > Duration::from_secs(60)),
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
fn set_writable(path: &Path, writable: bool) -> AppResult<()> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = fs::symlink_metadata(path)
        .map_err(|e| format!("cannot inspect {}: {e}", path.display()))?;
    if metadata.file_type().is_symlink() {
        return Ok(());
    }
    let mut permissions = metadata.permissions();
    let mode = permissions.mode();
    permissions.set_mode(if writable {
        mode | 0o200
    } else {
        mode & !0o222
    });
    fs::set_permissions(path, permissions)
        .map_err(|e| format!("cannot change permissions on {}: {e}", path.display()))
}

#[cfg(not(unix))]
fn set_writable(path: &Path, writable: bool) -> AppResult<()> {
    let metadata =
        fs::metadata(path).map_err(|e| format!("cannot inspect {}: {e}", path.display()))?;
    let mut permissions = metadata.permissions();
    permissions.set_readonly(!writable);
    fs::set_permissions(path, permissions)
        .map_err(|e| format!("cannot change permissions on {}: {e}", path.display()))
}

fn chmod_tree(root: &Path, writable: bool) -> AppResult<()> {
    if !root.exists() {
        return Ok(());
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in
            fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        {
            let entry = entry.map_err(|e| format!("cannot read directory entry: {e}"))?;
            let path = entry.path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            let metadata = fs::symlink_metadata(&path)
                .map_err(|e| format!("cannot inspect {}: {e}", path.display()))?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                stack.push(path.clone());
            }
            set_writable(&path, writable)?;
        }
    }
    set_writable(root, writable)
}

fn ensure_hooks(paths: &EventPaths) -> AppResult<()> {
    fs::create_dir_all(&paths.hooks).map_err(|e| format!("cannot create hooks directory: {e}"))?;
    for hook in ["pre-commit", "commit-msg", "pre-merge-commit", "pre-push"] {
        let path = paths.hooks.join(hook);
        fs::write(
            &path,
            "#!/bin/sh\necho 'hackmgr: read-only checkout' >&2\nexit 1\n",
        )
        .map_err(|e| format!("cannot write hook {}: {e}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("cannot make hook executable: {e}"))?;
        }
    }
    Ok(())
}

fn harden(paths: &EventPaths, team: &Team) -> AppResult<()> {
    ensure_hooks(paths)?;
    let hook_path = paths
        .hooks
        .canonicalize()
        .map_err(|e| format!("cannot resolve hooks path: {e}"))?;
    git(
        paths,
        team,
        &["config", "core.hooksPath", &hook_path.to_string_lossy()],
    )?;
    git(
        paths,
        team,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            "DISABLED_READ_ONLY",
        ],
    )?;
    Ok(())
}

/// Fails when the team's repo is locked. Reads `teams.json` again so long-running processes
/// (the tmux wall) notice a lock set after they started.
fn ensure_unlocked(paths: &EventPaths, team: &Team) -> AppResult<()> {
    let locked_at = read_config(&paths.config)
        .ok()
        .and_then(|config| config.teams.into_iter().find(|t| t.id == team.id))
        .and_then(|t| t.locked_at);
    match locked_at {
        Some(at) => Err(format!("repo locked since {at} (commits frozen)")),
        None => Ok(()),
    }
}

fn sync_team(paths: &EventPaths, team: &Team) -> AppResult<()> {
    if team.repo.trim().is_empty() {
        return Err("no repository configured".into());
    }
    ensure_unlocked(paths, team)?;
    fs::create_dir_all(&paths.repos)
        .map_err(|e| format!("cannot create {}: {e}", paths.repos.display()))?;
    let _lock = LockGuard::acquire(paths.repos.join(format!(".lock{}", team.id)))?;
    let dir = paths.repo_dir(team);
    if !dir.exists() {
        let output = Command::new("git")
            .args(["clone", "--quiet", &team.repo])
            .arg(&dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("TZ", "Africa/Algiers")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot run git clone: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
    } else if !dir.join(".git").exists() {
        return Err(format!(
            "{} exists but is not a Git checkout",
            dir.display()
        ));
    }

    chmod_tree(&dir, true)?;
    let result = (|| {
        git(paths, team, &["fetch", "--all", "--prune", "--quiet"])?;
        let _ = git(paths, team, &["remote", "set-head", "origin", "-a"]);
        let head = git(
            paths,
            team,
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
        )
        .unwrap_or_default();
        if !head.is_empty() {
            git(paths, team, &["reset", "--hard", "--quiet", &head])?;
            git(paths, team, &["clean", "-fdq"])?;
        }
        harden(paths, team)
    })();
    let lock_result = chmod_tree(&dir, false);
    result?;
    lock_result
}

fn fetch_only(paths: &EventPaths, team: &Team) -> AppResult<()> {
    ensure_unlocked(paths, team)?;
    if !paths.repo_dir(team).exists() {
        return sync_team(paths, team);
    }
    git(paths, team, &["fetch", "--all", "--prune", "--quiet"])?;
    let _ = git(paths, team, &["remote", "set-head", "origin", "-a"]);
    Ok(())
}

fn ref_name(paths: &EventPaths, team: &Team) -> String {
    git_cached(
        paths,
        team,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .unwrap_or_default()
}

fn stats(paths: &EventPaths, team: &Team) -> Stats {
    let mut result = Stats::default();
    // Every remote branch, not only the default one: teams often work on side branches first.
    result.branches = git_cached(
        paths,
        team,
        &["for-each-ref", "--format=%(refname:lstrip=3)%09%(committerdate:unix)", "refs/remotes/origin"],
    )
    .map(|out| parse_branches(&out))
    .unwrap_or_default();
    if result.branches.is_empty() {
        return result;
    }
    let log = match git_cached(
        paths,
        team,
        &[
            "log",
            "--remotes=origin",
            "--format=%ct%x1f%an%x1f%s%x1f%ad",
            "--date=format-local:%w",
        ],
    ) {
        Ok(log) => log,
        Err(_) => return result,
    };
    let now = Local::now().timestamp();
    let mut buckets = [0usize; 12];
    for (index, line) in log.lines().enumerate() {
        let fields: Vec<&str> = line.split('\x1f').collect();
        if fields.len() != 4 {
            continue;
        }
        let Ok(timestamp) = fields[0].parse::<i64>() else {
            continue;
        };
        let author = fields[1].to_string();
        *result.authors.entry(author.clone()).or_default() += 1;
        result
            .author_last
            .entry(author)
            .and_modify(|latest| *latest = (*latest).max(timestamp))
            .or_insert(timestamp);
        if let Some(day) = result.days.get_mut(fields[3]) {
            *day += 1;
        }
        let age_hours = (now - timestamp).div_euclid(3600);
        if (0..12).contains(&age_hours) {
            buckets[11 - age_hours as usize] += 1;
        }
        if index == 0 {
            result.last = Some(timestamp);
            result.msg = fields[2].to_string();
        }
        result.commits += 1;
    }
    let top = buckets.iter().copied().max().unwrap_or(0).max(1);
    result.spark = buckets
        .iter()
        .map(|&count| {
            if count == 0 {
                ' '
            } else {
                SPARK[(count * 7 / top).min(7)]
                    .chars()
                    .next()
                    .unwrap_or(' ')
            }
        })
        .collect();
    result
}

/// Parses `for-each-ref` lines `name<TAB>unix time` into branches, newest first, without `HEAD`.
fn parse_branches(out: &str) -> Vec<(String, i64)> {
    let mut branches: Vec<(String, i64)> = out
        .lines()
        .filter_map(|line| {
            let (name, time) = line.split_once('\t')?;
            (name != "HEAD").then(|| (name.to_string(), time.trim().parse().unwrap_or(0)))
        })
        .collect();
    branches.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    branches
}

/// Short branch summary for tables: `main` or `3 · newest-branch`.
fn branch_summary(stats: &Stats) -> String {
    match stats.branches.as_slice() {
        [] => "-".into(),
        [(only, _)] => only.clone(),
        [(newest, _), ..] => format!("{} · {newest}", stats.branches.len()),
    }
}

fn state(paths: &EventPaths, team: &Team, stats: &Stats) -> &'static str {
    if team.repo.trim().is_empty() {
        return "NO REPO";
    }
    if !paths.repo_dir(team).exists() {
        return "NOT SYNCED";
    }
    let Some(last) = stats.last else {
        return "NO COMMITS";
    };
    let age = Local::now().timestamp() - last;
    if age < 3600 {
        "ACTIVE"
    } else if age < STALE_HOURS * 3600 {
        "OK"
    } else {
        "STALE"
    }
}

fn ago(timestamp: Option<i64>) -> String {
    let Some(timestamp) = timestamp else {
        return "-".into();
    };
    let seconds = Local::now().timestamp() - timestamp;
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{}m", seconds / 60)
    } else if seconds < 86400 {
        format!("{}h{:02}m", seconds / 3600, (seconds % 3600) / 60)
    } else {
        format!("{}d", seconds / 86400)
    }
}

fn countdown(config: &Config) -> String {
    match parse_local_time(&config.deadline) {
        Ok(deadline) => {
            let seconds = (deadline - Local::now()).num_seconds();
            if seconds <= 0 {
                "SUBMISSION CLOSED".into()
            } else {
                format!(
                    "deadline in {:02}:{:02}:{:02}",
                    seconds / 3600,
                    (seconds % 3600) / 60,
                    seconds % 60
                )
            }
        }
        Err(_) => "invalid deadline".into(),
    }
}

fn goal_percent(data: &MentorTeam) -> u16 {
    if data.goals.is_empty() {
        return 0;
    }
    ((data.goals.iter().filter(|goal| goal.done).count() * 100) / data.goals.len()) as u16
}

fn bar(percent: u16) -> String {
    let filled = ((percent as usize + 5) / 10).min(10);
    format!(
        "{}{} {:>3}%",
        "█".repeat(filled),
        "░".repeat(10 - filled),
        percent
    )
}

fn flags(stats: &Stats) -> &'static str {
    match stats.last {
        None => "NO COMMITS",
        Some(last) if Local::now().timestamp() - last >= STALE_HOURS * 3600 => "STALE",
        Some(_) => "-",
    }
}

fn initialize(root: &Path) -> AppResult<()> {
    let path = root.join("teams.json");
    if path.exists() {
        return Err("teams.json already exists".into());
    }
    write_config(&path, &Config::default())?;
    println!("created {}", path.display());
    Ok(())
}

fn event_command(root: &Path, command: EventCommand) -> AppResult<()> {
    match command {
        EventCommand::Create {
            slug,
            name,
            start,
            deadline,
        } => create_event(root, &slug, &name, &start, &deadline),
        EventCommand::List => {
            let events = list_events(root)?;
            let active = pick_event(root, None).ok();
            for slug in events {
                println!(
                    "{} {slug}",
                    if active.as_deref() == Some(&slug) {
                        "*"
                    } else {
                        " "
                    }
                );
            }
            Ok(())
        }
        EventCommand::Use { slug } => {
            let selected = pick_event(root, Some(&slug))?;
            fs::write(root.join(".active-event"), format!("{selected}\n"))
                .map_err(|e| format!("cannot select event: {e}"))?;
            println!("selected event {selected}");
            Ok(())
        }
    }
}

fn team_command(paths: &EventPaths, args: TeamArgs) -> AppResult<()> {
    let mut config = read_config(&paths.config)?;
    let team = team_by_id_mut(&mut config, args.id)?;
    if let Some(name) = args.name {
        team.name = name;
    }
    if let Some(repo) = args.repo {
        team.repo = repo;
    }
    if let Some(phone) = args.phone {
        team.phone = Some(phone);
    }
    let result = team.clone();
    write_config(&paths.config, &config)?;
    println!(
        "team {}: {} (phone: {}) -> {}",
        result.id,
        result.name,
        result.phone.as_deref().unwrap_or("-"),
        if result.repo.is_empty() {
            "(no repo)"
        } else {
            &result.repo
        }
    );
    Ok(())
}

fn member_command(paths: &EventPaths, args: MemberArgs) -> AppResult<()> {
    let mut config = read_config(&paths.config)?;
    let team = team_by_id_mut(&mut config, args.id)?;
    if team.members.len() >= MAX_MEMBERS {
        return Err(format!(
            "team {} already has {MAX_MEMBERS} members",
            args.id
        ));
    }
    team.members.push(Member {
        name: args.name.clone(),
        github: args.github,
    });
    let count = team.members.len();
    let team_name = team.name.clone();
    write_config(&paths.config, &config)?;
    println!(
        "added {} to {} ({count}/{MAX_MEMBERS})",
        args.name, team_name
    );
    Ok(())
}

fn setup_or_sync(paths: &EventPaths, only: Option<u8>) -> AppResult<()> {
    let config = read_config(&paths.config)?;
    if let Some(id) = only {
        team_by_id(&config, id)?;
    }
    let selected: Vec<&Team> = config
        .teams
        .iter()
        .filter(|team| only.is_none_or(|id| team.id == id))
        .collect();
    let mut failed = false;
    for team in selected {
        if team.repo.trim().is_empty() {
            println!("[skip] #{:02} {}", team.id, team.name);
            continue;
        }
        match sync_team(paths, team) {
            Ok(()) => println!("[ok]   #{:02} {}", team.id, team.name),
            Err(error) => {
                failed = true;
                eprintln!("[fail] #{:02} {}: {error}", team.id, team.name);
            }
        }
    }
    if failed {
        Err("one or more repositories failed to sync".into())
    } else {
        Ok(())
    }
}

fn status_command(paths: &EventPaths) -> AppResult<()> {
    let config = read_config(&paths.config)?;
    println!("{}  |  {}\n", config.event, countdown(&config));
    println!(
        "{:>2} {:<16} {:<11} {:>4} {:>4} {:>4} {:>4} {:>7}  LAST MESSAGE",
        "#", "TEAM", "STATE", "COM", "THU", "FRI", "SAT", "LAST"
    );
    for team in &config.teams {
        let activity = stats(paths, team);
        println!(
            "{:>2} {:<16} {:<11} {:>4} {:>4} {:>4} {:>4} {:>7}  {}",
            team.id,
            team.name.chars().take(16).collect::<String>(),
            state(paths, team, &activity),
            activity.commits,
            activity.days.get("4").copied().unwrap_or(0),
            activity.days.get("5").copied().unwrap_or(0),
            activity.days.get("6").copied().unwrap_or(0),
            ago(activity.last),
            activity.msg.chars().take(50).collect::<String>()
        );
    }
    Ok(())
}

fn watch(paths: &EventPaths, id: u8, every: u64) -> AppResult<()> {
    let config = read_config(&paths.config)?;
    let team = team_by_id(&config, id)?.clone();
    let mut last_sync = 0u64;
    loop {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if now.saturating_sub(last_sync) >= every {
            if let Err(error) = sync_team(paths, &team) {
                eprintln!("sync: {error}");
            }
            last_sync = now;
        }
        let activity = stats(paths, &team);
        let reference = ref_name(paths, &team);
        print!("\x1b]2;#{} {}\x07\x1b[H\x1b[J", team.id, team.name);
        println!(
            "\x1b[1;36m#{} {} | {}c | last {} | {} {}\x1b[0m",
            team.id,
            team.name,
            activity.commits,
            ago(activity.last),
            state(paths, &team, &activity),
            activity.spark
        );
        if !reference.is_empty() {
            match git(
                paths,
                &team,
                &[
                    "log",
                    &reference,
                    "-n",
                    "18",
                    "--format=%h%x1f%ad%x1f%an%x1f%s",
                    "--date=format-local:%a %H:%M",
                ],
            ) {
                Ok(log) => {
                    for line in log.lines() {
                        let columns: Vec<&str> = line.split('\x1f').collect();
                        if columns.len() == 4 {
                            println!(
                                "\x1b[33m{}\x1b[0m {} {}: {}",
                                columns[0], columns[1], columns[2], columns[3]
                            );
                        }
                    }
                }
                Err(error) => eprintln!("{error}"),
            }
        } else {
            println!("(no commits yet / not synced)");
        }
        io::stdout().flush().map_err(|e| e.to_string())?;
        thread::sleep(Duration::from_secs(5));
    }
}

fn fork_team(paths: &EventPaths, team: &Team, github: bool) -> AppResult<String> {
    if team.repo.trim().is_empty() {
        return Err("team has no repository configured".into());
    }
    if !paths.repo_dir(team).exists() {
        return Err("not synced yet (pull first)".into());
    }
    if github {
        if Command::new("gh")
            .arg("--version")
            .stdout(Stdio::null())
            .status()
            .is_err()
        {
            return Err("gh CLI not installed".into());
        }
        let output = Command::new("gh")
            .args(["repo", "fork", &team.repo, "--clone=false"])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot run gh: {e}"))?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .trim()
        .to_string();
        if !output.status.success() {
            return Err(if text.is_empty() {
                format!("GitHub fork failed ({})", output.status)
            } else {
                text
            });
        }
        return Ok(if text.is_empty() {
            "forked on GitHub".into()
        } else {
            text
        });
    }
    let dest = paths
        .root
        .join("events")
        .join(&paths.slug)
        .join("forks")
        .join(format!("team{:02}", team.id));
    if dest.exists() {
        return Err(format!("already forked: {}", dest.display()));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create fork directory: {e}"))?;
    }
    let output = Command::new("git")
        .args(["clone", "--quiet"])
        .arg(paths.repo_dir(team))
        .arg(&dest)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run git clone: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    run_git_at(&dest, &["remote", "set-url", "origin", team.repo.as_str()])?;
    Ok(format!("writable copy: {}", dest.display()))
}

fn update_mentor(
    paths: &EventPaths,
    team_id: u8,
    operation: impl FnOnce(&mut MentorTeam) -> AppResult<()>,
) -> AppResult<MentorTeam> {
    let config = read_config(&paths.config)?;
    team_by_id(&config, team_id)?;
    let mut mentor = load_mentor(paths)?;
    let data = mentor_team(&mut mentor, team_id);
    operation(data)?;
    let updated = data.clone();
    save_mentor(paths, &mentor)?;
    Ok(updated)
}

fn cli_goal(paths: &EventPaths, id: u8, op: GoalOp, arg: String) -> AppResult<()> {
    let config = read_config(&paths.config)?;
    let team = team_by_id(&config, id)?;
    let data = update_mentor(paths, id, |data| match op {
        GoalOp::Add => {
            data.goals.push(Goal {
                t: arg,
                done: false,
            });
            Ok(())
        }
        GoalOp::Done | GoalOp::Undo => {
            let index = arg
                .parse::<usize>()
                .map_err(|_| "goal number must be an integer".to_string())?;
            let Some(goal) = index.checked_sub(1).and_then(|i| data.goals.get_mut(i)) else {
                return Err(format!("no goal {arg} for team {id}"));
            };
            goal.done = matches!(op, GoalOp::Done);
            Ok(())
        }
    })?;
    println!("{}: {}", team.name, bar(goal_percent(&data)));
    Ok(())
}

fn cli_note(paths: &EventPaths, id: u8, text: String) -> AppResult<()> {
    update_mentor(paths, id, |data| {
        data.notes.insert(
            0,
            Note {
                ts: Local::now().format("%a %H:%M").to_string(),
                text,
            },
        );
        Ok(())
    })?;
    Ok(())
}

fn launch_presentation(config_path: &Path, team_id: u8) -> AppResult<String> {
    let judging = judging::Judging::load(config_path)?;
    let files = judging.slide_files(config_path, team_id);
    if files.is_empty() {
        return Err(format!("no slide files found for team #{team_id:02} in {}", judging.slides_dir(config_path).display()));
    }
    let target_file = &files[0];
    let viewer = &judging.viewer;
    let mut cmd = Command::new(viewer);
    cmd.arg(target_file);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cmd.spawn() {
        Ok(_) => Ok(format!("launched {} with {}", target_file.file_name().unwrap_or_default().to_string_lossy(), viewer)),
        Err(e) => Err(format!("failed to spawn viewer '{viewer}': {e}")),
    }
}

fn cli_score(paths: &EventPaths, args: ScoreCliArgs) -> AppResult<()> {
    if args.day < 1 || args.day > 2 {
        return Err("day must be 1 or 2".into());
    }
    let day_idx = args.day - 1;
    let mut judging = judging::Judging::load(&paths.config)?;
    let config = read_config(&paths.config)?;
    let team = team_by_id(&config, args.id)?;
    judging.set_day(args.id, day_idx, &args.points)?;
    judging.save(&paths.config)?;
    println!(
        "Team #{:02} {} Day {} ({}): {}/{} -> result {:.1}%",
        team.id,
        team.name,
        args.day,
        judging.criteria_names(day_idx),
        judging.total(args.id, day_idx).unwrap_or(0),
        judging.day_max(day_idx),
        judging.weighted(args.id)
    );
    Ok(())
}

fn cli_flag(paths: &EventPaths, id: u8) -> AppResult<()> {
    let data = update_mentor(paths, id, |data| {
        data.needs = !data.needs;
        Ok(())
    })?;
    let config = read_config(&paths.config)?;
    println!(
        "{}: needs mentor = {}",
        team_by_id(&config, id)?.name,
        data.needs
    );
    Ok(())
}

fn cli_fetch_pull_fork(
    paths: &EventPaths,
    id: Option<u8>,
    command: &str,
    github: bool,
) -> AppResult<()> {
    let config = read_config(&paths.config)?;
    if let Some(id) = id {
        team_by_id(&config, id)?;
    }
    let mut failed = false;
    for team in config
        .teams
        .iter()
        .filter(|team| id.is_none_or(|id| team.id == id))
    {
        let result = match command {
            "fetch" => fetch_only(paths, team).map(|_| "fetched refs".to_string()),
            "pull" => sync_team(paths, team).map(|_| "synced".to_string()),
            "fork" => fork_team(paths, team, github),
            _ => unreachable!(),
        };
        match result {
            Ok(message) => println!("#{:02} {}: {message}", team.id, team.name),
            Err(error) => {
                failed = true;
                eprintln!("#{:02} {}: {error}", team.id, team.name);
            }
        }
    }
    if failed {
        Err(format!("one or more {command} operations failed"))
    } else {
        Ok(())
    }
}

#[derive(Debug)]
struct QueueRow {
    score: f32,
    slug: String,
    id: u8,
    team: String,
    state: String,
    progress: u16,
    needs: bool,
    notes: usize,
}

fn queue_rows(root: &Path) -> Vec<QueueRow> {
    let mut rows = Vec::new();
    let Ok(events) = list_events(root) else {
        return rows;
    };
    for slug in events {
        let Ok(paths) = EventPaths::open(root, &slug) else {
            continue;
        };
        let Ok(config) = read_config(&paths.config) else {
            continue;
        };
        let mentor = load_mentor(&paths).unwrap_or_default();
        for team in config.teams {
            let data = mentor
                .get(&team.id.to_string())
                .cloned()
                .unwrap_or_default();
            let activity = stats(&paths, &team);
            let status = state(&paths, &team, &activity);
            let progress = goal_percent(&data);
            let score = (if data.needs { 3.0 } else { 0.0 })
                + (if status == "STALE" || status == "NO COMMITS" {
                    2.0
                } else {
                    0.0
                })
                + (1.0 - progress as f32 / 100.0);
            if score >= 1.5 {
                rows.push(QueueRow {
                    score,
                    slug: slug.clone(),
                    id: team.id,
                    team: team.name,
                    state: status.into(),
                    progress,
                    needs: data.needs,
                    notes: data.notes.len(),
                });
            }
        }
    }
    rows.sort_by(|a, b| b.score.total_cmp(&a.score));
    rows
}

fn current_event_queue(app: &AppState, root: &Path) -> Vec<QueueRow> {
    let Some(slug) = app.event.as_ref().map(|paths| paths.slug.as_str()) else {
        return Vec::new();
    };
    queue_rows(root)
        .into_iter()
        .filter(|row| row.slug == slug)
        .collect()
}

fn event_overview(root: &Path, slug: &str) -> AppResult<(EventPaths, Config, u16, usize)> {
    let paths = EventPaths::open(root, slug)?;
    let config = read_config(&paths.config)?;
    let mentor = load_mentor(&paths)?;
    let progress = if config.teams.is_empty() {
        0
    } else {
        let total: u16 = config
            .teams
            .iter()
            .map(|team| {
                mentor
                    .get(&team.id.to_string())
                    .map(goal_percent)
                    .unwrap_or(0)
            })
            .sum();
        total / config.teams.len() as u16
    };
    let needs = config
        .teams
        .iter()
        .filter(|team| {
            mentor
                .get(&team.id.to_string())
                .is_some_and(|data| data.needs)
        })
        .count();
    Ok((paths, config, progress, needs))
}

#[cfg(any())]
fn ui_block<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(Color::Cyan))
}

fn draw_ui(frame: &mut Frame<'_>, app: &AppState, root: &Path) {
    views::draw_ui(frame, app, root);
}

#[cfg(any())]
fn centered_rect(width_percent: u16, height: u16, area: Rect) -> Rect {
    let width = area.width.saturating_mul(width_percent) / 100;
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    Rect {
        x,
        y,
        width,
        height: height.min(area.height),
    }
}

#[cfg(any())]
fn draw_tab_bar(app: &AppState, root: &Path) -> Paragraph<'static> {
    let tabs = [
        ("Dashboard", UiScreen::Dashboard),
        ("Members", UiScreen::Members),
        ("Teams", UiScreen::Teams),
        ("Deadlines", UiScreen::Deadlines),
        ("Projects", UiScreen::Projects),
        ("Settings", UiScreen::Settings),
    ];
    let accent = app
        .event
        .as_ref()
        .and_then(|paths| read_config(&paths.config).ok())
        .map(|config| match config.theme.as_str() {
            "green" => Color::Green,
            "magenta" => Color::Magenta,
            _ => Color::Cyan,
        })
        .or_else(|| {
            pick_event(root, None)
                .ok()
                .and_then(|slug| EventPaths::open(root, &slug).ok())
                .and_then(|paths| read_config(&paths.config).ok())
                .map(|config| match config.theme.as_str() {
                    "green" => Color::Green,
                    "magenta" => Color::Magenta,
                    _ => Color::Cyan,
                })
        })
        .unwrap_or(Color::Cyan);
    let mut spans = Vec::new();
    for (index, (name, screen)) in tabs.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        let active = app.screen == *screen
            || (app.screen == UiScreen::Home && *screen == UiScreen::Dashboard)
            || (app.screen == UiScreen::Event && *screen == UiScreen::Teams)
            || (app.screen == UiScreen::Team && *screen == UiScreen::Teams);
        spans.push(Span::styled(
            format!(" {name} "),
            if active {
                Style::default()
                    .fg(Color::Black)
                    .bg(accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            },
        ));
    }
    Paragraph::new(Line::from(spans)).block(Block::default().borders(Borders::BOTTOM))
}

#[cfg(any())]
fn draw_dashboard(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    draw_home(frame, app, root, area);
}

#[cfg(any())]
fn draw_home(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let events = list_events(root).unwrap_or_default();
    let rows = events.iter().map(|slug| match event_overview(root, slug) {
        Ok((_paths, config, progress, needs)) => {
            let start = parse_local_time(&config.start)
                .map(|d| d.timestamp())
                .unwrap_or_default();
            let deadline = parse_local_time(&config.deadline)
                .map(|d| d.timestamp())
                .unwrap_or_default();
            let now = Local::now().timestamp();
            let status = if now < start {
                "upcoming"
            } else if now <= deadline {
                "LIVE"
            } else {
                "closed"
            };
            Row::new(vec![
                Cell::from(slug.clone()),
                Cell::from(config.event),
                Cell::from(config.start),
                Cell::from(config.deadline),
                Cell::from(config.teams.len().to_string()),
                Cell::from(status),
                Cell::from(bar(progress)),
                Cell::from(if needs == 0 {
                    "-".into()
                } else {
                    needs.to_string()
                }),
            ])
        }
        Err(error) => Row::new(vec![
            Cell::from(slug.clone()),
            Cell::from(error),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
        ]),
    });
    let rows: Vec<Row> = rows.collect();
    let mut state = TableState::default();
    if !rows.is_empty() {
        state.select(Some(app.selected.min(rows.len() - 1)));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(16),
            Constraint::Length(20),
            Constraint::Length(17),
            Constraint::Length(17),
            Constraint::Length(6),
            Constraint::Length(10),
            Constraint::Length(18),
            Constraint::Length(10),
        ],
    )
    .header(
        Row::new([
            "Slug", "Event", "Start", "Deadline", "Teams", "Status", "Goals", "Needs",
        ])
        .style(Style::default().add_modifier(Modifier::BOLD)),
    )
    .row_highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
    .highlight_symbol("> ")
    .block(ui_block(
        "hackmgr — events (Enter open, c create event, m mentor queue)",
    ));
    frame.render_stateful_widget(table, area, &mut state);
}

#[cfg(any())]
fn draw_queue(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let rows = queue_rows(root);
    let items = rows.iter().map(|row| {
        Row::new(vec![
            Cell::from(row.slug.clone()),
            Cell::from(format!("#{:02}", row.id)),
            Cell::from(row.team.clone()),
            Cell::from(row.state.clone()),
            Cell::from(bar(row.progress)),
            Cell::from(if row.needs { "NEEDS" } else { "-" }),
            Cell::from(row.notes.to_string()),
        ])
    });
    let rows: Vec<Row> = items.collect();
    let mut state = TableState::default();
    if !rows.is_empty() {
        state.select(Some(app.selected.min(rows.len() - 1)));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(16),
            Constraint::Length(4),
            Constraint::Length(18),
            Constraint::Length(12),
            Constraint::Length(18),
            Constraint::Length(8),
            Constraint::Length(6),
        ],
    )
    .header(
        Row::new(["Event", "#", "Team", "State", "Goals", "Flag", "Notes"])
            .style(Style::default().add_modifier(Modifier::BOLD)),
    )
    .row_highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
    .highlight_symbol("> ")
    .block(ui_block("Mentor queue — Enter open, Esc back"));
    frame.render_stateful_widget(table, area, &mut state);
}

#[cfg(any())]
fn draw_members(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let mut rows = Vec::new();
    for slug in list_events(root).unwrap_or_default() {
        if let Ok(paths) = EventPaths::open(root, &slug) {
            if let Ok(config) = read_config(&paths.config) {
                for team in config.teams {
                    for member in team.members {
                        rows.push(Row::new(vec![
                            Cell::from(config.event.clone()),
                            Cell::from(team.name.clone()),
                            Cell::from(member.name),
                            Cell::from(member.github),
                        ]));
                    }
                }
            }
        }
    }
    let mut state = TableState::default();
    if !rows.is_empty() {
        state.select(Some(app.selected.min(rows.len() - 1)));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(20),
            Constraint::Length(20),
            Constraint::Length(20),
            Constraint::Length(20),
        ],
    )
    .header(Row::new(["Event", "Team", "Member", "GitHub"]))
    .row_highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
    .highlight_symbol("> ")
    .block(ui_block("Members"));
    frame.render_stateful_widget(table, area, &mut state);
}

#[cfg(any())]
fn draw_teams(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let mut rows = Vec::new();
    for slug in list_events(root).unwrap_or_default() {
        if let Ok(paths) = EventPaths::open(root, &slug) {
            if let Ok(config) = read_config(&paths.config) {
                let mentor = load_mentor(&paths).unwrap_or_default();
                for team in config.teams {
                    let data = mentor
                        .get(&team.id.to_string())
                        .cloned()
                        .unwrap_or_default();
                    rows.push(Row::new(vec![
                        Cell::from(config.event.clone()),
                        Cell::from(format!("{:02}", team.id)),
                        Cell::from(team.name.clone()),
                        Cell::from(team.members.len().to_string()),
                        Cell::from(team.seat.unwrap_or_else(|| "-".into())),
                        Cell::from(bar(goal_percent(&data))),
                    ]));
                }
            }
        }
    }
    let mut state = TableState::default();
    if !rows.is_empty() {
        state.select(Some(app.selected.min(rows.len() - 1)));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(22),
            Constraint::Length(4),
            Constraint::Length(24),
            Constraint::Length(8),
            Constraint::Length(10),
            Constraint::Length(18),
        ],
    )
    .header(Row::new(["Event", "#", "Team", "Members", "Seat", "Goals"]))
    .row_highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
    .highlight_symbol("> ")
    .block(ui_block("Teams"));
    frame.render_stateful_widget(table, area, &mut state);
}

#[cfg(any())]
fn draw_deadlines(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let mut rows = Vec::new();
    for slug in list_events(root).unwrap_or_default() {
        if let Ok(paths) = EventPaths::open(root, &slug) {
            if let Ok(config) = read_config(&paths.config) {
                rows.push(Row::new(vec![
                    Cell::from(config.event.clone()),
                    Cell::from(config.start.clone()),
                    Cell::from(config.deadline.clone()),
                    Cell::from(countdown(&config)),
                ]));
            }
        }
    }
    let mut state = TableState::default();
    if !rows.is_empty() {
        state.select(Some(app.selected.min(rows.len() - 1)));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(26),
            Constraint::Length(20),
            Constraint::Length(20),
            Constraint::Length(24),
        ],
    )
    .header(Row::new(["Event", "Start", "Deadline", "Time"]))
    .row_highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
    .highlight_symbol("> ")
    .block(ui_block("Deadlines"));
    frame.render_stateful_widget(table, area, &mut state);
}

#[cfg(any())]
fn draw_projects(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let mut rows = Vec::new();
    for slug in list_events(root).unwrap_or_default() {
        if let Ok(paths) = EventPaths::open(root, &slug) {
            if let Ok(config) = read_config(&paths.config) {
                for team in config.teams {
                    rows.push(Row::new(vec![
                        Cell::from(config.event.clone()),
                        Cell::from(team.name),
                        Cell::from(team.repo),
                        Cell::from(team.seat.unwrap_or_else(|| "-".into())),
                    ]));
                }
            }
        }
    }
    let mut state = TableState::default();
    if !rows.is_empty() {
        state.select(Some(app.selected.min(rows.len() - 1)));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(22),
            Constraint::Length(24),
            Constraint::Length(44),
            Constraint::Length(10),
        ],
    )
    .header(Row::new(["Event", "Team", "Repository", "Seat"]))
    .row_highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
    .highlight_symbol("> ")
    .block(ui_block("Projects"));
    frame.render_stateful_widget(table, area, &mut state);
}

#[cfg(any())]
fn draw_settings(frame: &mut Frame<'_>, app: &AppState, _root: &Path, area: Rect) {
    let mut lines = vec![
        Line::from("Theme"),
        Line::from("  cyan"),
        Line::from("  green"),
        Line::from("  magenta"),
        Line::from(""),
        Line::from("Event rules"),
    ];
    if let Some(paths) = &app.event {
        if let Ok(config) = read_config(&paths.config) {
            lines[1] = Line::from(format!(
                "  cyan{}",
                if config.theme == "cyan" {
                    " (active)"
                } else {
                    ""
                }
            ));
            lines[2] = Line::from(format!(
                "  green{}",
                if config.theme == "green" {
                    " (active)"
                } else {
                    ""
                }
            ));
            lines[3] = Line::from(format!(
                "  magenta{}",
                if config.theme == "magenta" {
                    " (active)"
                } else {
                    ""
                }
            ));
            if config.rules.is_empty() {
                lines.push(Line::from("  No rules configured."));
            } else {
                for rule in config.rules {
                    lines.push(Line::from(format!("  • {rule}")));
                }
            }
        }
    } else {
        lines.push(Line::from("  Open or create an event to configure rules."));
    }
    lines.push(Line::from(""));
    lines.push(Line::from("Keys: t set theme  r add rule"));
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(ui_block("Settings"))
            .wrap(Wrap { trim: true }),
        area,
    );
}

#[cfg(any())]
fn draw_event(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let Some(paths) = &app.event else {
        frame.render_widget(
            Paragraph::new("No event selected").block(ui_block("Event")),
            area,
        );
        return;
    };
    let config = match read_config(&paths.config) {
        Ok(config) => config,
        Err(error) => {
            frame.render_widget(Paragraph::new(error).block(ui_block("Event")), area);
            return;
        }
    };
    let mentor = load_mentor(paths).unwrap_or_default();
    let rows: Vec<Row> = config
        .teams
        .iter()
        .map(|team| {
            let activity = stats(paths, team);
            let data = mentor
                .get(&team.id.to_string())
                .cloned()
                .unwrap_or_default();
            Row::new(vec![
                Cell::from(format!("{:02}", team.id)),
                Cell::from(team.name.clone()),
                Cell::from(team.seat.clone().unwrap_or_else(|| "-".into())),
                Cell::from(state(paths, team, &activity)),
                Cell::from(bar(goal_percent(&data))),
                Cell::from(activity.commits.to_string()),
                Cell::from(ago(activity.last)),
                Cell::from(activity.spark.clone()),
                Cell::from(flags(&activity)),
                Cell::from(if data.needs { "NEEDS" } else { "-" }),
            ])
        })
        .collect();
    let mut table_state = TableState::default();
    if !rows.is_empty() {
        table_state.select(Some(app.selected.min(rows.len() - 1)));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(3),
            Constraint::Length(18),
            Constraint::Length(8),
            Constraint::Length(12),
            Constraint::Length(18),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(13),
            Constraint::Length(12),
            Constraint::Length(8),
        ],
    )
    .header(
        Row::new([
            "#", "Team", "Seat", "State", "Goals", "Commits", "Last", "12h", "Flags", "Mentor",
        ])
        .style(Style::default().add_modifier(Modifier::BOLD)),
    )
    .row_highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
    .highlight_symbol("> ")
    .block(ui_block(format!(
        "{} — {} | r refresh, f fetch, p pull, k fork, K GitHub fork, m flag",
        config.event,
        countdown(&config)
    )));
    frame.render_stateful_widget(table, area, &mut table_state);
}

#[cfg(any())]
fn draw_team(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let Some(paths) = &app.event else {
        return;
    };
    let Ok(config) = read_config(&paths.config) else {
        return;
    };
    let Some(team_id) = app.team_id else {
        return;
    };
    let Ok(team) = team_by_id(&config, team_id) else {
        return;
    };
    let activity = stats(paths, team);
    let mentor = load_mentor(paths).unwrap_or_default();
    let data = mentor
        .get(&team.id.to_string())
        .cloned()
        .unwrap_or_default();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Percentage(38),
            Constraint::Min(6),
        ])
        .split(area);
    let intro = format!(
        "{} | {} | {} | {} commits | last {} | {}{}\nMembers: {}",
        team.name,
        team.repo,
        state(paths, team, &activity),
        activity.commits,
        ago(activity.last),
        bar(goal_percent(&data)),
        if data.needs { " | NEEDS MENTOR" } else { "" },
        team.members
            .iter()
            .map(|member| format!(
                "{} ({}c)",
                member.name,
                match_member(member, &activity.authors)
            ))
            .collect::<Vec<_>>()
            .join(", ")
    );
    frame.render_widget(
        Paragraph::new(intro)
            .block(ui_block(format!("Team #{:02}", team.id)))
            .wrap(Wrap { trim: true }),
        chunks[0],
    );
    let goal_items: Vec<ListItem> = data
        .goals
        .iter()
        .enumerate()
        .map(|(index, goal)| {
            let prefix = if goal.done { "[x]" } else { "[ ]" };
            let style = if index == app.goal_index {
                Style::default().bg(Color::DarkGray)
            } else {
                Style::default()
            };
            ListItem::new(format!("{prefix} {}", goal.t)).style(style)
        })
        .collect();
    frame.render_widget(
        List::new(goal_items).block(ui_block("Goals — g add, Space toggle")),
        chunks[1],
    );
    let reference = ref_name(paths, team);
    let log = if reference.is_empty() {
        "No commits yet.".into()
    } else {
        git(
            paths,
            team,
            &[
                "log",
                &reference,
                "-n",
                "8",
                "--date=format-local:%a %H:%M",
                "--format=%h  %ad  %an: %s",
            ],
        )
        .unwrap_or_else(|error| error)
    };
    let notes = data
        .notes
        .iter()
        .take(5)
        .map(|note| format!("{}  {}", note.ts, note.text))
        .collect::<Vec<_>>()
        .join("\n");
    frame.render_widget(
        Paragraph::new(Text::from(vec![
            Line::from(Span::styled(
                "Recent commits",
                Style::default().add_modifier(Modifier::BOLD),
            )),
            Line::from(log),
            Line::from(""),
            Line::from(Span::styled(
                "Mentor notes",
                Style::default().add_modifier(Modifier::BOLD),
            )),
            Line::from(if notes.is_empty() {
                "No notes yet.".into()
            } else {
                notes
            }),
        ]))
        .block(ui_block("Activity and notes — n add, m flag")),
        chunks[2],
    );
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> AppResult<Self> {
        enable_raw_mode().map_err(|e| format!("cannot enable terminal raw mode: {e}"))?;
        if let Err(error) = execute!(stdout(), EnterAlternateScreen) {
            let _ = disable_raw_mode();
            return Err(format!("cannot enter alternate screen: {error}"));
        }
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), LeaveAlternateScreen);
    }
}

fn current_selection(app: &AppState) -> AppResult<(EventPaths, Config, Team)> {
    let paths = app
        .event
        .as_ref()
        .ok_or_else(|| "no event selected".to_string())?
        .clone();
    let config = read_config(&paths.config)?;
    let team = team_by_id(&config, app.team_id.ok_or("no team selected")?)?.clone();
    Ok((paths, config, team))
}

fn open_event(app: &mut AppState, root: &Path, slug: &str) -> AppResult<()> {
    let paths = EventPaths::open(root, slug)?;
    let config = read_config(&paths.config)?;
    app.event = Some(paths);
    app.screen = UiScreen::Event;
    app.selected = 0;
    app.team_id = config.teams.first().map(|team| team.id);
    app.team_popup = false;
    app.status = format!("{} selected", config.event);
    Ok(())
}

fn open_event_picker(app: &mut AppState, root: &Path) -> AppResult<()> {
    let events = list_events(root)?;
    app.selected = app
        .event
        .as_ref()
        .and_then(|current| events.iter().position(|slug| slug == &current.slug))
        .unwrap_or(0);
    app.screen = UiScreen::Home;
    app.status = "Select an event".into();
    Ok(())
}

fn select_event(app: &mut AppState, root: &Path, slug: &str) -> AppResult<()> {
    let paths = EventPaths::open(root, slug)?;
    let config = read_config(&paths.config)?;
    fs::write(root.join(".active-event"), format!("{slug}\n"))
        .map_err(|error| format!("cannot select event {slug}: {error}"))?;
    app.event = Some(paths);
    app.team_id = config.teams.first().map(|team| team.id);
    app.screen = UiScreen::Dashboard;
    app.team_popup = false;
    app.selected = 0;
    app.goal_index = 0;
    app.status = format!("Current event: {}", config.event);
    Ok(())
}

fn enter_team(app: &mut AppState, id: u8) -> AppResult<()> {
    let paths = app
        .event
        .as_ref()
        .ok_or_else(|| "no event selected".to_string())?
        .clone();
    let config = read_config(&paths.config)?;
    team_by_id(&config, id)?;
    app.team_id = Some(id);
    app.goal_index = 0;
    app.team_popup = true;
    app.status = format!("Team #{id:02}");
    Ok(())
}

fn selected_team_id(app: &AppState, root: &Path) -> AppResult<u8> {
    match app.screen {
        UiScreen::Event => {
            let paths = app
                .event
                .as_ref()
                .ok_or_else(|| "no event selected".to_string())?;
            let config = read_config(&paths.config)?;
            config
                .teams
                .get(app.selected)
                .map(|team| team.id)
                .ok_or_else(|| "no team selected".into())
        }
        UiScreen::Team => app.team_id.ok_or_else(|| "no team selected".into()),
        UiScreen::Presence => {
            let paths = app.event.as_ref().ok_or("no event selected")?;
            presence_rows(app, paths)?.get(app.selected).map(|r| r.0).ok_or_else(|| "no member selected".into())
        }
        UiScreen::Members => member_leaderboard(app)?
            .into_iter()
            .filter(|member| matches_filter(&app.filter, &member_key(member)))
            .nth(app.selected)
            .map(|member| member.team_id)
            .ok_or_else(|| "no member selected".into()),
        UiScreen::Teams | UiScreen::Projects | UiScreen::Scores => {
            let paths = app
                .event
                .as_ref()
                .ok_or_else(|| "no event selected".to_string())?;
            visible_teams(app, paths)?
                .get(app.selected)
                .map(|team| team.id)
                .ok_or_else(|| "no team selected".into())
        }
        UiScreen::Queue => {
            let rows = queue_rows(root);
            rows.get(app.selected)
                .map(|row| row.id)
                .ok_or_else(|| "no mentor item selected".into())
        }
        UiScreen::Home
        | UiScreen::Dashboard
        | UiScreen::Deadlines
        | UiScreen::Settings => Err("select an event first".into()),
    }
}

fn apply_prompt(app: &mut AppState, root: &Path) -> AppResult<()> {
    let Some((kind, text)) = app.prompt.take() else {
        return Ok(());
    };
    if text.trim().is_empty() {
        return Ok(());
    }
    match kind {
        PromptKind::EditField(team_id, row) => {
            app.status = edit_team_field(app, team_id, row, &text)?;
        }
        PromptKind::NewTeam => {
            let id = new_team(app, &text)?;
            app.editor = Some((id, 0));
            app.status = format!("✓ team #{id:02} created · fill in the fields");
        }
        PromptKind::AddMember(team_id) => {
            app.status = add_member(app, team_id, &text)?;
        }
        PromptKind::DeleteTeam(team_id) => {
            app.status = if text.trim().eq_ignore_ascii_case("y") {
                delete_team(app, team_id)?
            } else {
                "Delete cancelled".into()
            };
        }
        PromptKind::RepoDelete(team_id) => {
            app.status = if text.trim().eq_ignore_ascii_case("y") {
                delete_team_repo(app, team_id)?
            } else {
                "Delete cancelled".into()
            };
        }
        PromptKind::RepoUrl(team_id) => {
            // Keep the prompt open on a bad URL so it can be fixed in place.
            if let Err(error) = start_repo_check(app, team_id, &text) {
                app.prompt = Some((kind, text));
                return Err(format!("✗ {}", error.trim_start_matches("✗ ")));
            }
        }
        PromptKind::Goal | PromptKind::Note => {
            let paths = app
                .event
                .as_ref()
                .ok_or_else(|| "no event selected".to_string())?;
            let id = app.team_id.ok_or_else(|| "no team selected".to_string())?;
            update_mentor(paths, id, |data| {
                match kind {
                    PromptKind::Goal => data.goals.push(Goal {
                        t: text.trim().to_string(),
                        done: false,
                    }),
                    PromptKind::Note => data.notes.insert(
                        0,
                        Note {
                            ts: Local::now().format("%a %H:%M").to_string(),
                            text: text.trim().to_string(),
                        },
                    ),
                    _ => unreachable!(),
                }
                Ok(())
            })?;
            app.status = match kind {
                PromptKind::Goal => "Goal added".into(),
                PromptKind::Note => "Note added".into(),
                _ => "Updated".into(),
            };
        }
        PromptKind::EventName => {
            app.event_draft_name = text.trim().to_string();
            app.prompt = Some((PromptKind::EventStart, String::new()));
            app.status = "Enter start time: YYYY-MM-DD HH:MM".into();
        }
        PromptKind::EventStart => {
            app.event_draft_start = text.trim().to_string();
            app.prompt = Some((PromptKind::EventDeadline, String::new()));
            app.status = "Enter deadline: YYYY-MM-DD HH:MM".into();
        }
        PromptKind::EventDeadline => {
            app.event_draft_deadline = text.trim().to_string();
            let mut slug = slugify(&app.event_draft_name);
            if slug.is_empty() {
                slug = format!(
                    "event-{}",
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs()
                );
            }
            create_event(
                root,
                &slug,
                &app.event_draft_name,
                &app.event_draft_start,
                &app.event_draft_deadline,
            )?;
            open_event(app, root, &slug)?;
            app.screen = UiScreen::Dashboard;
            app.status = format!("Event created: {}", app.event_draft_name);
        }
        PromptKind::Rule => {
            let paths = app
                .event
                .as_ref()
                .ok_or_else(|| "no event selected".to_string())?;
            let mut config = read_config(&paths.config)?;
            config.rules.push(text.trim().to_string());
            write_config(&paths.config, &config)?;
            app.status = "Event rule added".into();
        }
        PromptKind::Score => {
            let paths = app
                .event
                .as_ref()
                .ok_or_else(|| "no event selected".to_string())?;
            let id = selected_team_id(app, root)?;
            let nums: Vec<u8> = text
                .split_whitespace()
                .map(|s| s.parse::<u8>().map_err(|_| format!("'{s}' is not a number")))
                .collect::<Result<_, _>>()?;
            let mut judging = judging::Judging::load(&paths.config)?;
            let day_idx = app.score_day.min(1);
            judging.set_day(id, day_idx, &nums)?;
            judging.save(&paths.config)?;
            let tot = judging.total(id, day_idx).unwrap_or(0);
            app.status = format!("Team #{id:02} Day {}: {tot}/{}", day_idx + 1, judging.day_max(day_idx));
        }
        PromptKind::OptionValue => {
            let paths = app
                .event
                .as_ref()
                .ok_or_else(|| "no event selected".to_string())?;
            let mut judging = judging::Judging::load(&paths.config)?;
            let idx = app.settings_index;
            judging.set_field(idx, text.trim())?;
            judging.save(&paths.config)?;
            app.status = format!("Setting '{}' updated", judging::field_label(idx));
        }
    }
    Ok(())
}

fn do_team_action(app: &mut AppState, command: &str, github: bool) -> AppResult<()> {
    let (paths, _config, team) = current_selection(app)?;
    let message = match command {
        "fetch" => fetch_only(&paths, &team).map(|_| "refs fetched".to_string()),
        "pull" => sync_team(&paths, &team).map(|_| "checkout synced".to_string()),
        "fork" => fork_team(&paths, &team, github),
        _ => unreachable!(),
    }?;
    app.status = message;
    Ok(())
}

fn do_event_action(app: &mut AppState, root: &Path, command: &str, github: bool) -> AppResult<()> {
    let paths = app
        .event
        .as_ref()
        .ok_or_else(|| "no event selected".to_string())?
        .clone();
    let config = read_config(&paths.config)?;
    if command == "fetch_all" {
        let mut failed = 0usize;
        for team in &config.teams {
            if let Err(error) = fetch_only(&paths, team) {
                failed += 1;
                eprintln!("#{:02} {}: {error}", team.id, team.name);
            }
        }
        app.status = if failed == 0 {
            "All repository refs fetched".into()
        } else {
            format!("{failed} fetches failed")
        };
        return Ok(());
    }
    let id = selected_team_id(app, root)?;
    let team = team_by_id(&config, id)?;
    let message = match command {
        "fetch" => fetch_only(&paths, team).map(|_| "refs fetched".to_string()),
        "pull" => sync_team(&paths, team).map(|_| "checkout synced".to_string()),
        "fork" => fork_team(&paths, team, github),
        _ => unreachable!(),
    }?;
    app.status = format!("#{id:02} {message}");
    Ok(())
}

fn toggle_flag(paths: &EventPaths, id: u8) -> AppResult<bool> {
    Ok(update_mentor(paths, id, |data| {
        data.needs = !data.needs;
        Ok(())
    })?
    .needs)
}

fn table_item_count(app: &AppState, root: &Path) -> AppResult<usize> {
    match app.screen {
        UiScreen::Home => Ok(list_events(root)?.len()),
        UiScreen::Event => {
            let Some(paths) = &app.event else {
                return Ok(0);
            };
            Ok(read_config(&paths.config)?.teams.len())
        }
        UiScreen::Queue => Ok(current_event_queue(app, root).len()),
        UiScreen::Members => Ok(member_leaderboard(app)?
            .iter()
            .filter(|member| matches_filter(&app.filter, &member_key(member)))
            .count()),
        UiScreen::Teams | UiScreen::Deadlines | UiScreen::Projects | UiScreen::Scores => {
            let Some(paths) = &app.event else {
                return Ok(0);
            };
            Ok(match app.screen {
                UiScreen::Deadlines => {
                    let start = read_config(&paths.config)?.start;
                    agenda::EventChecklist::load(&paths.config)
                        .items
                        .iter()
                        .filter(|item| matches_filter(&app.filter, &checklist_key(item, &start)))
                        .count()
                }
                _ => visible_teams(app, paths)?.len(),
            })
        }
        UiScreen::Presence => match &app.event {
            Some(paths) => Ok(presence_rows(app, paths)?.len()),
            None => Ok(0),
        },
        UiScreen::Dashboard | UiScreen::Team | UiScreen::Settings => Ok(0),
    }
}

fn move_selection(app: &mut AppState, root: &Path, down: bool) -> AppResult<()> {
    let count = table_item_count(app, root)?;
    app.selected = if count == 0 {
        0
    } else if down {
        app.selected.saturating_add(1).min(count - 1)
    } else {
        app.selected.min(count - 1).saturating_sub(1)
    };
    Ok(())
}

fn start_score_prompt(app: &mut AppState, id: u8) -> AppResult<()> {
    let paths = app.event.as_ref().ok_or("no event selected")?;
    let judging = judging::Judging::load(&paths.config)?;
    let day_idx = app.score_day.min(1);
    let current = judging
        .score(id, day_idx)
        .map(|s| {
            judging::day_criteria(day_idx)
                .iter()
                .map(|&i| s.values.get(i).copied().unwrap_or(0).to_string())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    app.prompt = Some((PromptKind::Score, current));
    app.status = format!(
        "Team #{id:02} Day {}: enter {}",
        day_idx + 1,
        judging.criteria_names(day_idx)
    );
    Ok(())
}

fn handle_key(app: &mut AppState, root: &Path, key: KeyEvent) -> AppResult<()> {
    if let Some((PromptKind::RepoUrl(team_id), text)) = &app.prompt {
        let (team_id, ctrl) = (*team_id, key.modifiers.contains(KeyModifiers::CONTROL));
        match key.code {
            KeyCode::Char('l') if ctrl => {
                app.prompt = None;
                app.status = toggle_repo_lock(app, team_id)?;
                return Ok(());
            }
            KeyCode::Char('d') if ctrl => {
                if text.trim().is_empty() {
                    return Err(format!("✗ #{team_id:02} has no repo to delete"));
                }
                app.prompt = Some((PromptKind::RepoDelete(team_id), String::new()));
                return Ok(());
            }
            _ => {}
        }
    }
    if app.prompt.is_none() {
        app.prompt_cursor = None;
    }
    if let Some((kind, mut text)) = app.prompt.take() {
        let mut cursor = app.prompt_cursor.filter(|&at| text.is_char_boundary(at)).unwrap_or(text.len());
        let prev = text[..cursor].chars().next_back().map_or(cursor, |ch| cursor - ch.len_utf8());
        let next = text[cursor..].chars().next().map_or(cursor, |ch| cursor + ch.len_utf8());
        match key.code {
            KeyCode::Esc => return Ok(()),
            KeyCode::Enter => {
                app.prompt = Some((kind, text));
                apply_prompt(app, root)?;
                return Ok(());
            }
            KeyCode::Left => cursor = prev,
            KeyCode::Right => cursor = next,
            KeyCode::Home => cursor = 0,
            KeyCode::End => cursor = text.len(),
            KeyCode::Backspace => {
                text.replace_range(prev..cursor, "");
                cursor = prev;
            }
            KeyCode::Delete => text.replace_range(cursor..next, ""),
            KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                text.insert(cursor, ch);
                cursor += ch.len_utf8();
            }
            _ => {}
        }
        app.prompt_cursor = Some(cursor);
        app.prompt = Some((kind, text));
        return Ok(());
    }
    if let Some((team_id, row)) = app.editor {
        let rows = {
            let paths = app.event.as_ref().ok_or("no event selected")?;
            editor_rows(team_by_id(&read_config(&paths.config)?, team_id)?).len()
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.editor = None;
                app.status = "Editor closed".into();
            }
            KeyCode::Up | KeyCode::Char('k') => app.editor = Some((team_id, row.saturating_sub(1))),
            KeyCode::Down | KeyCode::Char('j') => app.editor = Some((team_id, (row + 1).min(rows - 1))),
            KeyCode::Enter | KeyCode::Char('e') if row == EDIT_REPO_ROW => {
                if app.busy.is_some() {
                    return Err("wait for the current repository check to finish".into());
                }
                let paths = app.event.as_ref().ok_or("no event selected")?;
                let current = team_by_id(&read_config(&paths.config)?, team_id)?.repo.clone();
                app.prompt = Some((PromptKind::RepoUrl(team_id), current));
            }
            KeyCode::Enter | KeyCode::Char('e') => {
                let paths = app.event.as_ref().ok_or("no event selected")?;
                let config = read_config(&paths.config)?;
                let value = editor_rows(team_by_id(&config, team_id)?).swap_remove(row).1;
                app.prompt = Some((PromptKind::EditField(team_id, row), value));
            }
            KeyCode::Char('a') => app.prompt = Some((PromptKind::AddMember(team_id), String::new())),
            KeyCode::Char('d') | KeyCode::Delete => {
                app.status = clear_team_field(app, team_id, row)?;
                app.editor = Some((team_id, row.min(rows.saturating_sub(2))));
            }
            _ => {}
        }
        return Ok(());
    }
    if app.help {
        match key.code {
            KeyCode::Esc | KeyCode::Char('?') => app.help = false,
            KeyCode::Char('q') => app.quit = true,
            _ => {}
        }
        return Ok(());
    }
    if key.code == KeyCode::F(5)
        || (key.code == KeyCode::Char('r') && key.modifiers.contains(KeyModifiers::CONTROL))
    {
        return start_refresh(app, None);
    }
    if app.team_popup {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => {
                app.team_popup = false;
                app.status = "Team dashboard closed".into();
            }
            KeyCode::Char('q') => app.quit = true,
            KeyCode::Char('?') => app.help = true,
            KeyCode::Up => app.goal_index = app.goal_index.saturating_sub(1),
            KeyCode::Down => app.goal_index = app.goal_index.saturating_add(1),
            KeyCode::Char(' ') => {
                let paths = app.event.as_ref().ok_or("no event selected")?;
                let id = app.team_id.ok_or("no team selected")?;
                update_mentor(paths, id, |data| {
                    let Some(goal) = data.goals.get_mut(app.goal_index) else {
                        return Err("select a goal first".into());
                    };
                    goal.done = !goal.done;
                    Ok(())
                })?;
                app.status = "Goal updated".into();
            }
            KeyCode::Char('g') => {
                app.prompt = Some((PromptKind::Goal, String::new()));
            }
            KeyCode::Char('n') => {
                app.prompt = Some((PromptKind::Note, String::new()));
            }
            KeyCode::Char('m') => {
                let id = app.team_id.ok_or("no team selected")?;
                let paths = app.event.as_ref().ok_or("no event selected")?;
                let needed = toggle_flag(paths, id)?;
                app.status = format!("needs mentor = {needed}");
            }
            KeyCode::Char('f') => do_team_action(app, "fetch", false)?,
            KeyCode::Char('u') => do_team_action(app, "pull", false)?,
            KeyCode::Char('k') => do_team_action(app, "fork", false)?,
            KeyCode::Char('r') => {
                let id = app.team_id.ok_or("no team selected")?;
                start_refresh(app, Some(id))?;
            }
            KeyCode::Char('R') => start_refresh(app, None)?,
            KeyCode::Char('e') => app.editor = app.team_id.map(|id| (id, 0)),
            KeyCode::Char('M') => {
                let id = app.team_id.ok_or("no team selected")?;
                app.prompt = Some((PromptKind::AddMember(id), String::new()));
            }
            KeyCode::Char('o') => {
                let id = app.team_id.ok_or("no team selected")?;
                app.status = open_repo(app, id)?;
            }
            KeyCode::Char('p' | 'P') => {
                let id = app.team_id.ok_or("no team selected")?;
                let paths = app.event.as_ref().ok_or("no event selected")?;
                match launch_presentation(&paths.config, id) {
                    Ok(msg) => app.status = msg,
                    Err(e) => app.status = e,
                }
            }
            KeyCode::Char('s' | 'L') => {
                let id = app.team_id.ok_or("no team selected")?;
                start_score_prompt(app, id)?;
            }
            _ => {}
        }
        return Ok(());
    }
    if app.filter_typing {
        match key.code {
            KeyCode::Esc => {
                app.filter.clear();
                app.filter_typing = false;
                app.status = "Filter cleared".into();
            }
            KeyCode::Enter => {
                app.filter_typing = false;
                app.status = if app.filter.is_empty() {
                    "Filter cleared".into()
                } else {
                    format!("Filter: {}  (/ edit, Esc clear)", app.filter)
                };
            }
            KeyCode::Backspace => {
                app.filter.pop();
                app.selected = 0;
            }
            KeyCode::Up => move_selection(app, root, false)?,
            KeyCode::Down => move_selection(app, root, true)?,
            KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.filter.push(ch);
                app.selected = 0;
            }
            _ => {}
        }
        return Ok(());
    }
    if app.screen == UiScreen::Presence && presence_key(app, key)? {
        return Ok(());
    }
    // Plain `r` refreshes the selected team (or everything where nothing is selected);
    // on Settings it adds a rule. `R` always refreshes everything.
    if key.code == KeyCode::Char('r') && key.modifiers.is_empty() && app.screen != UiScreen::Settings {
        let only = match app.screen {
            UiScreen::Team => app.team_id,
            UiScreen::Teams | UiScreen::Projects | UiScreen::Scores | UiScreen::Members => {
                Some(selected_team_id(app, root)?)
            }
            _ => None,
        };
        return start_refresh(app, only);
    }
    if key.code == KeyCode::Char('R') {
        return start_refresh(app, None);
    }
    if filterable(app.screen) && key.code == KeyCode::Char('/') {
        app.filter_typing = true;
        app.status = "Type to filter · Enter keep · Esc clear".into();
        return Ok(());
    }
    if filterable(app.screen) && !app.filter.is_empty() && key.code == KeyCode::Esc {
        app.filter.clear();
        app.selected = 0;
        app.status = "Filter cleared".into();
        return Ok(());
    }
    if matches!(
        key.code,
        KeyCode::Tab
            | KeyCode::BackTab
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::Char('h')
            | KeyCode::Char('l')
    ) {
        let screens = [
            UiScreen::Dashboard,
            UiScreen::Members,
            UiScreen::Teams,
            UiScreen::Scores,
            UiScreen::Deadlines,
            UiScreen::Projects,
            UiScreen::Settings,
            UiScreen::Presence,
        ];
        let current = match app.screen {
            UiScreen::Home | UiScreen::Dashboard => 0,
            UiScreen::Members => 1,
            UiScreen::Teams | UiScreen::Event | UiScreen::Team => 2,
            UiScreen::Scores => 3,
            UiScreen::Deadlines => 4,
            UiScreen::Projects => 5,
            UiScreen::Settings => 6,
            UiScreen::Presence => 7,
            UiScreen::Queue => 0,
        };
        let previous = matches!(key.code, KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h'));
        let next = if previous {
            (current + screens.len() - 1) % screens.len()
        } else {
            (current + 1) % screens.len()
        };
        app.screen = screens[next];
        app.selected = 0;
        app.filter.clear();
        app.status = format!("{} tab", next + 1);
        return Ok(());
    }
    if let KeyCode::Char(number @ '1'..='8') = key.code {
        app.screen = match number {
            '1' => UiScreen::Dashboard,
            '2' => UiScreen::Members,
            '3' => UiScreen::Teams,
            '4' => UiScreen::Scores,
            '5' => UiScreen::Deadlines,
            '6' => UiScreen::Projects,
            '7' => UiScreen::Settings,
            _ => UiScreen::Presence,
        };
        app.selected = 0;
        app.filter.clear();
        app.status = format!("{} tab", number);
        return Ok(());
    }
    if key.code == KeyCode::Char('t') {
        cycle_theme(app)?;
        return Ok(());
    }
    if key.code == KeyCode::Char('x') {
        let paths = app.event.as_ref().ok_or("no event selected")?;
        let path = report::generate_text_report(&paths.config)?;
        app.status = format!("Report saved: {}", path.display());
        return Ok(());
    }
    match (app.screen, key.code) {
        (_, KeyCode::Char('q')) => app.quit = true,
        (_, KeyCode::Char('?')) => app.help = true,
        (
            UiScreen::Dashboard
            | UiScreen::Home
            | UiScreen::Queue
            | UiScreen::Event
            | UiScreen::Members
            | UiScreen::Teams
            | UiScreen::Deadlines
            | UiScreen::Projects
            | UiScreen::Settings,
            KeyCode::Char('g'),
        ) => {
            let count = table_item_count(app, root)?;
            app.selected = 0;
            if app.screen == UiScreen::Team {
                app.goal_index = 0;
            }
            if count == 0 {
                app.selected = 0;
            }
        }
        (_, KeyCode::Char('G')) => {
            let count = table_item_count(app, root)?;
            app.selected = count.saturating_sub(1);
        }
        (UiScreen::Home | UiScreen::Dashboard, KeyCode::Char('c')) => {
            app.prompt = Some((PromptKind::EventName, String::new()));
            app.status = "Create event — enter a name".into();
        }
        (UiScreen::Home | UiScreen::Dashboard, KeyCode::Char('m')) => {
            app.screen = UiScreen::Queue;
            app.selected = 0;
        }
        (UiScreen::Dashboard, KeyCode::Char('e')) => {
            open_event_picker(app, root)?;
        }
        (UiScreen::Home, KeyCode::Down) => {
            move_selection(app, root, true)?;
        }
        (UiScreen::Home, KeyCode::Up) => {
            move_selection(app, root, false)?;
        }
        (UiScreen::Home | UiScreen::Queue, KeyCode::Char('j')) => {
            move_selection(app, root, true)?;
        }
        (UiScreen::Home | UiScreen::Queue, KeyCode::Char('k')) => {
            move_selection(app, root, false)?;
        }
        (UiScreen::Home, KeyCode::Esc | KeyCode::Backspace) => {
            app.screen = UiScreen::Dashboard;
            app.selected = 0;
        }
        (UiScreen::Home, KeyCode::Enter) => {
            let events = list_events(root)?;
            if !events.is_empty() {
                app.selected = app.selected.min(events.len() - 1);
            }
            if let Some(slug) = events.get(app.selected) {
                select_event(app, root, slug)?;
            }
        }
        (UiScreen::Dashboard, KeyCode::Down)
        | (UiScreen::Dashboard, KeyCode::Up) => {
            open_event_picker(app, root)?;
        }
        (UiScreen::Dashboard, KeyCode::Enter) => {
            let slug = app
                .event
                .as_ref()
                .map(|paths| paths.slug.clone())
                .ok_or("no event selected")?;
            open_event(app, root, &slug)?;
        }
        (UiScreen::Queue, KeyCode::Esc | KeyCode::Backspace) => {
            app.screen = UiScreen::Home;
            app.selected = 0;
        }
        (UiScreen::Queue, KeyCode::Down) => {
            move_selection(app, root, true)?;
        }
        (UiScreen::Queue, KeyCode::Up) => {
            move_selection(app, root, false)?;
        }
        (UiScreen::Queue, KeyCode::Enter) => {
            let rows = current_event_queue(app, root);
            if !rows.is_empty() {
                app.selected = app.selected.min(rows.len() - 1);
            }
            if let Some(row) = rows.get(app.selected) {
                open_event(app, root, &row.slug)?;
                enter_team(app, row.id)?;
            }
        }
        (UiScreen::Event, KeyCode::Esc | KeyCode::Backspace) => {
            app.screen = UiScreen::Dashboard;
            app.selected = 0;
        }
        (UiScreen::Event, KeyCode::Down | KeyCode::Char('j')) => {
            move_selection(app, root, true)?;
        }
        (UiScreen::Event, KeyCode::Up) => {
            move_selection(app, root, false)?;
        }
        (UiScreen::Event, KeyCode::Enter) => {
            let count = table_item_count(app, root)?;
            if count > 0 {
                app.selected = app.selected.min(count - 1);
            }
            let id = selected_team_id(app, root)?;
            enter_team(app, id)?;
        }
        (UiScreen::Event, KeyCode::Char('f')) => do_event_action(app, root, "fetch", false)?,
        (UiScreen::Event, KeyCode::Char('p')) => do_event_action(app, root, "pull", false)?,
        (UiScreen::Event, KeyCode::Char('k')) => do_event_action(app, root, "fork", false)?,
        (UiScreen::Event, KeyCode::Char('m')) => {
            let id = selected_team_id(app, root)?;
            let paths = app.event.as_ref().unwrap();
            let needed = toggle_flag(paths, id)?;
            app.status = format!("#{id:02} needs mentor = {needed}");
        }
        (UiScreen::Team, KeyCode::Esc | KeyCode::Backspace) => {
            app.screen = UiScreen::Event;
            app.selected = 0;
        }
        (UiScreen::Team, KeyCode::Down) => {
            app.goal_index = app.goal_index.saturating_add(1);
        }
        (UiScreen::Team, KeyCode::Up) => {
            app.goal_index = app.goal_index.saturating_sub(1);
        }
        (UiScreen::Team, KeyCode::Char(' ')) => {
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let id = app.team_id.ok_or("no team selected")?;
            update_mentor(paths, id, |data| {
                let Some(goal) = data.goals.get_mut(app.goal_index) else {
                    return Err("select a goal first".into());
                };
                goal.done = !goal.done;
                Ok(())
            })?;
            app.status = "Goal updated".into();
        }
        (UiScreen::Team, KeyCode::Char('g')) => {
            app.prompt = Some((PromptKind::Goal, String::new()));
        }
        (UiScreen::Team, KeyCode::Char('n')) => {
            app.prompt = Some((PromptKind::Note, String::new()));
        }
        (UiScreen::Team, KeyCode::Char('m')) => {
            let id = app.team_id.ok_or("no team selected")?;
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let needed = toggle_flag(paths, id)?;
            app.status = format!("needs mentor = {needed}");
        }
        (UiScreen::Team, KeyCode::Char('f')) => do_team_action(app, "fetch", false)?,
        (UiScreen::Team, KeyCode::Char('u')) => do_team_action(app, "pull", false)?,
        (UiScreen::Team, KeyCode::Char('s')) => {
            let id = app.team_id.ok_or("no team selected")?;
            start_score_prompt(app, id)?;
        }
        (UiScreen::Team, KeyCode::Char('p' | 'P')) => {
            let id = app.team_id.ok_or("no team selected")?;
            let paths = app.event.as_ref().ok_or("no event selected")?;
            app.status = launch_presentation(&paths.config, id).unwrap_or_else(|e| e);
        }
        (UiScreen::Team, KeyCode::Char('k')) => do_team_action(app, "fork", false)?,
        (
            UiScreen::Members | UiScreen::Teams | UiScreen::Projects | UiScreen::Scores,
            KeyCode::Enter,
        ) => {
            let id = selected_team_id(app, root)?;
            enter_team(app, id)?;
        }
        (
            UiScreen::Members | UiScreen::Teams | UiScreen::Deadlines | UiScreen::Projects | UiScreen::Scores,
            KeyCode::Down,
        ) => move_selection(app, root, true)?,
        (
            UiScreen::Members | UiScreen::Teams | UiScreen::Deadlines | UiScreen::Projects | UiScreen::Scores,
            KeyCode::Up,
        ) => move_selection(app, root, false)?,
        (
            UiScreen::Members | UiScreen::Teams | UiScreen::Deadlines | UiScreen::Projects | UiScreen::Scores,
            KeyCode::Char('j'),
        ) => move_selection(app, root, true)?,
        (
            UiScreen::Members | UiScreen::Teams | UiScreen::Deadlines | UiScreen::Projects | UiScreen::Scores,
            KeyCode::Char('k'),
        ) => move_selection(app, root, false)?,
        (UiScreen::Teams | UiScreen::Scores, KeyCode::Char('P')) => {
            let id = selected_team_id(app, root)?;
            let paths = app.event.as_ref().ok_or("no event selected")?;
            match launch_presentation(&paths.config, id) {
                Ok(msg) => app.status = msg,
                Err(e) => app.status = e,
            }
        }
        (UiScreen::Scores, KeyCode::Char('d')) => {
            app.score_day = if app.score_day == 0 { 1 } else { 0 };
            app.score_col = judging::day_criteria(app.score_day)[0];
            app.status = format!("Switched to Day {}", app.score_day + 1);
        }
        (UiScreen::Scores, KeyCode::Char('c')) => {
            let crit = judging::day_criteria(app.score_day.min(1));
            let pos = crit.iter().position(|&i| i == app.score_col).map_or(0, |p| (p + 1) % crit.len());
            app.score_col = crit[pos];
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let judging = judging::Judging::load(&paths.config)?;
            let name = judging.rubric.get(app.score_col).map_or("?", |c| c.name.as_str());
            app.status = format!("Editing {name} · + / - to change points");
        }
        (UiScreen::Scores, KeyCode::Char(ch @ ('+' | '=' | '-'))) => {
            let id = selected_team_id(app, root)?;
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let mut judging = judging::Judging::load(&paths.config)?;
            let day_idx = app.score_day.min(1);
            if !judging::day_criteria(day_idx).contains(&app.score_col) {
                app.score_col = judging::day_criteria(day_idx)[0];
            }
            let value = judging.adjust(id, day_idx, app.score_col, if ch == '-' { -1 } else { 1 })?;
            judging.save(&paths.config)?;
            let name = judging.rubric.get(app.score_col).map_or("?", |c| c.name.as_str());
            app.status = format!(
                "Team #{id:02} Day {} {name} = {value} · day total {}/{}",
                day_idx + 1,
                judging.total(id, day_idx).unwrap_or(0),
                judging.day_max(day_idx)
            );
        }
        (
            UiScreen::Teams | UiScreen::Projects | UiScreen::Members | UiScreen::Scores | UiScreen::Team,
            KeyCode::Char('o'),
        ) => {
            let id = selected_team_id(app, root)?;
            app.status = open_repo(app, id)?;
        }
        (UiScreen::Projects, KeyCode::Char('b')) => start_backup_all(app)?,
        (UiScreen::Projects | UiScreen::Teams, KeyCode::Char('a')) => {
            if app.busy.is_some() {
                return Err("wait for the current repository check to finish".into());
            }
            let id = selected_team_id(app, root)?;
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let current = team_by_id(&read_config(&paths.config)?, id)?.repo.clone();
            app.prompt = Some((PromptKind::RepoUrl(id), current));
        }
        (UiScreen::Teams | UiScreen::Team, KeyCode::Char('M')) => {
            let id = selected_team_id(app, root)?;
            app.prompt = Some((PromptKind::AddMember(id), String::new()));
        }
        (UiScreen::Teams | UiScreen::Team, KeyCode::Char('e')) => {
            app.editor = Some((selected_team_id(app, root)?, 0));
        }
        (UiScreen::Teams, KeyCode::Char('n')) => app.prompt = Some((PromptKind::NewTeam, String::new())),
        (UiScreen::Teams, KeyCode::Char('D')) => {
            let id = selected_team_id(app, root)?;
            app.prompt = Some((PromptKind::DeleteTeam(id), String::new()));
        }
        (UiScreen::Scores, KeyCode::Char('e')) => {
            let id = selected_team_id(app, root)?;
            start_score_prompt(app, id)?;
        }
        (UiScreen::Deadlines, KeyCode::Char(' ')) => {
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let start = read_config(&paths.config)?.start;
            let mut checklist = agenda::EventChecklist::load(&paths.config);
            let index = checklist
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| matches_filter(&app.filter, &checklist_key(item, &start)))
                .nth(app.selected)
                .map(|(index, _)| index)
                .ok_or("no checklist item selected")?;
            let done = checklist.toggle(index, &paths.config)?;
            let title = &checklist.items[index].title;
            app.status = format!("{} {title}", if done { "[x] done:" } else { "[ ] reopened:" });
        }
        (UiScreen::Scores, KeyCode::Char('L')) => {
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let mut judging = judging::Judging::load(&paths.config)?;
            let day_idx = app.score_day.min(1);
            let cur_lock = judging.locked_count(day_idx) > 0;
            for ds in judging.scores.values_mut() {
                ds[day_idx].locked = !cur_lock;
            }
            judging.save(&paths.config)?;
            app.status = if !cur_lock {
                format!("Day {} scores locked", day_idx + 1)
            } else {
                format!("Day {} scores unlocked", day_idx + 1)
            };
        }
        (UiScreen::Settings, KeyCode::Down | KeyCode::Char('j')) => {
            app.settings_index = (app.settings_index + 1) % judging::field_count();
        }
        (UiScreen::Settings, KeyCode::Up | KeyCode::Char('k')) => {
            app.settings_index = (app.settings_index + judging::field_count() - 1) % judging::field_count();
        }
        (UiScreen::Settings, KeyCode::Char('t')) => cycle_theme_by(app, 1)?,
        (UiScreen::Settings, KeyCode::Enter) => save_theme_choice(app)?,
        (UiScreen::Settings, KeyCode::Char('b')) => cycle_theme_border(app)?,
        (UiScreen::Settings, KeyCode::Char('a')) => cycle_theme_accent(app)?,
        (UiScreen::Settings, KeyCode::Char(' ')) => {
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let mut judging = judging::Judging::load(&paths.config)?;
            let idx = app.settings_index;
            if judging::is_bool_field(idx) {
                judging.toggle(idx)?;
                judging.save(&paths.config)?;
                app.status = format!("Toggled option '{}'", judging::field_label(idx));
            } else {
                app.prompt = Some((PromptKind::OptionValue, judging.field_value(idx)));
                app.status = format!("Edit {}", judging::field_label(idx));
            }
        }
        (UiScreen::Settings, KeyCode::Char('o')) => {
            let paths = app.event.as_ref().ok_or("no event selected")?;
            let judging = judging::Judging::load(&paths.config)?;
            let idx = app.settings_index;
            app.prompt = Some((PromptKind::OptionValue, judging.field_value(idx)));
            app.status = format!("Edit {}", judging::field_label(idx));
        }
        (UiScreen::Settings, KeyCode::Char('r')) => {
            if app.event.is_none() {
                if let Ok(slug) = pick_event(root, None) {
                    open_event(app, root, &slug)?;
                    app.screen = UiScreen::Settings;
                } else {
                    app.status = "Create or open an event before adding rules".into();
                }
            }
            if app.event.is_some() {
                app.prompt = Some((PromptKind::Rule, String::new()));
            }
        }
        _ => {}
    }
    Ok(())
}

fn theme_config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("hackmgr").join("theme.toml")
}

fn write_theme_file(path: &Path, file: &ThemeFile) -> AppResult<()> {
    let directory = path
        .parent()
        .ok_or_else(|| "theme file has no parent directory".to_string())?;
    fs::create_dir_all(directory).map_err(|error| {
        format!(
            "cannot create theme config directory {}: {error}",
            directory.display()
        )
    })?;
    let content = toml::to_string_pretty(file)
        .map_err(|error| format!("cannot encode theme.toml: {error}"))?;
    fs::write(path, content).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn read_theme_file(path: &Path) -> AppResult<(Theme, ThemeFile)> {
    let content = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Theme::from_toml(&content)
}

fn save_theme_choice(app: &mut AppState) -> AppResult<()> {
    if std::env::var_os("NO_COLOR").is_some() {
        app.status = "NO_COLOR is set; theme persistence is disabled".into();
        return Ok(());
    }
    app.theme_file.theme.name = app.theme.name.clone();
    app.theme_file.theme.border = match app.theme.border_type {
        ratatui::widgets::BorderType::Rounded => BorderStyle::Rounded,
        ratatui::widgets::BorderType::Plain => BorderStyle::Plain,
        ratatui::widgets::BorderType::Double => BorderStyle::Double,
        _ => BorderStyle::Plain,
    };
    write_theme_file(&app.theme_path, &app.theme_file)?;
    app.theme_error = None;
    app.status = format!("Theme saved: {}", app.theme.name);
    Ok(())
}

fn cycle_theme(app: &mut AppState) -> AppResult<()> {
    cycle_theme_by(app, 1)
}

fn cycle_theme_by(app: &mut AppState, direction: i32) -> AppResult<()> {
    if std::env::var_os("NO_COLOR").is_some() {
        app.status = "NO_COLOR is set; monochrome theme remains active".into();
        return Ok(());
    }
    let current = Theme::NAMES
        .iter()
        .position(|name| *name == app.theme.name)
        .unwrap_or(0) as i32;
    let next = (current + direction).rem_euclid(Theme::NAMES.len() as i32) as usize;
    app.theme_file.theme.name = Theme::NAMES[next].into();
    app.theme = Theme::from_file(&app.theme_file)?;
    save_theme_choice(app)
}

fn cycle_theme_accent(app: &mut AppState) -> AppResult<()> {
    if std::env::var_os("NO_COLOR").is_some() {
        app.status = "NO_COLOR is set; monochrome theme remains active".into();
        return Ok(());
    }
    let current = app
        .theme_file
        .theme
        .accent
        .as_deref()
        .unwrap_or_default();
    let index = Theme::ACCENTS
        .iter()
        .position(|accent| *accent == current)
        .unwrap_or(0);
    let next = Theme::ACCENTS[(index + 1) % Theme::ACCENTS.len()];
    app.theme_file.theme.accent = if next.is_empty() {
        None
    } else {
        Some(next.into())
    };
    app.theme_file.colors.accent = None;
    app.theme = Theme::from_file(&app.theme_file)?;
    save_theme_choice(app)
}

fn cycle_theme_border(app: &mut AppState) -> AppResult<()> {
    if std::env::var_os("NO_COLOR").is_some() {
        app.status = "NO_COLOR is set; monochrome theme remains active".into();
        return Ok(());
    }
    app.theme_file.theme.border = match app.theme_file.theme.border {
        BorderStyle::Rounded => BorderStyle::Plain,
        BorderStyle::Plain => BorderStyle::Double,
        BorderStyle::Double => BorderStyle::Rounded,
    };
    app.theme.border_type = app.theme_file.theme.border.into();
    save_theme_choice(app)
}

const DB_POLL: Duration = Duration::from_secs(20);
const BACKUP_EVERY: Duration = Duration::from_secs(10 * 60);

/// Folder holding the event's data files, and the files worth backing up.
fn event_data_files(paths: &EventPaths) -> (PathBuf, Vec<PathBuf>) {
    let dir = paths.config.parent().unwrap_or(Path::new(".")).to_path_buf();
    let files = vec![
        paths.config.clone(),
        paths.mentor.clone(),
        dir.join("judging.json"),
        dir.join("checklist.json"),
        dir.join("backups").join(REGISTRATIONS_MIRROR),
    ];
    (dir, files)
}

/// Local copy of the last registrations reply, so the data survives without the database.
const REGISTRATIONS_MIRROR: &str = "registrations-latest.json";

fn backup_event(paths: &EventPaths) -> AppResult<Option<PathBuf>> {
    let (dir, files) = event_data_files(paths);
    backup::snapshot(&dir, &files)
}

fn save_registrations_mirror(paths: &EventPaths, raw: &str) -> AppResult<()> {
    let (dir, _) = event_data_files(paths);
    let path = dir.join("backups").join(REGISTRATIONS_MIRROR);
    if fs::read_to_string(&path).ok().as_deref() == Some(raw) {
        return Ok(());
    }
    fs::create_dir_all(dir.join("backups")).map_err(|e| format!("cannot create backups folder: {e}"))?;
    fs::write(&path, raw).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Manual "backup all", in the background: for every team, a folder `<event>/backups/projects/<team
/// name>/` with a full clone of its repo (files visible, all branches) and `backup-status.json`
/// (team record and repo status). Each press overwrites the previous copy.
fn start_backup_all(app: &mut AppState) -> AppResult<()> {
    if let Some(job) = &app.busy {
        return Err(format!("busy: {job}"));
    }
    let paths = app.event.clone().ok_or("no event selected")?;
    let config = read_config(&paths.config)?;
    let (dir, _) = event_data_files(&paths);
    let folder = dir.join("backups").join("projects");
    app.busy = Some(format!("Backing up {} team repos…", config.teams.len()));
    let sender = app.bg_tx.clone();
    thread::spawn(move || {
        // shortcut: two teams with the same name share one file; add the id if that ever happens.
        let name_of = |team: &Team| if team.name.trim().is_empty() { format!("team-{:02}", team.id) } else { team.name.clone() };
        // All repos at once: one GitHub round trip each takes seconds, so in a row it takes minutes.
        let results: Vec<(u8, bool)> = thread::scope(|scope| {
            let jobs: Vec<_> = config
                .teams
                .iter()
                .filter(|team| !team.repo.trim().is_empty())
                .map(|team| {
                    let copy = folder.join(backup::safe_name(&name_of(team)));
                    (team.id, scope.spawn(move || backup::backup_repo(team.repo.trim(), &copy).is_ok()))
                })
                .collect();
            jobs.into_iter().map(|(id, job)| (id, job.join().unwrap_or(false))).collect()
        });
        // Big repos can stall while sharing bandwidth with the rest: retry failures one at a time.
        let results: Vec<(u8, bool)> = results
            .into_iter()
            .map(|(id, ok)| {
                let retry = || {
                    let team = config.teams.iter().find(|t| t.id == id)?;
                    backup::backup_repo(team.repo.trim(), &folder.join(backup::safe_name(&name_of(team)))).ok()
                };
                (id, ok || retry().is_some())
            })
            .collect();
        let mirrored = results.iter().filter(|(_, ok)| *ok).count();
        let mut failed: Vec<String> = results.iter().filter(|(_, ok)| !ok).map(|(id, _)| format!("#{id:02}")).collect();
        let saved_at = Local::now().to_rfc3339();
        let mut saved = 0;
        // Member emails come from the local copy of the registrations reply (teams.json has none).
        let registrations: Vec<serde_json::Value> = fs::read_to_string(dir.join("backups").join(REGISTRATIONS_MIRROR))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let mut contacts = String::from("team,kind,name,email,commits\n");
        for team in &config.teams {
            let team_dir = folder.join(backup::safe_name(&name_of(team)));
            let activity = stats(&paths, team);
            let registered = registrations.iter().find(|row| {
                row["id"].as_str().is_some_and(|id| team.db_id.as_deref() == Some(id))
                    || row["team_name"].as_str().is_some_and(|name| name.trim().eq_ignore_ascii_case(team.name.trim()))
            });
            let members: Vec<serde_json::Value> = match registered.and_then(|row| row["team_members"].as_array()) {
                Some(rows) => rows
                    .iter()
                    .map(|m| serde_json::json!({ "name": m["full_name"], "email": m["email"], "leader": m["is_leader"] }))
                    .collect(),
                None => team.members.iter().map(|m| serde_json::json!({ "name": m.name, "email": null })).collect(),
            };
            let contributors = if team.repo.trim().is_empty() { Vec::new() } else { backup::contributors(&team_dir) };
            for m in &members {
                contacts.push_str(&csv_row(&[&team.name, "member", m["name"].as_str().unwrap_or(""), m["email"].as_str().unwrap_or(""), ""]));
            }
            for (name, email, commits) in &contributors {
                contacts.push_str(&csv_row(&[&team.name, "contributor", name, email, &commits.to_string()]));
            }
            let status = serde_json::json!({
                "event": config.event,
                "saved_at": saved_at,
                "team": team,
                "state": state(&paths, team, &activity),
                "commits": activity.commits,
                "branches": activity
                    .branches
                    .iter()
                    .map(|(name, last)| serde_json::json!({ "name": name, "last_commit": last }))
                    .collect::<Vec<_>>(),
                "last_commit": activity.last,
                "last_message": activity.msg,
                "members": members,
                "contributors": contributors
                    .iter()
                    .map(|(name, email, commits)| serde_json::json!({ "name": name, "email": email, "commits": commits }))
                    .collect::<Vec<_>>(),
            });
            // Written after the clone: the clone's reset/clean would remove it otherwise.
            let written = serde_json::to_string_pretty(&status)
                .map_err(|e| e.to_string())
                .and_then(|text| {
                    fs::create_dir_all(&team_dir).map_err(|e| e.to_string())?;
                    fs::write(team_dir.join("backup-status.json"), text).map_err(|e| e.to_string())
                });
            match written {
                Ok(()) => saved += 1,
                Err(_) => failed.push(format!("#{:02} status", team.id)),
            }
        }
        if fs::write(folder.join("contacts.csv"), contacts).is_err() {
            failed.push("contacts.csv".into());
        }
        let mut message = format!("✓ backed up {saved} teams ({mirrored} full repos) to {}", folder.display());
        if !failed.is_empty() {
            message.push_str(&format!(" · ✗ failed: {}", failed.join(" ")));
        }
        let _ = sender.send(BgEvent::Refreshed(Ok(message)));
    });
    Ok(())
}

/// One CSV line; fields with commas, quotes or newlines are quoted.
fn csv_row(fields: &[&str]) -> String {
    let cells: Vec<String> = fields
        .iter()
        .map(|f| if f.contains([',', '"', '\n']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f.to_string() })
        .collect();
    format!("{}\n", cells.join(","))
}

/// Timed snapshot; quiet unless it fails.
fn auto_backup(app: &mut AppState) {
    app.last_backup = Instant::now();
    if let Some(paths) = app.event.as_ref() {
        if let Err(error) = backup_event(paths) {
            app.status = format!("✗ auto backup failed: {error}");
        }
    }
}

/// Re-polls the database and syncs every team repo in the background, then reports new commits.
/// Locks (freezes commits) or unlocks a team's repo. Returns the status message.
fn toggle_repo_lock(app: &AppState, team_id: u8) -> AppResult<String> {
    let paths = app.event.as_ref().ok_or("no event selected")?;
    let mut config = read_config(&paths.config)?;
    let team = team_by_id_mut(&mut config, team_id)?;
    if team.repo.trim().is_empty() {
        return Err(format!("✗ #{team_id:02} {} has no repo to lock", team.name));
    }
    let message = if team.locked_at.take().is_some() {
        format!("✓ #{team_id:02} {} unlocked · commits update again (r to refresh now)", team.name)
    } else {
        let now = Local::now().format("%Y-%m-%d %H:%M").to_string();
        team.locked_at = Some(now.clone());
        let frozen = stats(paths, team).commits;
        format!("✓ #{team_id:02} {} locked at {now} · commits frozen at {frozen}", team.name)
    };
    write_config(&paths.config, &config)?;
    Ok(message)
}

/// Clears a team's repo link and removes hackmgr's local read-only copy.
/// The team's remote repository is never touched.
fn delete_team_repo(app: &AppState, team_id: u8) -> AppResult<String> {
    let paths = app.event.as_ref().ok_or("no event selected")?;
    let mut config = read_config(&paths.config)?;
    let team = team_by_id_mut(&mut config, team_id)?;
    if team.repo.trim().is_empty() {
        return Err(format!("✗ #{team_id:02} {} has no repo", team.name));
    }
    let dir = paths.repo_dir(team);
    if dir.exists() {
        // Wait for any running sync of this team, then make the tree writable again to remove it.
        let _lock = LockGuard::acquire(paths.repos.join(format!(".lock{}", team.id)))?;
        chmod_tree(&dir, true)?;
        fs::remove_dir_all(&dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))?;
    }
    let old = std::mem::take(&mut team.repo);
    team.locked_at = None;
    let name = team.name.clone();
    write_config(&paths.config, &config)?;
    clear_git_cache();
    Ok(format!("✓ #{team_id:02} {name}: repo removed ({old}) · local copy deleted"))
}

/// Opens a team's repository page in the default browser.
const EDIT_REPO_ROW: usize = 4;
const EDIT_MEMBER_ROW: usize = 5;

/// Rows of the team editor: fixed fields, then name and GitHub handle of each member.
fn editor_rows(team: &Team) -> Vec<(String, String)> {
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    let mut rows = vec![
        ("Name".to_string(), team.name.clone()),
        ("Project".to_string(), text(&team.project)),
        ("Seat".to_string(), text(&team.seat)),
        ("Leader phone".to_string(), text(&team.phone)),
        ("Repo".to_string(), team.repo.clone()),
    ];
    for (index, member) in team.members.iter().enumerate() {
        let role = if index == 0 { " (leader)" } else { "" };
        rows.push((format!("Member {}{role}", index + 1), member.name.clone()));
        rows.push((format!("  GitHub {}", index + 1), member.github.clone()));
    }
    rows
}

fn edit_team_field(app: &AppState, team_id: u8, row: usize, input: &str) -> AppResult<String> {
    let paths = app.event.as_ref().ok_or("no event selected")?;
    let mut config = read_config(&paths.config)?;
    let team = team_by_id_mut(&mut config, team_id)?;
    let value = input.trim().to_string();
    let optional = || (!value.is_empty()).then(|| value.clone());
    let label = editor_rows(team).get(row).map(|r| r.0.trim().to_string()).ok_or("no field selected")?;
    match row {
        0 if value.is_empty() => return Err("✗ team name cannot be empty".into()),
        0 => team.name = value.clone(),
        1 => team.project = optional(),
        2 => team.seat = optional(),
        3 => team.phone = optional(),
        EDIT_REPO_ROW => return Err("use the repo prompt to change the repo".into()),
        _ => {
            let member = team.members.get_mut((row - EDIT_MEMBER_ROW) / 2).ok_or("no member selected")?;
            if (row - EDIT_MEMBER_ROW) % 2 == 0 {
                if value.is_empty() {
                    return Err("✗ member name cannot be empty · d deletes the member".into());
                }
                member.name = value.clone();
            } else {
                member.github = value.trim_start_matches('@').to_string();
            }
        }
    }
    team.edited = true;
    write_config(&paths.config, &config)?;
    Ok(format!("✓ #{team_id:02} {label} = {}", if value.is_empty() { "-" } else { &value }))
}

/// `d` in the editor: deletes the member on a member row, clears an optional field otherwise.
fn clear_team_field(app: &AppState, team_id: u8, row: usize) -> AppResult<String> {
    if row >= EDIT_MEMBER_ROW {
        let paths = app.event.as_ref().ok_or("no event selected")?;
        let mut config = read_config(&paths.config)?;
        let team = team_by_id_mut(&mut config, team_id)?;
        let index = (row - EDIT_MEMBER_ROW) / 2;
        if index >= team.members.len() {
            return Err("no member selected".into());
        }
        let member = team.members.remove(index);
        team.edited = true;
        write_config(&paths.config, &config)?;
        return Ok(format!("✓ removed {} from #{team_id:02}", member.name));
    }
    match row {
        0 => Err("✗ team name cannot be empty · use D on Teams to delete the team".into()),
        EDIT_REPO_ROW => Err("use Enter, then Ctrl+D in the repo prompt to delete the repo".into()),
        _ => edit_team_field(app, team_id, row, ""),
    }
}

/// Adds a team with the next unused id (deleted teams' ids are never reused).
fn new_team(app: &AppState, name: &str) -> AppResult<u8> {
    let paths = app.event.as_ref().ok_or("no event selected")?;
    let mut config = read_config(&paths.config)?;
    let id = config
        .teams
        .iter()
        .chain(&config.deleted_teams)
        .map(|team| team.id)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("no team ids left")?;
    config.teams.push(Team { id, name: name.trim().into(), edited: true, ..Team::default() });
    write_config(&paths.config, &config)?;
    Ok(id)
}

fn add_member(app: &AppState, team_id: u8, input: &str) -> AppResult<String> {
    let paths = app.event.as_ref().ok_or("no event selected")?;
    let (name, github) = input.split_once(',').unwrap_or((input, ""));
    let (name, github) = (name.trim(), github.trim().trim_start_matches('@'));
    if name.is_empty() {
        return Err("✗ member name is empty".into());
    }
    let mut config = read_config(&paths.config)?;
    let team = team_by_id_mut(&mut config, team_id)?;
    if team.members.len() >= MAX_MEMBERS {
        return Err(format!("✗ #{team_id:02} {} already has {MAX_MEMBERS} members", team.name));
    }
    if team.members.iter().any(|m| m.name.trim().eq_ignore_ascii_case(name)) {
        return Err(format!("✗ {name} is already in #{team_id:02} {}", team.name));
    }
    team.members.push(Member { name: name.into(), github: github.into() });
    team.edited = true;
    let message = format!("✓ added {name} to #{team_id:02} {} ({}/{MAX_MEMBERS})", team.name, team.members.len());
    write_config(&paths.config, &config)?;
    Ok(message)
}

/// Moves the team to `deleted_teams`; its repo copy, notes and scores stay on disk.
fn delete_team(app: &mut AppState, team_id: u8) -> AppResult<String> {
    let paths = app.event.as_ref().ok_or("no event selected")?;
    let mut config = read_config(&paths.config)?;
    let index = config.teams.iter().position(|team| team.id == team_id).ok_or("team not found")?;
    backup_event(paths)?;
    let team = config.teams.remove(index);
    let message = format!("✓ deleted #{team_id:02} {} (kept in teams.json under deleted_teams)", team.name);
    config.deleted_teams.push(team);
    write_config(&paths.config, &config)?;
    app.selected = app.selected.min(config.teams.len().saturating_sub(1));
    Ok(message)
}

fn open_repo(app: &AppState, team_id: u8) -> AppResult<String> {
    let paths = app.event.as_ref().ok_or("no event selected")?;
    let config = read_config(&paths.config)?;
    let team = team_by_id(&config, team_id)?;
    let url = team.repo.trim().trim_end_matches(".git");
    if url.is_empty() {
        return Err(format!("✗ #{team_id:02} {} has no repo yet · press a to add one", team.name));
    }
    // Only web URLs: never hand a local path or other scheme from teams.json to the opener.
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(format!("✗ #{team_id:02} repo is not a web URL: {url}"));
    }
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    Command::new(opener)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("✗ cannot run {opener}: {e}"))?;
    Ok(format!("✓ opened {url} in the browser"))
}

/// Refreshes every team, or only `only` (the team dashboard's `r`).
fn start_refresh(app: &mut AppState, only: Option<u8>) -> AppResult<()> {
    if let Some(job) = &app.busy {
        return Err(format!("busy: {job}"));
    }
    let paths = app.event.clone().ok_or("no event selected")?;
    let config = read_config(&paths.config)?;
    if let Some(id) = only {
        let team = team_by_id(&config, id)?;
        if team.repo.trim().is_empty() {
            return Err(format!("✗ #{id:02} {} has no repo yet · press a on Projects to add one", team.name));
        }
    }
    if let Some(team) = only.and_then(|id| config.teams.iter().find(|t| t.id == id)) {
        if let Some(at) = &team.locked_at {
            return Err(format!("#{:02} {} is locked since {at} · commits frozen (a, then Ctrl+L to unlock)", team.id, team.name));
        }
    }
    let locked = config.teams.iter().filter(|t| t.locked_at.is_some() && !t.repo.trim().is_empty()).count();
    let teams: Vec<Team> = config
        .teams
        .into_iter()
        .filter(|team| !team.repo.trim().is_empty() && team.locked_at.is_none() && only.is_none_or(|id| team.id == id))
        .collect();
    if let Some(wake) = &app.db_wake {
        let _ = wake.send(());
    }
    app.busy = Some(match only {
        Some(id) => format!("Refreshing #{id:02} {}…", teams[0].name),
        None => format!(
            "Refreshing {}{} repo{}…",
            if app.db_wake.is_some() { "registrations and " } else { "" },
            teams.len(),
            if teams.len() == 1 { "" } else { "s" }
        ),
    });
    let sender = app.bg_tx.clone();
    thread::spawn(move || {
        clear_git_cache();
        let mut gained = Vec::new();
        let mut failed = Vec::new();
        for team in &teams {
            let before = stats(&paths, team).commits;
            match sync_team(&paths, team) {
                Ok(()) => {
                    let after = stats(&paths, team).commits;
                    if after > before {
                        gained.push(format!("{} +{}", team.name, after - before));
                    }
                }
                Err(_) => failed.push(format!("#{:02}", team.id)),
            }
        }
        let new_commits: usize = gained
            .iter()
            .filter_map(|entry| entry.rsplit('+').next()?.parse::<usize>().ok())
            .sum();
        if only.is_some() {
            let team = &teams[0];
            let message = if !failed.is_empty() {
                format!("✗ #{:02} {}: fetch failed (check the network or the repo)", team.id, team.name)
            } else {
                let last = stats(&paths, team);
                format!(
                    "✓ #{:02} {} refreshed · {} · {} commits · last {}",
                    team.id,
                    team.name,
                    match new_commits {
                        0 => "up to date".to_string(),
                        1 => "1 new commit".to_string(),
                        n => format!("{n} new commits"),
                    },
                    last.commits,
                    ago(last.last)
                )
            };
            let _ = sender.send(BgEvent::Refreshed(Ok(message)));
            return;
        }
        let mut message = format!(
            "✓ refreshed {} repo{} · {new_commits} new commit{}",
            teams.len() - failed.len(),
            if teams.len() - failed.len() == 1 { "" } else { "s" },
            if new_commits == 1 { "" } else { "s" }
        );
        if !gained.is_empty() {
            message.push_str(&format!(" ({})", gained.join(", ")));
        }
        if locked > 0 {
            message.push_str(&format!(" · {locked} locked skipped"));
        }
        if !failed.is_empty() {
            message = format!("{message} · ✗ failed: {}", failed.join(" "));
        }
        let _ = sender.send(BgEvent::Refreshed(Ok(message)));
    });
    Ok(())
}

fn apply_bg_event(app: &mut AppState, event: BgEvent) {
    match event {
        BgEvent::Db(result) => {
            let was_ok = app.db.as_ref().map(|db| db.ok);
            let outcome = result.and_then(|(remote, raw)| {
                let Some(paths) = app.event.as_ref() else {
                    return Ok(None);
                };
                let mut config = read_config(&paths.config)?;
                if !config.db_sync {
                    return Ok(None);
                }
                save_registrations_mirror(paths, &raw)?;
                let report = dbsync::merge(&mut config, &remote);
                if report.changed() {
                    // Keep the state from before the merge.
                    backup_event(paths)?;
                    write_config(&paths.config, &config)?;
                }
                Ok(Some(report))
            });
            match outcome {
                // Event without `db_sync`: nothing to show.
                Ok(None) => app.db = None,
                Ok(Some(report)) => {
                    app.db = Some(DbStatus { ok: true, at: Instant::now() });
                    if !report.added.is_empty() {
                        app.status = format!(
                            "✓ {} new team{} from registrations: {}",
                            report.added.len(),
                            if report.added.len() == 1 { "" } else { "s" },
                            report.added.join(", ")
                        );
                    } else if report.updated > 0 {
                        app.status = format!("✓ registrations synced: {} team(s) updated", report.updated);
                    } else if was_ok == Some(false) {
                        app.status = "✓ database connection back".into();
                    }
                }
                Err(error) => {
                    // Report once, not every poll.
                    if was_ok != Some(false) {
                        app.status = format!("✗ database sync failed: {error}");
                    }
                    app.db = Some(DbStatus { ok: false, at: Instant::now() });
                }
            }
        }
        BgEvent::Refreshed(result) => {
            app.busy = None;
            app.status = match result {
                Ok(message) => message,
                Err(error) => format!("✗ refresh failed: {error}"),
            };
        }
        BgEvent::Repo { team_id, url, result } => {
            app.busy = None;
            let saved = result.and_then(|summary| {
                let paths = app.event.as_ref().ok_or("no event selected")?;
                let mut config = read_config(&paths.config)?;
                let team = team_by_id_mut(&mut config, team_id)?;
                team.repo = url.clone();
                let name = team.name.clone();
                write_config(&paths.config, &config)?;
                Ok(format!("✓ #{team_id:02} {name}: repo connected · {summary} · tracking commits"))
            });
            app.status = match saved {
                Ok(message) => message,
                Err(error) => format!("✗ #{team_id:02} repo not added: {error}"),
            };
        }
    }
}

/// Accepts `github.com/owner/repo`, full https URLs, with or without `.git` or a trailing slash.
fn normalize_repo_url(input: &str) -> AppResult<String> {
    let mut url = input.trim().trim_end_matches('/').to_string();
    if url.starts_with("git@") || url.starts_with("ssh://") {
        return Err("use the https:// URL so it works without SSH keys".into());
    }
    if !url.contains("://") {
        url = format!("https://{url}");
    }
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("URL must start with https://".into());
    }
    let after_host: Vec<&str> = url.splitn(4, '/').nth(3).unwrap_or("").split('/').collect();
    if url.contains("github.com/") && (after_host.len() != 2 || after_host.iter().any(|part| part.is_empty())) {
        return Err("expected https://github.com/<owner>/<repo>".into());
    }
    if url.chars().any(char::is_whitespace) {
        return Err("URL must not contain spaces".into());
    }
    Ok(url.trim_end_matches(".git").to_string())
}

/// Checks the remote answers without credentials (so it is public) and has commits.
/// Returns a short summary such as `public · main · 3 branches`.
fn check_repo(url: &str) -> AppResult<String> {
    // Only HEAD and branches: big repos advertise thousands of pull-request refs.
    // `output()` drains both pipes; coreutils `timeout` bounds a hanging remote.
    let output = Command::new("timeout")
        .args(["20", "git", "-c", "credential.helper=", "ls-remote", "--symref", url, "HEAD", "refs/heads/*"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "true")
        .env("SSH_ASKPASS", "true")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if output.status.code() == Some(124) {
        return Err("no answer after 20 s (check the URL and the network)".into());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).to_lowercase();
    if !output.status.success() {
        return Err(if stderr.contains("username") || stderr.contains("authentication") || stderr.contains("not found") {
            "repository is private or does not exist; ask the team to make it public".into()
        } else if stderr.contains("could not resolve host") {
            "host not found; check the URL and the network".into()
        } else {
            stderr.lines().last().unwrap_or("git ls-remote failed").trim().to_string()
        });
    }
    let listing = String::from_utf8_lossy(&output.stdout);
    let branches = listing.lines().filter(|line| line.contains("\trefs/heads/")).count();
    if branches == 0 {
        return Err("repository is empty; the team must push at least one commit".into());
    }
    let default = listing
        .lines()
        .find_map(|line| line.strip_prefix("ref: refs/heads/")?.split('\t').next().map(str::to_string))
        .unwrap_or_else(|| "?".into());
    Ok(format!(
        "public · default branch {default} · {branches} branch{}",
        if branches == 1 { "" } else { "es" }
    ))
}

/// Validates the URL, then checks and clones it on a background thread.
fn start_repo_check(app: &mut AppState, team_id: u8, input: &str) -> AppResult<()> {
    let url = normalize_repo_url(input)?;
    let paths = app.event.clone().ok_or("no event selected")?;
    let config = read_config(&paths.config)?;
    if let Some(other) = config
        .teams
        .iter()
        .find(|team| team.id != team_id && team.repo.trim_end_matches(".git").eq_ignore_ascii_case(&url))
    {
        return Err(format!("✗ already used by team #{:02} {}", other.id, other.name));
    }
    let mut team = team_by_id(&config, team_id)?.clone();
    if team.locked_at.is_some() {
        return Err("✗ repo is locked · Ctrl+L to unlock before changing it".into());
    }
    app.busy = Some(format!("Checking {url} for #{team_id:02} {}", team.name));
    let sender = app.bg_tx.clone();
    thread::spawn(move || {
        let result = check_repo(&url).and_then(|summary| {
            let dir = paths.repo_dir(&team);
            // Point an existing clone at the new remote before syncing it.
            if dir.join(".git").exists() && team.repo != url {
                chmod_tree(&dir, true)?;
                run_git_at(&dir, &["remote", "set-url", "origin", &url])?;
            }
            team.repo = url.clone();
            sync_team(&paths, &team)?;
            let commits = stats(&paths, &team).commits;
            Ok(format!("{summary} · {commits} commit{}", if commits == 1 { "" } else { "s" }))
        });
        let _ = sender.send(BgEvent::Repo { team_id, url, result });
    });
    Ok(())
}

fn run_tui(root: &Path, initial_event: Option<&str>) -> AppResult<()> {
    let theme_path = theme_config_path();
    let mut startup_status = "Dashboard".to_string();
    let mut startup_theme_error = None;
    if !theme_path.exists() {
        let file = ThemeFile::default();
        write_theme_file(&theme_path, &file)?;
    }
    let no_color = std::env::var_os("NO_COLOR").is_some();
    let (theme, theme_file) = if no_color {
        match read_theme_file(&theme_path) {
            Ok((_, file)) => (Theme::monochrome(), file),
            Err(error) => {
                startup_status = error.clone();
                startup_theme_error = Some(error);
                (Theme::monochrome(), ThemeFile::default())
            }
        }
    } else {
        match read_theme_file(&theme_path) {
            Ok((theme, file)) => (theme, file),
            Err(error) => {
                startup_status = error.clone();
                startup_theme_error = Some(error);
                let file = ThemeFile::default();
                (Theme::from_file(&file)?, file)
            }
        }
    };
    let (bg_tx, bg_rx) = mpsc::channel::<BgEvent>();
    let db_wake = dbsync::load_db_config(root).map(|db| {
        let (wake_tx, wake_rx) = mpsc::channel::<()>();
        let sender = bg_tx.clone();
        thread::spawn(move || loop {
            if sender.send(BgEvent::Db(dbsync::fetch_teams(&db))).is_err() {
                break;
            }
            match wake_rx.recv_timeout(DB_POLL) {
                Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        });
        wake_tx
    });
    let mut app = AppState {
        screen: UiScreen::Dashboard,
        event: None,
        selected: 0,
        team_id: None,
        team_popup: false,
        editor: None,
        goal_index: 0,
        prompt: None,
        prompt_cursor: None,
        event_draft_name: String::new(),
        event_draft_start: String::new(),
        event_draft_deadline: String::new(),
        status: startup_status.clone(),
        quit: false,
        help: false,
        theme,
        theme_file,
        theme_path: theme_path.clone(),
        theme_error: startup_theme_error,
        score_day: 0,
        score_col: judging::VALIDATION,
        presence_night: 0,
        settings_index: 0,
        filter: String::new(),
        filter_typing: false,
        bg_tx: bg_tx.clone(),
        busy: None,
        db: None,
        db_wake,
        last_backup: Instant::now(),
    };
    if let Some(slug) = initial_event {
        open_event(&mut app, root, slug)?;
        app.screen = UiScreen::Dashboard;
    } else if let Ok(slug) = pick_event(root, None) {
        open_event(&mut app, root, &slug)?;
        app.screen = UiScreen::Dashboard;
    }
    if startup_status != "Dashboard" {
        app.status = startup_status;
    }
    auto_backup(&mut app);
    let (theme_sender, theme_receiver) = mpsc::channel();
    let callback_sender = theme_sender;
    let theme_name = theme_path.file_name().map(|name| name.to_os_string());
    let mut watcher: RecommendedWatcher =
        notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            // Only real changes to the theme file. Reacting to reads made every reload
            // trigger the next one, which froze the UI at 150% CPU.
            let message = match result {
                Ok(event) if !(event.kind.is_modify() || event.kind.is_create()) => return,
                Ok(event) if !event.paths.iter().any(|p| p.file_name() == theme_name.as_deref()) => return,
                Ok(_) => Ok(()),
                Err(error) => Err(format!("theme watcher: {error}")),
            };
            let _ = callback_sender.send(message);
        })
        .map_err(|error| format!("cannot watch theme file: {error}"))?;
    let watch_path = theme_path
        .parent()
        .ok_or_else(|| "theme file has no parent directory".to_string())?;
    watcher
        .watch(watch_path, RecursiveMode::NonRecursive)
        .map_err(|error| format!("cannot watch {}: {error}", watch_path.display()))?;
    let _guard = TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))
        .map_err(|e| format!("cannot initialize terminal: {e}"))?;
    terminal
        .clear()
        .map_err(|e| format!("cannot clear terminal: {e}"))?;
    let mut redraw = true;
    let mut last_draw = Instant::now();
    while !app.quit {
        // Drain the queue and reload once: an editor save can fire several events.
        if let Some(result) = theme_receiver.try_iter().last() {
            match result {
                Ok(()) => match read_theme_file(&theme_path) {
                    Ok((theme, file)) => {
                        if std::env::var_os("NO_COLOR").is_none() {
                            app.theme = theme;
                            app.theme_file = file;
                            app.status = format!("Theme reloaded: {}", app.theme.name);
                        }
                        app.theme_error = None;
                        redraw = true;
                    }
                    Err(error) => {
                        app.status = error.clone();
                        app.theme_error = Some(error);
                        redraw = true;
                    }
                },
                Err(error) => {
                    app.status = error.clone();
                    app.theme_error = Some(error);
                    redraw = true;
                }
            }
        }
        for event in bg_rx.try_iter() {
            apply_bg_event(&mut app, event);
            redraw = true;
        }
        if app.last_backup.elapsed() >= BACKUP_EVERY {
            auto_backup(&mut app);
        }
        if redraw || last_draw.elapsed() >= Duration::from_millis(150) {
            terminal
                .draw(|frame| draw_ui(frame, &app, root))
                .map_err(|e| format!("terminal draw failed: {e}"))?;
            redraw = false;
            last_draw = Instant::now();
        }
        if event::poll(Duration::from_millis(150)).map_err(|e| e.to_string())? {
            if let Event::Key(key) = event::read().map_err(|e| e.to_string())? {
                if key.kind == crossterm::event::KeyEventKind::Press {
                    if let Err(error) = handle_key(&mut app, root, key) {
                        app.status = error;
                    }
                    redraw = true;
                }
            }
        }
    }
    Ok(())
}

fn main_result() -> AppResult<()> {
    let cli = Cli::parse();
    let root = project_root()?;
    match cli.command {
        Some(Commands::Init) => initialize(&root),
        Some(Commands::Event { command }) => event_command(&root, command),
        Some(Commands::Queue) => {
            for row in queue_rows(&root) {
                println!(
                    "{} {:<16} #{:02} {:<16} {:<11} {} notes:{}",
                    if row.needs { "!" } else { " " },
                    row.slug,
                    row.id,
                    row.team,
                    row.state,
                    bar(row.progress),
                    row.notes
                );
            }
            Ok(())
        }
        Some(command) => {
            let slug = pick_event(&root, cli.event.as_deref())?;
            let paths = EventPaths::open(&root, &slug)?;
            match command {
                Commands::Team(args) => team_command(&paths, args),
                Commands::Member(args) => member_command(&paths, args),
                Commands::Setup => setup_or_sync(&paths, None),
                Commands::Sync(args) => setup_or_sync(&paths, args.id),
                Commands::Status => status_command(&paths),
                Commands::Watch(args) => {
                    if args.every == 0 {
                        return Err("--every must be at least 1".into());
                    }
                    watch(&paths, args.id, args.every)
                }
                Commands::Ids => {
                    let config = read_config(&paths.config)?;
                    for team in config.teams {
                        println!("{}", team.id);
                    }
                    Ok(())
                }
                Commands::Tui => run_tui(&root, None),
                Commands::Goal(args) => cli_goal(&paths, args.id, args.op, args.arg),
                Commands::Note(args) => cli_note(&paths, args.id, args.arg),
                Commands::Flag { id } => cli_flag(&paths, id),
                Commands::Fetch(args) => cli_fetch_pull_fork(&paths, args.id, "fetch", false),
                Commands::Pull(args) => cli_fetch_pull_fork(&paths, args.id, "pull", false),
                Commands::Fork(args) => cli_fetch_pull_fork(&paths, args.id, "fork", args.github),
                Commands::Present { id } => {
                    let msg = launch_presentation(&paths.config, id)?;
                    println!("{msg}");
                    Ok(())
                }
                Commands::Score(args) => cli_score(&paths, args),
                Commands::Backup => {
                    match backup_event(&paths)? {
                        Some(folder) => println!("backup saved: {}", folder.display()),
                        None => println!("no changes since the last backup"),
                    }
                    Ok(())
                }
                Commands::Init | Commands::Event { .. } | Commands::Queue => unreachable!(),
            }
        }
        None => run_tui(&root, None),
    }
}

fn main() {
    if let Err(error) = main_result() {
        eprintln!("hackmgr: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod leaderboard_tests {
    use super::*;

    #[test]
    fn member_contributions_match_name_and_github_handle() {
        let mut activity = Stats::default();
        activity.authors.insert("Malak Abbaci".into(), 3);
        activity.authors.insert("malak-dev".into(), 2);
        activity.authors.insert("Another Person".into(), 7);
        activity.author_last.insert("Malak Abbaci".into(), 100);
        activity.author_last.insert("malak-dev".into(), 200);
        let member = Member {
            name: "Malak Abbaci".into(),
            github: "@malak-dev".into(),
        };

        assert_eq!(member_commit_summary(&activity, &member), (5, Some(200)));
    }

    #[test]
    fn leaderboard_sorts_by_commits_then_latest_commit() {
        let mut members = vec![
            MemberContribution {
                team_id: 1,
                team_name: "One".into(),
                name: "Older".into(),
                github: String::new(),
                commits: 4,
                last: Some(100),
            },
            MemberContribution {
                team_id: 2,
                team_name: "Two".into(),
                name: "Most commits".into(),
                github: String::new(),
                commits: 5,
                last: Some(50),
            },
            MemberContribution {
                team_id: 3,
                team_name: "Three".into(),
                name: "Newer".into(),
                github: String::new(),
                commits: 4,
                last: Some(200),
            },
        ];

        sort_member_contributions(&mut members);

        assert_eq!(
            members
                .iter()
                .map(|member| member.name.as_str())
                .collect::<Vec<_>>(),
            ["Most commits", "Newer", "Older"]
        );
    }
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    #[test]
    fn stale_lock_detection() {
        let dir = std::env::temp_dir().join(format!("hackmgr-lock-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let live = dir.join("live");
        fs::write(&live, std::process::id().to_string()).unwrap();
        assert!(!lock_is_stale(&live), "lock held by a running process");
        let dead = dir.join("dead");
        fs::write(&dead, "4000000000").unwrap();
        assert!(lock_is_stale(&dead), "owner process does not exist");
        let fresh = dir.join("fresh");
        fs::write(&fresh, "").unwrap();
        assert!(!lock_is_stale(&fresh), "new empty lock may still be getting its pid");
        // A stale lock is reclaimed right away instead of waiting 60 s.
        let started = Instant::now();
        drop(LockGuard::acquire(dead.clone()).unwrap());
        assert!(started.elapsed() < Duration::from_secs(1));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn locked_repo_is_never_synced_or_fetched() {
        let dir = std::env::temp_dir().join(format!("hackmgr-locked-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let team = Team {
            id: 1,
            name: "T".into(),
            repo: "https://example.invalid/x/y".into(),
            locked_at: Some("2026-12-02 10:00".into()),
            ..Team::default()
        };
        let config = Config { teams: vec![team.clone()], ..Config::default() };
        let paths = EventPaths {
            root: dir.clone(),
            slug: "t".into(),
            config: dir.join("teams.json"),
            repos: dir.join("repos"),
            hooks: dir.join("hooks"),
            mentor: dir.join("mentor.json"),
        };
        write_config(&paths.config, &config).unwrap();
        for result in [sync_team(&paths, &team), fetch_only(&paths, &team)] {
            assert!(result.unwrap_err().contains("locked"));
        }
        assert!(!paths.repo_dir(&team).exists(), "nothing was cloned");
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn parse_branches_drops_head_and_sorts_newest_first() {
        let out = "HEAD\t300\nmain\t100\nbackup\t300\nfeat/x\t200\n";
        let names: Vec<String> = parse_branches(out).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["backup", "feat/x", "main"]);
        assert!(parse_branches("").is_empty());
    }
}

#[cfg(test)]
mod csv_tests {
    use super::*;

    #[test]
    fn csv_row_quotes_only_when_needed() {
        assert_eq!(csv_row(&["a", "b c", "x,y", "say \"hi\""]), "a,b c,\"x,y\",\"say \"\"hi\"\"\"\n");
    }
}
