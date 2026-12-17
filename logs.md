# hackmgr work log

What changed in each Claude session, which files were touched, and the rules to follow next time.
Add a new section at the top for every session. Dates are YYYY-MM-DD.

---

## Session 2026-12-04 (night presence, new rubric)

### Changes

- `judging.rs`: rubric is now Presence, Validation, PowerPoint, Creativity, 25% each (`weighted`).
  Presence comes from `Judging.presence` (night -> team -> member -> `Mark` present/home/absent, plus
  `gender` F/M per member); `tally` counts present / marked and girls / boys out. Day 1 types
  Validation, day 2 PowerPoint and Creativity.
- New Presence tab (8, `src/views/presence.rs`, `presence_key`): one row per member, single-key marks,
  `P` marks a whole team, `n`/`N` picks the night.
- Scores tab: Presence column shows `present/marked · out N girls M boys`. CLI `score <id> --day N <points...>`.
- Data: night 1 moved from the temporary `presence.json` into `events/bithack-2/judging.json`
  (backup `judging.json.bak-2026-12-04`); MATRIX night 1 is now 2/3 after removing Mohamed Amine Touati.
- Later: girls marked went home are excused (`Tally.excused`, `ratio`); girls marked absent still count.
- 2026-12-05: girls not present are excused whatever the mark (only boys lose presence); `girls_out`
  removed. `Presence.labels` names roll calls. Roll call 3 = "Day 3 morning (Dec 5)" imported from the
  database `attendance_check_ins` (by `checked_in_at`, because the attendance app stores 12-04 morning
  check-ins with `date_local` 2026-12-03). Missing genders filled from the database. Backup
  `judging.json.bak-2026-12-05`.
- 2026-12-05: roll call 2 = "Day 2 morning (Dec 4)" from `~/Downloads/bithack-attendance-day-1.csv` (mislabelled day 1); present/unmatched rows count as present. Backup `judging.json.bak-2026-12-05b`.
- 2026-12-05: roll calls renumbered in time order: 3 = "Night 2 (Dec 4)" (only Hack_aura, Nova, Sunset reported), 4 = "Day 3 morning (Dec 5)". Backup `judging.json.bak-2026-12-05c`.
- The help flag already existed (`m`, NEEDS column); unchanged.

### Checked

- `cargo test`: 22 passed (new `tally_counts_nights_and_gender`, updated weighting test).
- TUI in tmux on a scratch copy: marked night 2, Scores showed 5/6 · out 1 girl and 40.8% after +4 validation.

---

## Session 2026-12-02 (mentors)

### Changes

- `Config.mentors: Vec<String>` (skipped in JSON when empty). Dashboard: "Mentors confirmed"
  readiness row lists them; Mentors panel lists them before the event is live.
- `events/bithack-2/teams.json`: mentors Sara Daas, Asma Chebli, Imed Eddine Semassel.

### Checked

- `cargo test` passes; dashboard shows the three names; the list survives a TUI run.

---

## Session 2026-12-02 (add-only database sync)

### Changes

- `dbsync::merge` no longer overwrites linked teams: it fills an empty name or phone and appends
  people not already listed (matched by name, case-insensitive). Teams with `edited` are still
  skipped. New test `sync_never_overwrites_local_values`.

### Checked

- `cargo test`: 21 passed. Dry run against `backups/registrations-latest.json`: no changes for
  `bithack-2`.

---

## Session 2026-12-02 (BitHack 2.0 plan in Deadlines)

### Changes

- `events/bithack-2/checklist.json` replaced with the 35 items of the BitHack 2.0 organizing plan
  (Thu 3 to Sun 6 December). Old file: `checklist.json.bak-2026-12-02`.
