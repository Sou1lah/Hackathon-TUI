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
| **Help overlay** (`?`) | |
| ![Help](docs/screenshots/11-help.png) | |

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

Switch with `1`–`7`, `Tab` / `Shift+Tab`, `h` / `l` or the arrow keys. The top bar shows the event,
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

The judging board for the selected day. Columns follow the rubric in `judging.json`, then day total,
both day totals, weighted result and rank (top three are starred). Score with `c` (pick column) and
`+` / `-`, or `e` to type all points for a team at once. `L` locks the day, `d` switches day. See
[Judging](#judging-and-pitch-decks).

### 5 Deadlines

The event checklist from `checklist.json`, grouped by day with time, title and status
(open, today, done). `Space` ticks an item off.

### 6 Projects

Project name, team, stack, a progress bar and the repo URL.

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
| `Enter` | Open details (team dashboard, event, queue entry) |
| `t` | Next theme (saved) |
| `R` | Save a text report to `<event>/reports/` |
| `?` | Help |
| `Esc`, `Backspace` | Close overlay / go back |
| `q` | Quit |

### Per screen

| Screen | Keys |
|---|---|
| Dashboard | `e` event picker · `m` mentor queue · `c` create event |
| Teams, Scores | `P` launch the selected team's pitch deck |
| Scores | `d` switch day · `c` next rubric field · `+` / `-` add or remove a point · `e` type all points · `L` lock / unlock the day |
| Deadlines | `Space` toggle checklist item |
| Settings | `j` / `k` theme · `Enter` save theme · `a` accent · `b` border · `↑` / `↓` option · `Space` toggle option · `o` edit option · `r` add rule |
| Team dashboard | `↑` / `↓` goal · `Space` toggle goal · `g` add goal · `n` add note · `m` flag for mentor · `s` score · `p` pitch deck · `f` fetch · `u` pull · `k` local writable copy · `Esc` close |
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
| `score <id> [--day 1] --presence N --presentation N --project N --teamwork N` | Record scores |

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
  reports/         text reports saved with R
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
    { "name": "Presence", "max": 5 }, { "name": "Presentation", "max": 5 },
    { "name": "Final Project", "max": 5 }, { "name": "Team Work", "max": 5 }
  ],
  "slides_dir": "slides",
  "viewer": "xdg-open",
  "require_pdf": true,
  "auto_next": true,
  "reveal": true,
  "warn_sec": 60
}
```

- Day 1 scores the first two rubric fields (presence, participation); day 2 scores all four.
  The result is the weighted sum of both days (40 / 60 by default).
- `L` locks a day so no score changes by accident. With `auto_next`, the cursor moves to the next team.
- `reveal` shows the leaderboard rank column.
- Pitch decks go in `slides/` named `teamNN_*.pptx` (or `.ppt`, `.odp`) with a `teamNN_*.pdf` backup. `P` / `p` opens the
  deck with `viewer`; the team dashboard warns when the PDF backup is missing and `require_pdf` is on.
- All of these can be edited live in **Settings**.

`R` writes a plain-text report (teams, scores, ranking, checklist) to `<event>/reports/`, with a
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
