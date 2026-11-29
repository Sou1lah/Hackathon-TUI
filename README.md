# hackmgr

A read-only terminal dashboard for running a hackathon: track teams, members, repos, deadlines and
progress in one place, with themes you can switch in a keypress. Built with Rust and
[ratatui](https://ratatui.rs/).

- Watches up to ~10 team repositories **without ever editing them** (it only reads local git state).
- Six tabs: Dashboard, Members, Teams, Deadlines, Projects, Settings, plus an event picker.
- Six built-in color themes, accent and border controls, and a hot-reloading `theme.toml`.
- Plain-file data: `teams.json` for teams and members, optional `rules.md` for the event settings.

## Screenshots

**Dashboard before kickoff** (countdown, overview, timeline, readiness, team health)

![Dashboard before kickoff](01-dashboard-upcoming.png)

**Settings** (theme preview, accent and border controls)

![Settings](05-settings.png)

## Requirements

- Rust (stable) and Cargo: https://rustup.rs
- git
- A truecolor terminal. Inside tmux add this to `~/.tmux.conf`: `set -as terminal-features ",*:RGB"`
- Optional: tmux, to run the 10-pane repo wall next to the dashboard

## Install and run

```bash
cd ~/Projects/bithack
cargo build --release
cargo run            # or ./target/release/hackmgr
```

Run it from the project folder: `teams.json`, `rules.md` and `repos/` are read relative to the current directory.

## Project layout

```
bithack/
  hackmgr.rs            entry point: data loading, key handling, top bar, tab bar, footer, help
  Cargo.toml            [[bin]] name = "hackmgr", path = "hackmgr.rs"
  teams.json            teams and members (see schema below)
  events/<slug>/        isolated data for additional events
  rules.md              optional event settings (TOML front matter + Markdown rules)
  hack-start.sh         your launcher script
  repos/teamNN/         one read-only clone per team (team01 ... team10)
  src/
    theme.rs            palettes, theme.toml load/save, hot reload
    widgets/            panel, bar, chip, countdown
    views/              dashboard, members, teams, deadlines, projects, settings, events
  01-dashboard-upcoming.png dashboard screenshot
  05-settings.png          settings screenshot
```

## Data files

### teams.json

```json
{
  "teams": [
    {
      "id": 1,
      "name": "Falcons",
      "repo": "https://github.com/falcons/app",
      "seat": "A1",
      "project": "Campus Map",
      "stack": "React",
      "members": [
        { "name": "Sara", "github": "sara-dev" },
        { "name": "Yacine", "github": "yacine" }
      ]
    }
  ]
}
```

- `id` and `name` are required in practice. `id` decides the clone folder: id 3 reads `repos/team03`.
- `repo`, `seat`, `project`, `stack` and `members` are optional.
- The first member listed is shown as the team leader.
- If the file is missing or cannot be parsed, the app starts with no teams.

### rules.md (optional)

Settings go in TOML between two `+++` lines. Everything after is the human-readable rulebook.

```markdown
+++
name = "BitHack 2026"
slug = "bithack-2026"

[schedule]
start    = "2026-11-26 09:00"
deadline = "2026-11-28 14:00"

[teams]
max_teams   = 10
max_members = 4

[repos]
stale_after_hours = 3
+++

# BitHack 2026 rules

1. Teams of 1 to 4 members. One repository per team.
2. All code must be committed after the start time.
```

| Key                           | Default                             | Used for                                                |
| ----------------------------- | ----------------------------------- | ------------------------------------------------------- |
| `name`                        | `Bithack`                           | Chip in the top bar, events screen                      |
| `slug`                        | `hackathon`                         | Events screen, top bar                                  |
| `schedule.start` / `deadline` | 2026-11-26 09:00 / 2026-11-28 14:00 | Countdown, timeline, deadlines, live or upcoming status |
| `teams.max_teams`             | 10                                  | Overview cards, readiness checklist                     |
| `teams.max_members`           | 4                                   | Members column, readiness checklist                     |
| `repos.stale_after_hours`     | 3                                   | When a team turns STALE                                 |

Times use the computer's local timezone (a `timezone` key is not read by this version).

## Repository admin actions

The configured team repositories are treated as read-only: the app never commits or pushes to
them. From a team's dashboard, `f` fetches refs and `p` syncs its local mirror to the remote
default branch. `k` creates a **local-only** writable copy at
`events/<event-slug>/forks/teamNN`; it does not create a GitHub fork. The local mirror is kept
read-only after synchronization. Pressing `r` re-reads the current local state.

To refresh all local mirrors outside the UI:

```bash
for d in repos/team*; do
  git -C "$d" fetch --all --prune --quiet
  git -C "$d" remote set-head origin -a >/dev/null
done
```

- For clones you must not edit by accident: `git -C repos/team01 remote set-url --push origin DISABLED`
  and `chmod -R a-w` the working tree. For real enforcement on private repos, use a read-only token.
- Run the fetch loop every minute or so, for example `watch -n 60 ./fetch.sh` in a tmux pane.

## The tabs

### 1 Dashboard

| Panel                      | What it shows                                                                              |
| -------------------------- | ------------------------------------------------------------------------------------------ |
| Time to kickoff / deadline | Countdown to the start, then to the submission deadline, plus percent of the event elapsed |
| Overview                   | Teams registered, members, repos linked, seats set, each with a bar                        |
| Event timeline             | One bar from kickoff to deadline split by day, with a "now" marker                         |
| Readiness                  | Checklist and completion percent (below)                                                   |
| Team health                | Every team with a colored state (below)                                                    |
| Activity                   | Latest commit message per team, newest first                                               |

### 2 Members

Members are ranked by authored commit count, then by their latest matching commit. Author names
and GitHub handles are matched case-insensitively; members without a matching author appear
unranked with zero commits. Press Enter on a member to open their team's dashboard.

### 3 Teams

Number, name, seat, members out of the maximum (red if over, yellow if empty), repo (linked or missing),
state and commit count.

### 4 Deadlines

Milestones derived from the schedule: registration closes (15h before start), kickoff, repos must be public (+1h),
freeze (deadline -2h), submission deadline, judging (+1h). Each is marked done, next or later.

### 5 Projects

Project name, team, stack, a progress bar (commits out of 40) and the repo URL.

### 6 Settings

Theme list with color swatches, accent and border controls, and a preview of `theme.toml`.

### Event picker (`e`)

One row per event: slug, name, start, deadline, teams, status (upcoming, live,
closed), goals bar and needs. From the Dashboard, press `e`, move to an event,
then press Enter to select it and return to the Dashboard. The selection is
saved in `.active-event`. Members, Teams, Deadlines, Projects, and the mentor
queue show only the selected event. Press Enter on the Dashboard to open the
selected event's teams; Enter on a team, member, or project opens a centered team dashboard with
per-member contributions, recent commits, goals, and mentor notes. Its `f`, `p`, and `k` actions
fetch, sync, or save a local copy; Esc closes it.

## State legend

| State      | Color  | Meaning                                         |
| ---------- | ------ | ----------------------------------------------- |
| READY      | green  | Before kickoff: repo linked and members listed  |
| NO MEMBERS | yellow | Before kickoff: repo linked but no members      |
| NO REPO    | red    | No repo URL in `teams.json`                     |
| ACTIVE     | green  | Live: last commit under 1 hour ago              |
| OK         | green  | Live: last commit under the stale limit         |
| STALE      | red    | Live: no commit for `stale_after_hours` or more |
| NO COMMITS | yellow | Live: repo linked but no commits found          |

## Readiness checklist

| Item                    | Done when                                           |
| ----------------------- | --------------------------------------------------- |
| Rules published         | `rules.md` exists                                   |
| Teams registered        | Team count reaches `max_teams`                      |
| Repos linked            | Every team has a repo URL (missing teams are named) |
| Seats assigned          | Every team has a seat                               |
| Team size               | No team exceeds `max_members`                       |
| Stale teams (live only) | No team is STALE                                    |

`[x]` done, `[~]` pending, `[!]` blocked. The percent is done items divided by all items.

## Keyboard shortcuts

| Key                                                         | Action                                            |
| ----------------------------------------------------------- | ------------------------------------------------- |
| `1` to `6`, `Tab`, `Shift+Tab`, `h`, `l`, arrows left/right | Switch tab                                        |
| `j`, `k`, arrows up/down                                    | Move selection (in Settings: change theme)        |
| `g`, `G`                                                    | First or last row                                 |
| `t`                                                         | Next theme (saved)                                |
| `a`, `b`                                                    | Settings only: cycle accent, cycle border style   |
| `e`                                                         | Open the event picker from Dashboard              |
| `Enter`                                                     | Select in event picker; open details on Dashboard |
| `Enter`                                                     | Open team dashboard from Members, Teams, or Projects |
| `f`, `p`, `k`                                               | Team dashboard: fetch, sync, create local copy    |
| `r`                                                         | Re-read local git state                           |
| `?`                                                         | Help overlay                                      |
| `Esc`                                                       | Close help or events                              |
| `q`                                                         | Quit                                              |

`m` opens the mentor queue for the selected event; `c` creates an event.

## Themes

Built in: `tokyo-night`, `catppuccin`, `gruvbox`, `nord`, `dracula`, `solarized-light`.

Settings are stored in `~/.config/hackmgr/theme.toml`. The app saves it when you change something in the UI, and it
reloads automatically when you edit and save the file. A broken file keeps the current theme and shows an error.

```toml
[theme]
name   = "nord"
border = "rounded"     # rounded | plain | double
accent = "#7aa2f7"     # optional, empty = theme default

[colors]               # optional overrides
ok = "#a6e3a1"
```

Color keys: `bg bg2 fg dim border accent accent2 ok warn err sel`. Every widget takes its colors from these, so a
single override changes the whole UI.

## tmux

- Keep the dashboard in one window and the repo fetch loop in another.
- A pane per team can run `watch -n 30 'git -C repos/team01 log -8 --format="%h %an: %s" origin/HEAD'`.
- Truecolor must be enabled (see Requirements) or the themes will look washed out.

## Troubleshooting

| Problem                                | Fix                                                                            |
| -------------------------------------- | ------------------------------------------------------------------------------ |
| No teams shown                         | Check `teams.json` is in the folder you run from and matches the schema        |
| Every team shows NO COMMITS while live | Clones are missing or not fetched: check `repos/teamNN` and run the fetch loop |
| Countdown is off by an hour            | Times use the system timezone, adjust `rules.md` or the OS setting             |
| Colors look wrong in tmux              | Add the `terminal-features ",*:RGB"` line and restart tmux                     |
| Theme did not change                   | Look for the error line in Settings, fix the TOML and save again               |

## Status and roadmap

First version of this UI. Not done yet: importing registrations from the
registration backend and reading `schedule.timezone`.

## Resources

- ratatui: https://ratatui.rs/ and https://docs.rs/ratatui
- TOML: https://toml.io
- chrono: https://docs.rs/chrono
- tmux wiki: https://github.com/tmux/tmux/wiki
- Palettes: https://github.com/catppuccin/catppuccin, https://www.nordtheme.com/, https://github.com/folke/tokyonight.nvim, https://draculatheme.com/
- GitHub fine-grained tokens: https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens
# Hackathon-TUI