- `events/bithack-2/teams.json`: `start` = `2026-12-03 14:00`, `deadline` = `2026-12-05 14:00`
  (the plan's 48 h timer; day headings come from `start`). Old file: `teams.json.bak-2026-12-02c`.
- Deadlines table uses fitted widths via new `draw_table_sized`; other tables are unchanged.

### Checked

- `cargo test` passes; Deadlines tab shows all 35 items under the right dates with full titles.

---

## Session 2026-12-02 (team editor)

### Changes

- Team editor popup (`e` on Teams tab or team dashboard): `editor_rows` lists name, project,
  seat, phone, repo, then name/GitHub per member. `Enter` opens `PromptKind::EditField`
  prefilled (`edit_team_field`); Repo row reuses `PromptKind::RepoUrl`; `a` add member;
  `d` deletes a member or clears an optional field (`clear_team_field`). State: `AppState.editor`.
- `n` on Teams: `PromptKind::NewTeam` / `new_team`, next id over teams and `deleted_teams`.
- Sync rule changed: instead of per-member `local`, any TUI edit sets `Team.edited`, and
  `dbsync::merge` leaves edited teams alone.

### Checked

- `cargo build`, `cargo test` (20 passed, `keeps_edited_teams_and_skips_deleted_teams`).
- tmux on a scratch copy (`HACKMGR_ROOT`): edited seat, deleted a member, added a member,
  created a team; `teams.json` showed the changes and `"edited": true`.

---

## Session 2026-12-02 (commit times, r/R refresh split, add member, delete team)

### Changes

- Team dashboard RECENT COMMITS shows each commit's local time `HH:MM` (`%ad` with
  `--date=format-local:%H:%M`).
- `r` refreshes only the selected team on Teams, Projects, Scores, Members and the team
  dashboard (elsewhere it still refreshes everything). `R` / `F5` / `Ctrl+R` refresh everything.
  The text report moved from `R` to `x`.
- `M` (Teams tab, team dashboard) adds a member via `PromptKind::AddMember` (`Name` or
  `Name, github`, max 4, no duplicate names).
- `D` (Teams tab) deletes a team after `y` (`PromptKind::DeleteTeam`). Backup first, then the team
  moves to `Config.deleted_teams`; `dbsync::merge` skips their `db_id`s and never reuses their ids.
  Repo copy, mentor notes and scores stay on disk.

### Files

`hackmgr.rs`, `src/dbsync.rs`, `src/views/{mod,teams,projects,members,scores,deadlines}.rs`, `README.md`.

### Checked

- `cargo build`, `cargo test`: 20 passed .
- TUI in tmux: team dashboard footer shows `R`/`M`; `M` and `D` prompts open with the right titles.

---

## Session 2026-12-02 (speed, filter, live registrations, repos, backups, refresh, lock)

### Changes

- Speed: read-only git queries (`log`, `symbolic-ref`, `rev-parse`) are cached 5 s in
  `git_cached`; any other git command clears the cache. Idle CPU went from ~18% to ~1.5%.
- Tables: `draw_table` takes `(search key, cells)` rows, adds a row-number column, and shows
  `N total` / `N of M` plus the filter in the top-right corner. `/` filters Members, Teams, Scores,
  Deadlines and Projects; selection helpers (`selected_team_id`, `table_item_count`, Deadlines
  toggle) apply the same filter via `team_key`, `member_key`, `checklist_key`.
- Live registrations: `src/dbsync.rs` fetches accepted teams from Supabase with curl in a
  background thread every 20 s; `apply_bg_event` merges into `teams.json` on the UI thread. Opt-in
  per event with `"db_sync": true` (set on `events/bithack-2`). Team gets an optional `db_id`.
- Add repo: `a` on Projects/Teams opens `PromptKind::RepoUrl`; `start_repo_check` validates, then a
  thread runs `check_repo` (`timeout 20 git ls-remote` on HEAD and branches, no credentials) and
  `sync_team`, and sends `BgEvent::Repo` back.

### Files

`hackmgr.rs`, `src/dbsync.rs` (new), `src/views/{mod,teams,members,projects,scores,deadlines,events}.rs`,
`README.md`, `docs/screenshots/*`, `events/bithack-2/teams.json` (backup: `teams.json.bak-2026-12-02`).

### Checked

