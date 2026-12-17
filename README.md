# hackmgr

A terminal control room for running a hackathon. One Rust binary that tracks teams, members,
repositories, mentors, the event agenda and judging scores, with a 10-pane tmux "repo wall" next to it.
Built with [ratatui](https://ratatui.rs/).

![Dashboard](docs/screenshots/01-dashboard.png)

- **Read-only by design.** Team repositories are cloned, locked with blocking git hooks and a disabled
  push URL, and made read-only on disk. hackmgr never commits or pushes to them.
- **Seven tabs** (Dashboard, Members, Teams, Scores, Deadlines, Projects, Settings) plus a team
  dashboard, event picker, mentor queue and help overlay.
- **Judging built in.** Two-day rubric scoring, weighted results, day locking, live ranking, and
  one-key launch of each team's pitch deck.
- **Multiple events.** Each event has its own teams, repos, mentor notes, checklist and scores.
- **Full CLI.** Everything the TUI does can be scripted: add teams, sync repos, score, add notes.
- **Live registrations.** New accepted teams from the registration database (Supabase) show up
  on their own every 20 seconds. No restart, no manual export.
- **Read-only database access.** hackmgr only ever sends one `GET` to the registration database.
  It never writes there; everything it changes lives in its own local files.
- **Automatic backups.** Every event's data is snapshotted every 10 minutes (and before every
  database merge) into `<event>/backups/`, with a local mirror of the registrations.
- **Refresh in one key.** `F5` (or `Ctrl+R`) re-reads registrations and fetches every team repo,
  then reports new commits per team.
- **Add a repo in one key.** Press `a` on a team, paste its URL: hackmgr checks it is reachable,
  public and has commits, then clones it and starts tracking.
- **Searchable tables.** Press `/` on any table tab to filter rows as you type. Every table numbers
  its rows and shows the total (or "3 of 11" while filtering) in its top-right corner.
- **Light on the terminal.** Git reads are cached for a few seconds, so the 150 ms redraw loop stays
  cheap even with many team repos.
- **Six color themes**, accent and border controls, hot-reloading `theme.toml`.
- **Plain files.** All data is JSON next to the binary. No database, no server.

## Contents