- `cargo build --release`, `cargo test`: 16 passed (3 new merge tests).
- In tmux: filter + Enter opens the right team; DB sync grew bithack-2 from 16 to 22 teams; `a` with
  a bad URL, a missing repo and a public repo (test repo removed afterwards).

### Later the same day: backups, read-only DB, refresh

- `src/backup.rs` (new): `snapshot` copies the event files into `backups/<time>-NNN/` when they
  changed, keeps the newest 60. Run at TUI start, every 10 min, before each DB merge write, and by
  `hackmgr backup`. Registrations reply mirrored to `backups/registrations-latest.json`.
- `src/dbsync.rs`: the only request is `request_args` (explicit `GET`, https only, no body); test
  `database_request_is_read_only`. The publishable key cannot read `teams`, so the secret key stays.
- `F5` / `Ctrl+R`: `start_refresh` wakes the DB thread and runs `sync_team` for every team with a
  repo in a thread, then reports new commits. `backups/` added to `.gitignore`.
- Bug caught by the test: snapshot names `-2`, `-10` sorted wrong and pruning deleted new ones.
  Names are now always `<time>-NNN`.
- `cargo test`: 18 passed. Live: CLI backup, mirror, F5 found a real new commit.

### Later the same day: refresh keys, open repo, lock/delete, stale locks

- `r` refreshes from any screen (Settings keeps `r` = add rule; typed `r` in a filter or prompt
  still types). In the team dashboard `r` refreshes only that team: `start_refresh(app, Some(id))`.
  Shown as `[r] Refresh` in the dashboard key bar. The Event screen's old `r` (fetch_all) was
  replaced. Titles that said "r export report" now show the real keys (`R` is the report).
- `o` on Teams, Projects, Members, Scores and the team dashboard opens the team repo with
  `xdg-open` (`open` on macOS) via `open_repo`. Only `http(s)://` URLs are opened. Settings keeps
  `o` = edit option.
- In the `a` prompt: `Ctrl+L` toggles `Team.locked_at` (commits frozen). `ensure_unlocked` re-reads
  `teams.json` and is called by `sync_team` and `fetch_only`, so refresh, `watch` panes and the CLI
  all skip a locked team. A locked repo URL cannot be changed. `Ctrl+D` asks `y`
  (`PromptKind::RepoDelete`), then `delete_team_repo` clears the URL and removes `repos/teamNN`
  under the team lock. The remote repository is never touched.
- Stale locks: a killed or crashed process left `repos/.lockN`, and every later sync of that team
  waited 60 s. `LockGuard` now writes its PID; `lock_is_stale` reclaims a lock whose process is gone
  (or an old empty one older than 60 s). Test `stale_lock_detection`.
- Launch warning: `hack-start.sh` printed "methods `max_total` and `slot_time` are never used" on
  every start (cargo replays warnings). Both methods were only used in tests and are deleted;
  `hack-start.sh` now builds with `--quiet`, so a launch prints nothing unless the build fails.
- Data note: team #01's repo link and clone in `bithack-2` were deleted at 05:41:12 from the
  user's own TUI (`a`, `Ctrl+D`, `y`), not by a test. The old URL is in
  `events/bithack-2/backups/2026-12-02_052242-001/teams.json`; not restored (waiting for the user).
- Commits pushed: `ce8b7ef` (speed, filter, DB sync, add repo, backups, F5), `a7dcf92` (`r` key,
  per-team refresh, stale locks). Not yet committed: `o`, lock/delete, warning fix.
- `cargo test`: 19 passed (added locked-repo and stale-lock tests, removed the slot-time test with
  the dead code).

### Files (later the same day)

`hackmgr.rs`, `src/backup.rs` (new), `src/dbsync.rs`, `src/judging.rs`, `src/views/{mod,teams,members,projects}.rs`,
`hack-start.sh`, `README.md`, `.gitignore`.

### Do not

- Do not test destructive keys (`Ctrl+D` delete) on a team whose repo belongs to the user; use a
  throwaway public repo on a test team and check `teams.json` against a copy afterwards.
- Do not kill a test tmux session while a sync runs without checking `repos/.lock*` afterwards
  (fixed now, but older binaries still leave locks).
- Do not run `hack-start.sh` on the user's default tmux server for testing; set a short
  `TMUX_TMPDIR` (socket paths over ~100 chars fail) and kill only that session.
- Do not read a child process's piped stdout only after it exits: `ls-remote` on big repos fills
  the pipe and hangs. Use `output()`.
- Do not `pkill -f` with a pattern that also matches your own shell command.

---

## Session 2026-11-28 (scoring, checklist, reports, team dashboard, audit)

### State found at start

- The build was broken. `src/agenda.rs` (checklist) and `src/report.rs` (text report) existed from an
  earlier session, but `hackmgr.rs` never declared them as modules, so `src/views/deadlines.rs`
  failed to compile.
- There is no git repository, so there is no history and no undo. Back up before big edits.

### 1. Terminal icons: no emoji

- `hackmgr.rs`: the list highlight symbol `▶` was replaced by `> `, because some terminals draw `▶`
  as a colour emoji. No real emoji were in the source.
- Allowed symbols: ASCII (`[x]`, `[+]`, `>`) and plain unicode that is not an emoji
  (`●`, `·`, `█`, `✓`, `✗`, box lines).

### 2. Point editing (Scores tab, key `4`)

Scoring rule, now in one place (`src/judging.rs`, `day_criteria`):

| Criterion | Day 1 | Day 2 |
|-----------|-------|-------|
| Presence (rubric index 0) | 0..5 | 0..5 |
| Participation (rubric index 3, stored as "Team Work" in old data) | 0..5 | 0..5 |
| Presentation (index 1) | - | 0..5 |
| Final result (index 2) | - | 0..5 |
| Day max | 10 | 20 |

The total is 30 points, shown as a percentage.

Files:
- `src/judging.rs`: added `PRESENCE`, `PRESENTATION`, `FINAL`, `PARTICIPATION`, `day_criteria`,
  `day_max`, `set_day`, `adjust` and `criteria_names`. Rewrote `total` and `weighted`. Fixed the old
  test, which expected 20 for Day 1, and added `point_editing_respects_day_and_lock`. The default
  rubric name "Team Work" is now "Participation" (new events only).
- `hackmgr.rs`: added `score_col` to `AppState` and the helper `start_score_prompt` (the prompt starts
  filled with the current values). New keys on the Scores tab: `c` picks a field, `+` / `-` changes
  one point, `e` types all points of the day. A locked day refuses edits.
- `src/views/scores.rs`: the edited column is marked with `>`, day maxima come from `day_max`, and
  the title shows the new keys.
- `src/views/mod.rs`: score prompt title per day, footer hints and help lines.

### 3. Deadlines: Thursday to Sunday checklist (key `5`)

- `src/agenda.rs`: added a module doc, `DAY_NAMES` and `day_heading(start, day)` (for example
  "Thursday 2026-11-26", counted from the event start). New default items are generic and all
  unticked. Added a test.
- `src/views/deadlines.rs`: rewritten. Today's day is marked with `*`, and the title shows `done/total`.
- `hackmgr.rs`: `mod agenda;` declared, the Deadlines row count comes from the checklist, and `Space`
  toggles an item.
- The data lives in `checklist.json` next to `teams.json`. It is created on first use, and you can
  edit it by hand.

### 4. One-key report

- `src/report.rs`: rewritten. Press `R` on any tab. Each press writes a new file:
  `<event dir>/reports/report-YYYYMMDD-HHMMSS.txt`. Old reports are kept.
- The report holds: event info, scoring rule, teams ranked by result with each criterion's points,
  and the checklist status per day.
- `hackmgr.rs`: `mod report;` declared and the global `R` key added.

### 5. Team dashboard redesign (Enter on a team)