- [Screenshots](#screenshots)
- [Requirements](#requirements)
- [Quick start](#quick-start)
- [The tabs](#the-tabs)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Command line](#command-line)
- [Events and data files](#events-and-data-files)
- [Live registrations (database sync)](#live-registrations-database-sync)
- [Adding a team repository](#adding-a-team-repository)
- [Backups](#backups)
- [Refreshing](#refreshing)
- [Read-only repositories](#read-only-repositories)
- [Judging and pitch decks](#judging-and-pitch-decks)
- [Themes](#themes)
- [Project layout](#project-layout)
- [Troubleshooting](#troubleshooting)

## Screenshots

| | |
|---|---|
| **Dashboard** — countdown, overview, timeline, readiness, team health, activity | **Team dashboard** — members, contributions, commits, goals, judging, mentor notes |
| ![Dashboard](docs/screenshots/01-dashboard.png) | ![Team dashboard](docs/screenshots/08-team-dashboard.png) |
| **Scores** — rubric scoring per day, weighted result and rank | **Deadlines** — the event checklist, day by day |
| ![Scores](docs/screenshots/04-scores.png) | ![Deadlines](docs/screenshots/05-deadlines.png) |
| **Members** — everyone ranked by authored commits | **Teams** — seat, members, repo, state, commits |
| ![Members](docs/screenshots/02-members.png) | ![Teams](docs/screenshots/03-teams.png) |
| **Projects** — project, stack, progress, repo | **Settings** — themes, accent, border, judging options, rules |
| ![Projects](docs/screenshots/06-projects.png) | ![Settings](docs/screenshots/07-settings.png) |
| **Event picker** (`e`) | **Mentor queue** (`m`) |
| ![Event picker](docs/screenshots/09-event-picker.png) | ![Mentor queue](docs/screenshots/10-mentor-queue.png) |
| **Help overlay** (`?`) | **Live filter** (`/`) — type to narrow any table |
| ![Help](docs/screenshots/11-help.png) | ![Filter](docs/screenshots/12-filter.png) |

## Requirements

- Rust (stable, edition 2024) and Cargo: https://rustup.rs
- git
- A truecolor terminal. Inside tmux add `set -as terminal-features ",*:RGB"` to `~/.tmux.conf`.
- Optional: tmux (for the repo wall), `gh` (for `fork --github`), a slide viewer such as
  LibreOffice (pitch decks open with `xdg-open` by default).

## Quick start

```bash
git clone <this repo> bithack && cd bithack
./hack-start.sh
```

`hack-start.sh` builds the release binary, creates `teams.json` if missing, clones every team repo
(`hackmgr setup`), and opens a tmux session `hackmgr` with two windows:

- `wall`: 10 tiled panes, each running `hackmgr watch <id>` (live log of one team's repo, re-synced every 45 s)
- `manager`: the TUI

Running it again re-attaches to the existing session.

Without tmux:

```bash
cargo build --release
./target/release/hackmgr          # opens the TUI (same as `hackmgr tui`)
```

hackmgr finds its data through `HACKMGR_ROOT`, falling back to the folder that holds `Cargo.toml`,
so you can run it from any directory.

## The tabs

Switch with `1`–`7`, `Tab` / `Shift+Tab`, `h` / `l` or the arrow keys.

### Filtering tables

On Members, Teams, Scores, Deadlines and Projects, press `/` and type. Rows narrow on every key,
matching case-insensitively anywhere in the row's data:

- Teams, Scores, Projects: team id (`#03`), name, project, seat, phone, repo, state (`stale`,
  `active`, ...) and member names or GitHub handles.
- Members: member name, GitHub handle, team id and name.
- Deadlines: day, time, title and `done` / `open`.

`Enter` keeps the filter and returns to normal keys (`Enter` again opens the highlighted row),
`↑` / `↓` move while typing, `Backspace` edits, `Esc` clears. Switching tabs clears the filter. The top bar shows the event,
its status (upcoming, live, closed), the theme and the clock. The footer always lists the keys for the
current screen.

### 1 Dashboard

| Panel | What it shows |
|---|---|
| Time to kickoff / deadline | Countdown, current phase, percent elapsed, hard stop time |
| Overview | Teams registered, repos linked, members, mentors online, each with a bar |
| Event timeline | Kickoff to deadline split by day with a "now" marker, plus today's agenda |
| Readiness | Checklist with percent: rules published, teams registered, repos linked, mentors, seats, wall tested |
| Team health & activity radar | Every team with commit count and colored state |
| Mentors | Who is on the floor |
| Activity | Latest registrations and commits |

### 2 Members

Every participant ranked by authored commits, then by latest commit. Authors are matched to members
by name or GitHub handle, case-insensitively. `Enter` opens the member's team.

### 3 Teams

Number, name, seat, members out of the maximum, repo, state and commit count. `Enter` opens the
**team dashboard**: project, leader and phone, members with per-person contribution bars, recent
commits, project goals, judging totals, slide status and mentor notes. From there you can toggle
goals, add goals and notes, flag the team for a mentor, score it, open its pitch deck, and
fetch / pull / copy its repo.

### 4 Scores

The judging board for the selected day: Presence (members present / marked over all nights, plus how
many girls and boys were out), Validation, PowerPoint, Creativity, day total, result and rank (top three
are starred). The result is 25% for each of the four. Score with `c` (pick column) and
`+` / `-`, or `e` to type all points for a team at once. `L` locks the day, `d` switches day. See
[Judging](#judging-and-pitch-decks).

### 5 Deadlines

The event checklist from `checklist.json`, grouped by day with time, title and status
(open, today, done). `Space` ticks an item off.

### 6 Projects

Event, team, repo URL, seat, state and commit count. `a` adds or replaces the selected team's
repository (see [Adding a team repository](#adding-a-team-repository)).

### 7 Settings

- **Theme**: six palettes with swatches. `j` / `k` to browse, `Enter` to save.
- **Controls**: accent color (`a`) and border style (`b`).
- **Event & judging options**: day labels, dates, slot and talk lengths, weights, rubric, slides
  folder, viewer command and toggles. `Space` toggles, `o` edits.
- **Event rules**: the rulebook shown to everyone. `r` adds a rule.

### Overlays

| Screen | Open with | What it is |
|---|---|---|
| Event picker | `e` on Dashboard | All events with dates, team count, status, goals and mentor needs. `Enter` switches, `c` creates. |
| Mentor queue | `m` on Dashboard | Teams sorted by need: flagged first, then by goal progress. `Enter` opens the team. |
| Help | `?` | Key reference. |

### Team states

| State | Color | Meaning |
|---|---|---|
| READY | green | Before kickoff: repo linked and members listed |
| NO MEMBERS | yellow | Before kickoff: repo linked but no members |
| NO REPO | red | No repo URL |
| ACTIVE | green | Live: last commit under 1 hour ago |
| OK | green | Live: last commit within the stale limit |
| STALE | red | Live: no recent commit |
| NO COMMITS | yellow | Live: repo linked but no commits found |

## Keyboard shortcuts

### Everywhere

| Key | Action |
|---|---|
| `1`–`7`, `Tab`, `Shift+Tab`, `h`, `l`, `←` `→` | Switch tab |
| `j`, `k`, `↑` `↓` | Move selection |
| `g`, `G` | First / last row |
| `/` | Filter the table (Members, Teams, Scores, Deadlines, Projects) |
| `Enter` | Open details (team dashboard, event, queue entry) |
| `o` | Open the selected team's repo in the default browser (not in Settings) |
| `r` | Refresh the selected team's repo (Teams, Projects, Scores, Members, team dashboard); elsewhere refresh everything |
| `R`, `F5`, `Ctrl+R` | Refresh everything: re-read registrations and fetch every team repo, report new commits |
| `t` | Next theme (saved) |
| `x` | Save a text report to `<event>/reports/` |
| `?` | Help |
| `Esc`, `Backspace` | Close overlay / go back |
| `q` | Quit |

### Per screen

| Screen | Keys |
|---|---|
| Dashboard | `e` event picker · `m` mentor queue · `c` create event |
| Teams, Scores | `P` launch the selected team's pitch deck |
| Teams | `e` edit the selected team · `n` new team · `M` add a member · `D` delete the selected team (confirm with `y`) |
| Teams, Projects | `a` add or replace the selected team's repo URL (tested before saving); in that prompt `Ctrl+L` lock/unlock, `Ctrl+D` delete |
| Scores | `d` switch day · `c` next rubric field · `+` / `-` add or remove a point · `e` type all points · `L` lock / unlock the day |
| Deadlines | `Space` toggle checklist item |
| Presence (tab 8) | `p` / `Enter` present · `w` went home · `a` absent · `Space` cycle · `Backspace` clear · `P` whole team present · `f` girl · `b` boy · `n` / `N` next / previous night |
| Settings | `j` / `k` theme · `Enter` save theme · `a` accent · `b` border · `↑` / `↓` option · `Space` toggle option · `o` edit option · `r` add rule |
| Team dashboard | `r` refresh this team (fetch, new commits) · `R` refresh everything · `e` edit team · `M` add member · `o` open repo in browser · `↑` / `↓` goal · `Space` toggle goal · `g` add goal · `n` add note · `m` flag for mentor · `s` score · `p` pitch deck · `f` fetch · `u` pull · `k` local writable copy · `Esc` close |
| Event picker | `Enter` switch · `c` create · `m` mentor queue · `r` fetch all · `f` / `p` / `k` fetch, pull, copy |

## Command line

Every command takes `--event <slug>` to target an event other than the active one.

```text
hackmgr [--event <slug>] [COMMAND]
```

| Command | What it does |
|---|---|
| *(none)*, `tui` | Open the TUI |
| `init` | Create an empty `teams.json` |
| `event create <slug> --name <n> --start "YYYY-MM-DD HH:MM" --deadline "YYYY-MM-DD HH:MM"` | Create an event |
| `event list` | List events (`*` marks the active one) |
| `event use <slug>` | Make an event active (saved in `.active-event`) |
| `team <id> [--name N] [--repo URL] [--phone P]` | Edit a team |
| `member <id> <name> [--github handle]` | Add a member (max 4) |
| `setup` | Clone and lock every team repo |
| `sync [id]` | Re-sync one or all repos to the remote default branch |
| `fetch [id]` | Fetch refs only |
| `pull [id]` | Same as `sync` |
| `fork [id] [--github]` | Writable local copy in `events/<slug>/forks/teamNN` (`--github` also forks on GitHub via `gh`) |
| `status` | One-shot table of all teams |
| `watch <id> [--every 45]` | Live log of one team, used by the repo wall |
| `ids` | Print team ids |
| `goal <id> add\|done\|undo <text-or-index>` | Manage a team's goals |
| `note <id> <text>` | Add a mentor note |
| `flag <id>` | Toggle "needs mentor" |
| `queue` | Print the mentor queue |
| `present <id>` | Open the team's pitch deck |
| `score <id> [--day 1] <points...>` | Record scores: day 1 `validation`, day 2 `powerpoint creativity` |
| `backup` | Snapshot the event's data files into `<event>/backups/` now |

Example `status` output:

```text
$ hackmgr status
BitHack 2026 Grand Finale  |  SUBMISSION CLOSED

 # TEAM             STATE        COM  THU  FRI  SAT    LAST  LAST MESSAGE
 1 Nova             STALE         20    6   11    3      1d  chore: finalize v1.0 release bundle for final judg
 2 CSA              STALE         20    6   11    3      1d  chore: finalize v1.0 release bundle for final judg
 ...
```

## Events and data files

The active event is stored in `.active-event`. An event lives in `events/<slug>/`; if that folder has
no `teams.json`, the project root is used instead (the root holds the main event).

```
<event dir>/
  teams.json       event settings, rules and teams          (required)
  judging.json     judging days, weights, rubric, scores   (created on first score)
  checklist.json   agenda checklist for the Deadlines tab
  mentor.json      goals, notes and mentor flags per team
  slides/          pitch decks: teamNN*.pptx / teamNN*.pdf
  repos/teamNN/    read-only clone per team
  hooks/           blocking git hooks shared by all clones
  reports/         text reports saved with x
```

### teams.json

```json
{
  "event": "BitHack 2026 Grand Finale",
  "start": "2026-11-26 09:00",
  "deadline": "2026-11-28 04:09",
  "days": ["4", "5", "6"],
  "fetch_every_sec": 30,
  "theme": "cyan",
  "db_sync": true,
  "rules": [
    "All source code must be pushed to origin/main prior to the deadline."
  ],
  "teams": [
    {
      "id": 1,
      "name": "Nova",
      "project": "Drone search and rescue",
      "repo": "https://github.com/org/team01-project",
      "seat": "A1",
      "phone": "+000 000 00 00 00",
      "members": [
        { "name": "Sara", "github": "sara-dev" },
        { "name": "Yacine", "github": "yacine" }
      ]
    }
  ]
}
```

- `id` decides the clone folder: id 3 reads `repos/team03`.
- The first member is shown as team leader. A team holds at most 4 members.
- Times use the computer's local timezone.

### checklist.json

```json
{ "items": [
  { "id": 0, "day_idx": 0, "day_name": "Thursday", "time": "09:00",
    "title": "Registration and check-in", "done": false }
] }
```

### mentor.json

Keyed by team id. Written by the team dashboard and by `goal`, `note` and `flag`.

```json
{ "1": {
  "goals": [ { "t": "Build ROS2 telemetry node", "done": true } ],
  "notes": [ { "ts": "Thu 16:30", "text": "Hardware verified." } ]
} }
```

## Live registrations (database sync)

**hackmgr never modifies the database.** The only request it can make is a `GET` of accepted
teams (no body, no other method; a unit test checks this). Everything hackmgr changes, such as repos,
scores, notes and the merged team list, lives in its own local files, backed up automatically
(see [Backups](#backups)). If you want a database you can write to, create your own; the registration
database stays read-only.

Teams register on the website, which stores them in Supabase (`teams` and `team_members`). With
`"db_sync": true` in an event's `teams.json`, the TUI pulls **accepted** teams every 20 seconds and
merges them into that file:

- New accepted teams get the next free team number and appear in every tab right away. The status
  line says `✓ 2 new teams from registrations: Sigma, Sunset`.
- Known teams (matched by database id, or by name the first time) only gain what is missing:
  people not listed yet are appended, and an empty name or leader phone is filled in.
- Nothing you entered is ever overwritten: team name, members, phone, team number, repo, seat,
  project and GitHub handles. Teams edited in the TUI (`"edited": true`) are skipped entirely.
- Teams are never deleted locally, even if they disappear from the database.

The top bar shows `● DB live · 12s` (time since the last successful sync) or `● DB offline`.
`F5` polls right away instead of waiting for the next 20 seconds. Each reply is also saved as
`<event>/backups/registrations-latest.json`, so you keep a local copy of the registrations even if
the database goes away.
Turn sync on only for the event the database belongs to; it is off by default.

Credentials are read from the environment, then `.env`, then `web/.env.local`:

```bash
NEXT_PUBLIC_SUPABASE_URL=https://<project>.supabase.co   # or SUPABASE_URL
SUPABASE_SECRET_KEY=<server key>                          # or SUPABASE_SERVICE_ROLE_KEY
```

Requests go through `curl` (https only), and the key is passed on stdin so it never shows in the
process list. The server key is needed because the tables are not readable with the public key.
Keep `.env` out of git (it is in `.gitignore`).

## Adding a team repository

On **Projects** or **Teams**, select a team and press `a`, then paste the URL and press `Enter`.
`github.com/owner/repo`, `https://…`, a trailing `.git` or `/` are all accepted.

hackmgr then checks, in the background (the UI keeps working, with a spinner in the footer):

1. **Format**: an https URL, `owner/repo` for GitHub. SSH URLs are refused (they need keys).
2. **Not taken**: no other team already uses it.
3. **Public**: `git ls-remote` answers without any credentials (your saved logins are ignored).
4. **Has commits**: at least one branch exists.

On success it clones the repo read-only into `repos/teamNN`, saves the URL, and reports:

```text
✓ #22 cothink: repo connected · public · default branch main · 3 branches · 12 commits · tracking commits
```

On failure the reason is shown in red, for example `repository is private or does not exist; ask
the team to make it public`, and nothing is saved. A bad URL keeps the prompt open to fix it.

### Lock or delete a team's repo

Press `a` on the team, then:

| Key | Effect |
|---|---|
| `Ctrl+L` | **Lock**: freeze the team's commits. No fetch or sync for that team anywhere (refresh, `r`, the tmux wall, `hackmgr sync/fetch`), so its commit count stays where it was, e.g. at the deadline. The team shows `· locked` in Teams and Projects and `LOCKED <time>` in its dashboard. `Ctrl+L` again unlocks. |
| `Ctrl+D` | **Delete**: asks for `y`, then clears the repo URL and removes hackmgr's local copy in `repos/teamNN`. The team's GitHub repository is never touched. |

The lock is stored as `"locked_at": "2026-12-02 14:00"` on the team in `teams.json`; a locked repo's
URL cannot be changed until it is unlocked.

## Backups

While the TUI runs, hackmgr snapshots the selected event's data every 10 minutes, at startup, and
right before a database merge rewrites `teams.json`:

```
<event dir>/backups/
  2026-12-02_052034-001/        one folder per snapshot
    teams.json  judging.json  mentor.json  checklist.json  registrations-latest.json
  registrations-latest.json     last reply from the registration database
```

- A snapshot is only made when something changed since the previous one.
- The newest 60 snapshots are kept; older ones are deleted.
- `hackmgr backup` makes one by hand.
- To restore, copy the files you need from a snapshot folder back into the event folder.
- `backups/` is in `.gitignore`: it holds participants' personal data.

## Refreshing

`R`, `F5` or `Ctrl+R` from any screen (or `r` where no team is selected; Settings `r` adds a rule):

1. Re-polls the registration database immediately.
2. Fetches and syncs every team repo that has a URL (in the background, spinner in the footer).
3. Reports the result, for example `✓ refreshed 11 repos · 5 new commits (Nova +3, ATLAS +2)`,
   or which teams failed.

`r` on a selected team fetches only that team's repo.

Git reads are cached for 5 seconds; a refresh clears the cache, so every screen shows the new
commits right away. The tmux repo wall (`hackmgr watch`) keeps syncing on its own every 45 seconds.

## Mentors

An event's mentors are a `"mentors"` list in its `teams.json`, for example
`"mentors": ["Sara Daas", "Asma Chebli"]`. They show on the dashboard (Mentors panel before the
event goes live, and the "Mentors confirmed" readiness row). Edit the list in `teams.json`.

## Editing teams

- `e` (Teams tab or team dashboard) opens the team editor: a table with name, project, seat,
  leader phone, repo, and each member's name and GitHub handle. `↑` / `↓` move, `Enter` edits
  the row in place, `a` adds a member, `d` deletes the member on that row (or clears an optional
  field), `Esc` closes. Enter on Repo opens the usual tested repo prompt.
- `n` (Teams tab) creates a team with the next free id and opens the editor.
- `M` (Teams tab or team dashboard) adds a member (`Name` or `Name, github`).
- The registration database sync is add-only: it adds new teams, appends people the team does
  not list yet, and fills an empty name or phone. It never overwrites or removes anything you
  typed, in the TUI, the CLI or `teams.json` by hand. Repo, seat, project and GitHub handles are
  never touched.
- Any edit in the TUI also marks the team `"edited": true`, and the sync then skips that team
  completely, so a member you deleted is not added back. Delete members in the TUI editor
  (deleting one by hand in `teams.json` lets the sync add them again).
- `D` (Teams tab) deletes a team after a `y` confirmation. A backup is taken first; the team
  moves to `deleted_teams` in `teams.json`, so the database sync does not re-add it and its id
  is never reused. Its repo copy, mentor notes and scores stay on disk.
- The team dashboard's recent commits show the commit time (`HH:MM`, local time).

## Read-only repositories

`setup` / `sync` clone each team repo into `repos/teamNN` and then lock it:

1. `core.hooksPath` points to `hooks/`, where `pre-commit`, `commit-msg`, `pre-merge-commit` and
   `pre-push` all exit with `hackmgr: read-only checkout`.
2. The push URL is set to `DISABLED_READ_ONLY`.
3. The working tree is made read-only on disk.

Syncing unlocks the tree, resets it to the remote default branch, and locks it again. To experiment
with a team's code, use `k` in the team dashboard or `hackmgr fork <id>`: it makes a separate
writable copy under `events/<slug>/forks/`.

For real enforcement on private repositories, clone with a read-only token.

## Judging and pitch decks

`judging.json` defines two judging days, each with its own rubric fields, slot length and talk timer:

```json
{
  "days": [
    { "label": "Interviews",    "date": "2026-11-27", "start": "14:00", "slot_min": 20, "talk_min": 15 },
    { "label": "Presentations", "date": "2026-11-28", "start": "04:30", "slot_min": 10, "talk_min": 5 }
  ],
  "weights": [40, 60],
  "rubric": [
    { "name": "Presence", "max": 5 }, { "name": "Validation", "max": 5 },
    { "name": "PowerPoint", "max": 5 }, { "name": "Creativity", "max": 5 }
  ],
  "slides_dir": "slides",
  "viewer": "xdg-open",
  "require_pdf": true,
  "auto_next": true,
  "reveal": true,
  "warn_sec": 60
}
```

- Presence is not typed: it comes from the night roll calls on the Presence tab, stored in
  `judging.json` under `presence` (marks per night and member, and each member's gender). Went home
  and absent both count as not present for boys. Girls are allowed to be away: a girl not present is
  left out of the count (an all-girl team keeps full presence). `presence.labels` names a roll call
  (e.g. `"3": "Day 3 morning (Dec 5)"`); unnamed ones show as Night N.
- Day 1 scores Validation; day 2 scores PowerPoint and Creativity. The result gives each rubric item
  an equal share (25% each); `weights` is no longer used.
- `L` locks a day so no score changes by accident. With `auto_next`, the cursor moves to the next team.
- `reveal` shows the leaderboard rank column.
- Pitch decks go in `slides/` named `teamNN_*.pptx` (or `.ppt`, `.odp`) with a `teamNN_*.pdf` backup. `P` / `p` opens the
  deck with `viewer`; the team dashboard warns when the PDF backup is missing and `require_pdf` is on.
- All of these can be edited live in **Settings**.

`x` writes a plain-text report (teams, scores, ranking, checklist) to `<event>/reports/`, with a
timestamp so older reports are kept.

## Themes

Built in: `tokyo-night`, `catppuccin`, `gruvbox`, `nord`, `dracula`, `solarized-light`.

Theme settings live in `~/.config/hackmgr/theme.toml`. The UI saves it when you change something,
and the app reloads it when you edit the file. A broken file keeps the current theme and shows the error.

```toml
[theme]
name   = "nord"
border = "rounded"     # rounded | plain | double
accent = "#7aa2f7"     # optional, empty = theme default

[colors]               # optional overrides
ok = "#a6e3a1"
```

Color keys: `bg bg2 fg dim border accent accent2 ok warn err sel`. Every widget reads from these,
so one override changes the whole UI.

## Project layout

```
bithack/
  hackmgr.rs          entry point: CLI, data loading, git sync, key handling
  hack-start.sh       build, setup and launch the tmux session
  Cargo.toml
  src/
    agenda.rs         checklist.json (Deadlines tab)
    judging.rs        judging.json: rubric, days, weights, scoring, slides
    report.rs         plain-text event report (R)
    theme.rs          palettes, theme.toml load/save, hot reload
    views/            one file per screen + shared drawing in mod.rs
    widgets/          panel, bar, chip, countdown
  events/<slug>/      data for additional events
  docs/screenshots/   images used in this README
  sheets-sync.py      optional: push a team's repo URL to a Google Sheet
  web/                companion Next.js web dashboard
```

### Google Sheets sync (optional)

```bash
SHEET_ID=... GOOGLE_CREDENTIALS_PATH=creds.json ./sheets-sync.py <team_id> <repo_url>
```

Finds the row whose column A matches the team and writes the repo URL into column E.
Without `SHEET_ID` it exits quietly.

## Troubleshooting

| Problem | Fix |
|---|---|
| No teams shown | Check the active event (`hackmgr event list`) and that its `teams.json` parses |
| Every team shows NO COMMITS while live | Repos not cloned yet: run `hackmgr setup` |
| `hackmgr: read-only checkout` when committing | Working as intended. Use `hackmgr fork <id>` for a writable copy |
| `no slide files found` | Put `teamNN_*.pptx` / `.pdf` in the event's `slides/` folder |
| Countdown off by an hour | Times use the system timezone |
| Colors look washed out in tmux | Add the `terminal-features ",*:RGB"` line and restart tmux |
| `Terminal is too small for the 10-pane wall` | Enlarge the terminal and run `hack-start.sh` again |
| Theme did not change | Look for the error line in Settings, fix the TOML and save |

## Built with

[ratatui](https://ratatui.rs/) · [crossterm](https://docs.rs/crossterm) · [clap](https://docs.rs/clap) ·
[chrono](https://docs.rs/chrono) · [notify](https://docs.rs/notify) · [serde](https://serde.rs/) ·
[toml](https://docs.rs/toml)