- `src/views/mod.rs`: the two old team views (full screen and popup, about 330 lines) were replaced
  by one `draw_team`. It has a header, a KPI strip (members, commits, last activity, goals, pitch),
  a members table with contribution bars, the last 5 commits, goals next to judging and
  presentation, the 2 newest mentor notes, and a key bar. Added `commit_tag` and `section`, and
  removed `format_git_commits`.
- `hackmgr.rs`: team keys changed. `s` opens the score prompt, `p` launches the slides,
  `u` pulls (this used to be `p`), `f` fetches, and `L` / `P` still work.

### 6. Freeze and 150% CPU fixed

- Cause: the theme watcher in `run_tui` (`hackmgr.rs`) watched the whole `~/.config/hackmgr/`
  folder and reacted to every event, including plain reads. Each theme reload read the file, which
  created the next event, so the main loop never drew the screen or read keys.
- Fix: react only to modify or create events for `theme.toml`, and reload at most once per loop.
- CPU after the fix is about 50%. The rest comes from running `git` for every team on every frame
  (see open item 6 below).

### Audit 2026-11-28: open items, not fixed yet

1. The web admin API is open when the `ADMIN_SECRET` environment variable is not set
   (`web/app/api/teams/[id]/route.ts`).
2. The web app reads `events/<slug>/teams.json`, which does not exist for the current event, so it
   returns 500. The TUI falls back to the root `teams.json` (`web/lib/teams.ts`).
3. `EventChecklist::load` overwrites a `checklist.json` that has a typo with the defaults.
4. The `L` lock skips teams that have no score yet.
5. The `hackmgr score` CLI prints the wrong Day 1 total and ignores the lock.
6. `stats()` starts git processes for every team on every frame. Cache it for a few seconds.
7. About 8 Settings options do nothing (slot times, talk timer, weights, auto next, reveal, warning).
8. Editing the rubric in Settings breaks the fixed criterion positions.
9. `hack-start.sh` watches only teams 1 to 10. There are 11 teams.
10. Saving `teams.json` from the TUI drops unknown fields, such as `stack`.
11. 594 lines of `#[cfg(any())]` dead code in `hackmgr.rs`.
12. Hardcoded path to `sheets-sync.py` in `web/lib/sheets.ts`.
13. Unused web packages and components in `web/components/ui/`.

### Checked

- `cargo build --release` passes, with one known warning: `max_total` and `slot_time` are unused.
- `cargo test`: 13 passed.
- Driven in tmux with the release build: Scores editing, Deadlines toggle, `R` report, the team
  dashboard, and the freeze fix. The test files were deleted afterwards, and `judging.json` was left
  unchanged.

---

## Do

- Build and run the tests after every change: `cargo build --release && cargo test`.
- Test the TUI with the **release** build. The debug build is too slow while item 6 is open.
- Keep the scoring rule only in `src/judging.rs` (`day_criteria`, `total`, `day_max`). Views, the
  report and the CLI must call these, never re-add points by hand.
- Use ASCII or non-emoji unicode for icons.
- Load data with the existing helpers: `read_config`, `Judging::load`, `EventChecklist::load`,
  `load_mentor`, `stats`.
- Back up `judging.json`, `teams.json`, `mentor.json` and `checklist.json` before testing by hand.
  Testing writes to them. The code is in git now, but event data is not (`teams.json`, `events/`,
  `backups/` are ignored); restore data from `<event>/backups/<time>-NNN/`.
- Add new modules in `hackmgr.rs` with `#[path = "src/<file>.rs"] mod <name>;`, or they are not
  compiled.
- Write the date and the files changed into this log at the end of each session.

## Do not

- Do not add emoji to the TUI.
- Do not write scores while ignoring `locked`.
- Do not watch folders for every event kind. Filter by event type and file name.
- Do not run `git` or read files in a tight loop without caching.
- Do not change team repositories under `repos/`. The tool is read-only for them.
- Do not run `tmux kill-server`. It closes the user's own tmux sessions. Kill only the test session
  by name.
- Do not leave test output behind (`reports/`, `checklist.json` made by a test run).
- Do not commit secrets (`.env`, Google credentials, `ADMIN_SECRET`).
