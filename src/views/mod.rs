use super::*;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{
        Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap,
    },
};
use widgets::{bar::text_bar, chip::chip, countdown::format_countdown, panel::panel};

mod dashboard;
mod deadlines;
mod events;
mod members;
mod presence;
mod projects;
mod scores;
mod settings;
mod teams;

pub fn current_anim_frame(rate_ms: u64, frame_count: usize) -> usize {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    ((millis / rate_ms) % frame_count.max(1) as u64) as usize
}

const TABS: [(&str, UiScreen); 8] = [
    ("Dashboard", UiScreen::Dashboard),
    ("Members", UiScreen::Members),
    ("Teams", UiScreen::Teams),
    ("Scores", UiScreen::Scores),
    ("Deadlines", UiScreen::Deadlines),
    ("Projects", UiScreen::Projects),
    ("Settings", UiScreen::Settings),
    ("Presence", UiScreen::Presence),
];

pub fn draw_ui(frame: &mut Frame<'_>, app: &AppState, root: &Path) {
    let area = frame.area();
    frame.render_widget(
        Paragraph::new(top_bar(app, area.width as usize))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg2)),
        Rect {
            x: area.x,
            y: area.y,
            width: area.width,
            height: 1.min(area.height),
        },
    );
    if area.height < 2 {
        return;
    }
    frame.render_widget(
        Paragraph::new(tab_line(app)).style(Style::default().fg(app.theme.fg).bg(app.theme.bg)),
        Rect {
            x: area.x,
            y: area.y + 1,
            width: area.width,
            height: 1,
        },
    );
    let content = Rect {
        x: area.x,
        y: area.y + 2,
        width: area.width,
        height: area.height.saturating_sub(3),
    };
    match app.screen {
        UiScreen::Dashboard => dashboard::draw(frame, app, root, content),
        UiScreen::Home => events::draw_events(frame, app, root, content),
        UiScreen::Queue => draw_queue(frame, app, root, content),
        UiScreen::Event => events::draw_event(frame, app, content),
        UiScreen::Team => draw_team(frame, app, content),
        UiScreen::Members => members::draw(frame, app, content),
        UiScreen::Teams => teams::draw(frame, app, content),
        UiScreen::Scores => scores::draw(frame, app, content),
        UiScreen::Deadlines => deadlines::draw(frame, app, content),
        UiScreen::Projects => projects::draw(frame, app, content),
        UiScreen::Settings => settings::render(frame, app, content),
        UiScreen::Presence => presence::draw(frame, app, content),
    }
    if app.team_popup {
        draw_team(frame, app, content);
    }
    if let Some((team_id, row)) = app.editor {
        draw_editor(frame, app, team_id, row, content);
    }
    draw_footer(frame, app, area);
    if let Some((kind, value)) = &app.prompt {
        let repo_title;
        let title = match kind {
            PromptKind::RepoUrl(id) | PromptKind::RepoDelete(id) => {
                let team = active_config(app)
                    .and_then(|(_, config)| config.teams.into_iter().find(|team| team.id == *id))
                    .unwrap_or_default();
                repo_title = match kind {
                    PromptKind::RepoDelete(_) => format!(
                        "Delete repo link and local copy of #{id:02} {}? (GitHub is not touched) · type y + Enter · Esc cancel",
                        team.name
                    ),
                    _ if team.locked_at.is_some() => format!(
                        "#{id:02} {} · LOCKED since {} · Ctrl+L unlock · Ctrl+D delete · Esc cancel",
                        team.name,
                        team.locked_at.as_deref().unwrap_or("")
                    ),
                    _ if team.repo.is_empty() => format!(
                        "Repository for #{id:02} {} · https://github.com/<owner>/<repo> · Enter test · Esc cancel",
                        team.name
                    ),
                    _ => format!(
                        "Repository for #{id:02} {} · Enter test · Ctrl+L lock · Ctrl+D delete · Esc cancel",
                        team.name
                    ),
                };
                repo_title.as_str()
            }
            PromptKind::NewTeam => "New team name · Enter create · Esc cancel",
            PromptKind::EditField(id, row) => {
                let label = active_config(app)
                    .and_then(|(_, config)| config.teams.into_iter().find(|team| team.id == *id))
                    .and_then(|team| editor_rows(&team).get(*row).map(|r| r.0.trim().to_string()))
                    .unwrap_or_default();
                repo_title = format!("#{id:02} {label} · Enter save · Esc cancel");
                repo_title.as_str()
            }
            PromptKind::AddMember(id) | PromptKind::DeleteTeam(id) => {
                let name = active_config(app)
                    .and_then(|(_, config)| config.teams.into_iter().find(|team| team.id == *id))
                    .map(|team| team.name)
                    .unwrap_or_default();
                repo_title = match kind {
                    PromptKind::AddMember(_) => format!("New member of #{id:02} {name} · Name or Name, github · Enter add · Esc cancel"),
                    _ => format!("Delete team #{id:02} {name}? Repo, notes and scores stay on disk · type y + Enter · Esc cancel"),
                };
                repo_title.as_str()
            }
            PromptKind::Goal => "New goal",
            PromptKind::Note => "Mentor note",
            PromptKind::EventName => "New event name",
            PromptKind::EventStart => "Event start (YYYY-MM-DD HH:MM)",
            PromptKind::EventDeadline => "Event deadline (YYYY-MM-DD HH:MM)",
            PromptKind::Rule => "New event rule",
            PromptKind::Score => if app.score_day == 0 {
                "Day 1 points: Validation (e.g. 4)"
            } else {
                "Day 2 points: PowerPoint Creativity (e.g. 5 4)"
            },
            PromptKind::OptionValue => "Edit setting option value",
        };
        let popup = centered_rect(70, 5, area);
        frame.render_widget(Clear, popup);
        frame.render_widget(
            Paragraph::new(prompt_line(value, app.prompt_cursor))
                .block(panel(&app.theme, title))
                .style(Style::default().fg(app.theme.fg).bg(app.theme.bg))
                .wrap(Wrap { trim: true }),
            popup,
        );
    }
    if app.help {
        draw_help(frame, app, area);
    }
}

/// Prompt text with the character under the cursor shown reversed.
fn prompt_line(value: &str, cursor: Option<usize>) -> Line<'static> {
    let at = cursor.unwrap_or(value.len()).min(value.len());
    let (before, rest) = value.split_at(at);
    let under = rest.chars().next().map_or(" ".to_string(), String::from);
    let after = rest.get(under.len().min(rest.len())..).unwrap_or("");
    Line::from(vec![
        Span::raw(before.to_string()),
        Span::styled(under, Style::default().add_modifier(Modifier::REVERSED)),
        Span::raw(after.to_string()),
    ])
}

fn draw_help(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let popup = centered_rect(58, 26, area);
    frame.render_widget(Clear, popup);
    let lines = [
        "1-8 / Tab / h l   switch tabs (8 = Presence)",
        "j k / arrows      move selection",
        "g G               first / last row",
        "t                 next theme (saved)",
        "a b               accent / border (Settings)",
        "e                 choose event / type all points (in Scores)",
        "c  + -            Scores: pick field, add / remove a point",
        "/                 filter table (Esc clears)",
        "a                 Projects/Teams: add repo URL + test it",
        "o                 open the team's repo in the browser",
        "b                 Projects: full repo per team in backups/projects/<team>/",
        "r                 refresh selected team's repo (new commits)",
        "R / F5 / Ctrl+R   refresh registrations + all repos",
        "e                 Teams / team view: edit team + members",
        "n                 Teams: new team",
        "M                 Teams / team view: add a member",
        "D                 Teams: delete the selected team",
        "Space             Deadlines: toggle checklist item",
        "x                 save .txt report to <event>/reports/",
        "P                 launch presentation (pptx/pdf)",
        "Enter             select / open details",
        "f u k s p         team: fetch / pull / local copy / score / pitch",
        "m                 mentor queue",
        "? / Esc           close help",
        "q                 quit",
    ]
    .into_iter()
    .map(|line| Line::from(Span::styled(line, Style::default().fg(app.theme.fg))))
    .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel(&app.theme, "Keyboard help"))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg)),
        popup,
    );
}

fn top_bar(app: &AppState, width: usize) -> Line<'static> {
    let event = app
        .event
        .as_ref()
        .map(|paths| paths.slug.as_str())
        .unwrap_or("no event");
    let status = app
        .event
        .as_ref()
        .and_then(|paths| read_config(&paths.config).ok())
        .map(|config| event_phase(&config).to_string())
        .unwrap_or_else(|| "idle".into());

    let spinner = ["-", "\\", "|", "/"];
    let s_frame = spinner[current_anim_frame(120, spinner.len())];
    let live_indicator = if status == "live" {
        format!("[●] LIVE {s_frame}")
    } else {
        status.clone()
    };

    let left_text = format!("  {event}  {live_indicator}");
    let clock = Local::now().format("%H:%M:%S").to_string();
    let theme_label = format!("Theme: {}", app.theme.name);
    let db_chip = app.db.as_ref().map(|db| {
        let age = db.at.elapsed().as_secs();
        if db.ok {
            (format!(" ● DB live · {age}s "), app.theme.ok)
        } else {
            (" ● DB offline ".to_string(), app.theme.err)
        }
    });
    let db_width = db_chip.as_ref().map_or(0, |(label, _)| label.chars().count() + 2);
    let padding = width.saturating_sub(
        16 + left_text.chars().count() + theme_label.len() + 2 + 2 + clock.len() + db_width,
    );
    Line::from(vec![
        Span::styled(
            " BITHACK 2026 ",
            Style::default()
                .fg(app.theme.bg)
                .bg(app.theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(left_text, Style::default().fg(app.theme.fg)),
        Span::raw(" ".repeat(padding)),
        Span::styled(
            db_chip.as_ref().map_or(String::new(), |(label, _)| label.clone()),
            Style::default()
                .fg(db_chip.as_ref().map_or(app.theme.fg, |(_, color)| *color))
                .bg(app.theme.bg2),
        ),
        Span::raw(if db_chip.is_some() { "  " } else { "" }),
        chip(&theme_label, &app.theme),
        Span::raw("  "),
        Span::styled(clock, Style::default().fg(app.theme.dim).add_modifier(Modifier::BOLD)),
    ])
}

fn tab_line(app: &AppState) -> Line<'static> {
    let mut spans = Vec::new();
    for (index, (name, screen)) in TABS.iter().enumerate() {
        if index != 0 {
            spans.push(Span::raw(" "));
        }
        let active = app.screen == *screen
            || (app.screen == UiScreen::Event && *screen == UiScreen::Teams)
            || (app.screen == UiScreen::Team && *screen == UiScreen::Teams);
        if active {
            spans.push(Span::styled(
                format!(" {} ", index + 1),
                Style::default().fg(app.theme.accent2).bg(app.theme.sel),
            ));
            spans.push(Span::styled(
                format!(" {name} "),
                Style::default()
                    .fg(app.theme.bg)
                    .bg(app.theme.accent)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(
                format!("{} ", index + 1),
                Style::default().fg(app.theme.accent2),
            ));
            spans.push(Span::styled(
                format!("{name} "),
                Style::default().fg(app.theme.dim),
            ));
        }
    }
    Line::from(spans)
}

/// Team editor: every field as a table row, edited in place with Enter.
fn draw_editor(frame: &mut Frame<'_>, app: &AppState, team_id: u8, row: usize, area: Rect) {
    let Some(team) = active_config(app).and_then(|(_, config)| config.teams.into_iter().find(|t| t.id == team_id)) else {
        return;
    };
    let rows = editor_rows(&team);
    let popup = centered_rect(70, rows.len() as u16 + 5, area);
    frame.render_widget(Clear, popup);
    let theme = &app.theme;
    let table_rows = rows.iter().map(|(label, value)| {
        Row::new(vec![
            Cell::from(label.clone()).style(Style::default().fg(theme.dim)),
            Cell::from(if value.is_empty() { "-".to_string() } else { value.clone() }),
        ])
    });
    let title = format!(
        " Edit #{team_id:02} {}{} · ↑↓ move · Enter edit · a add member · d delete/clear · Esc close ",
        team.name,
        if team.edited { " · local edits (sync skips it)" } else { "" }
    );
    let mut state = TableState::default();
    state.select(Some(row.min(rows.len().saturating_sub(1))));
    frame.render_stateful_widget(
        Table::new(table_rows, [Constraint::Length(18), Constraint::Min(10)])
            .block(panel(theme, title))
            .style(Style::default().fg(theme.fg).bg(theme.bg))
            .row_highlight_style(Style::default().fg(theme.bg).bg(theme.accent).add_modifier(Modifier::BOLD)),
        popup,
        &mut state,
    );
}

fn draw_footer(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    if area.height == 0 {
        return;
    }
    let status_text = match &app.busy {
        Some(job) => format!("{} {job}", ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][current_anim_frame(90, 10)]),
        None => app.status.clone(),
    };
    let status_lowercase = status_text.to_lowercase();
    let status_is_error = status_text.starts_with('✗')
        || ["cannot ", "invalid ", "failed", "error", "must be "]
            .iter()
            .any(|marker| status_lowercase.contains(marker));
    let status_color = if status_is_error {
        app.theme.err
    } else if status_text.starts_with('✓') {
        app.theme.ok
    } else if app.busy.is_some() {
        app.theme.accent
    } else {
        app.theme.warn
    };
    let mut spans = vec![Span::styled(
        format!("{}  ", clip_words(&status_text, area.width.saturating_sub(3) as usize)),
        Style::default().fg(status_color),
    )];
    let hints: &[(&str, &str)] = if app.team_popup {
        &[
            ("r", "refresh"),
            ("R", "refresh all"),
            ("e", "edit"),
            ("M", "add member"),
            ("o", "open repo"),
            ("↑/↓", "goals"),
            ("Space", "toggle"),
            ("g", "goal"),
            ("n", "note"),
            ("m", "flag"),
            ("s", "score"),
            ("p", "pitch"),
            ("f", "fetch"),
            ("u", "pull"),
            ("Esc", "close"),
        ]
    } else {
        match app.screen {
        UiScreen::Dashboard => &[
            ("r", "refresh"),
            ("e", "switch event"),
            ("Enter", "event details"),
            ("c", "create event"),
            ("m", "mentor queue"),
            ("t", "theme"),
            ("?", "help"),
            ("q", "quit"),
        ],
        UiScreen::Home => &[
            ("Enter", "switch"),
            ("Esc", "dashboard"),
            ("c", "create"),
            ("m", "mentor queue"),
            ("Esc", "close"),
            ("?", "help"),
            ("q", "quit"),
        ],
        UiScreen::Event => &[
            ("Enter", "open team"),
            ("f", "fetch"),
            ("p", "pull"),
            ("k", "local copy"),
            ("m", "flag"),
            ("Esc", "close"),
            ("?", "help"),
        ],
        UiScreen::Team => &[
            ("g", "goal"),
            ("Space", "toggle"),
            ("n", "note"),
            ("s", "score"),
            ("p", "pitch"),
            ("u", "pull"),
            ("Esc", "back"),
            ("?", "help"),
        ],
        UiScreen::Queue => &[("Enter", "open"), ("Esc", "back"), ("q", "quit")],
        UiScreen::Scores => &[
            ("/", "filter"),
            ("d", "switch day"),
            ("c", "field"),
            ("+/-", "points"),
            ("e", "type all"),
            ("x", "report"),
            ("L", "lock day"),
            ("Enter", "open team"),
            ("P", "launch PPTX"),
            ("?", "help"),
            ("q", "quit"),
        ],
        UiScreen::Teams => &[
            ("/", "filter"),
            ("r/R", "refresh team/all"),
            ("e", "edit"),
            ("n", "new team"),
            ("D", "delete team"),
            ("a", "add repo"),
            ("o", "open repo"),
            ("Enter", "team details"),
            ("P", "launch PPTX"),
            ("f", "fetch"),
            ("p", "pull"),
            ("?", "help"),
            ("q", "quit"),
        ],
        UiScreen::Settings => &[
            ("j/k", "theme"),
            ("a", "accent"),
            ("b", "border"),
            ("↑/↓", "option"),
            ("Enter", "save theme"),
            ("o", "edit option"),
            ("Space", "toggle option"),
            ("r", "add rule"),
            ("?", "help"),
            ("q", "quit"),
        ],
            UiScreen::Projects => &[
                ("/", "filter"),
                ("r/R", "refresh team/all"),
                ("a", "add repo"),
                ("b", "backup all"),
                ("o", "open repo"),
                ("j/k", "move"),
                ("Enter", "team details"),
                ("?", "help"),
                ("q", "quit"),
            ],
            _ => &[
                ("/", "filter"),
                ("j/k", "move"),
                ("↑/↓", "move"),
                ("Enter", "team details"),
                ("t", "theme"),
                ("?", "help"),
                ("q", "quit"),
            ],
        }
    };
    let mut used = spans.first().map_or(0, |span| span.content.chars().count());
    for (key, action) in hints {
        let key_text = format!(" {key} ");
        let action_text = format!(" {action} ");
        let width = key_text.len() + action_text.len() + 1;
        if used + width > area.width as usize {
            break;
        }
        spans.push(Span::styled(
            key_text,
            Style::default().fg(app.theme.accent2).bg(app.theme.sel),
        ));
        spans.push(Span::styled(
            action_text,
            Style::default().fg(app.theme.dim),
        ));
        spans.push(Span::raw(" "));
        used += width;
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans))
            .style(Style::default().bg(app.theme.bg2))
            .alignment(Alignment::Left),
        Rect {
            x: area.x,
            y: area.y + area.height - 1,
            width: area.width,
            height: 1,
        },
    );
}

fn clip_words(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let clipped: String = input.chars().take(max_chars).collect();
    clipped
        .rfind(char::is_whitespace)
        .map(|index| clipped[..index].trim_end().to_string())
        .unwrap_or_default()
}

fn centered_rect(width_percent: u16, height: u16, area: Rect) -> Rect {
    let width = area.width.saturating_mul(width_percent) / 100;
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height: height.min(area.height),
    }
}

fn active_config(app: &AppState) -> Option<(EventPaths, Config)> {
    let paths = app.event.as_ref()?.clone();
    let config = read_config(&paths.config).ok()?;
    Some((paths, config))
}

fn event_phase(config: &Config) -> &'static str {
    let now = Local::now();
    match (
        parse_local_time(&config.start),
        parse_local_time(&config.deadline),
    ) {
        (Ok(start), Ok(_)) if now < start => "upcoming",
        (Ok(_), Ok(deadline)) if now <= deadline => "live",
        (Ok(_), Ok(_)) => "closed",
        _ => "unknown",
    }
}

fn phase_color(theme: &Theme, phase: &str) -> Color {
    match phase {
        "live" => theme.ok,
        "upcoming" => theme.warn,
        "closed" => theme.dim,
        _ => theme.err,
    }
}

fn state_color(theme: &Theme, state: &str) -> Color {
    match state {
        "READY" | "ACTIVE" => theme.ok,
        "SMALL" | "OK" | "NOT SYNCED" => theme.warn,
        "STALE" | "NO COMMITS" | "NO REPO" => theme.err,
        _ => theme.dim,
    }
}

#[cfg(any())]
fn draw_dashboard(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let Some((paths, config)) = active_config(app) else {
        frame.render_widget(
            Paragraph::new(
                "No event selected. Press e to open the events list or c to create one.",
            )
            .block(panel(&app.theme, "Dashboard"))
            .style(Style::default().fg(app.theme.dim).bg(app.theme.bg)),
            area,
        );
        return;
    };
    let narrow = area.width < 100;
    if narrow {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Percentage(15),
                Constraint::Percentage(16),
                Constraint::Percentage(14),
                Constraint::Percentage(18),
                Constraint::Percentage(18),
                Constraint::Percentage(9),
                Constraint::Min(10),
            ])
            .split(area)
            .to_vec();
        draw_countdown(frame, app, &config, rows[0]);
        draw_overview(frame, app, &config, rows[1]);
        draw_timeline(frame, app, &config, rows[2]);
        draw_readiness(frame, app, &config, rows[3]);
        draw_team_health(frame, app, &paths, &config, rows[4]);
        draw_mentors(frame, app, root, &config, rows[5]);
        draw_activity(frame, app, &paths, &config, rows[6]);
        return;
    }
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(27),
            Constraint::Percentage(22),
            Constraint::Percentage(27),
            Constraint::Min(8),
        ])
        .split(area);
    let top = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(rows[0]);
    draw_countdown(frame, app, &config, top[0]);
    draw_overview(frame, app, &config, top[1]);
    let middle = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(rows[1]);
    draw_timeline(frame, app, &config, middle[0]);
    draw_readiness(frame, app, &config, middle[1]);
    draw_team_health(frame, app, &paths, &config, rows[2]);
    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(rows[3]);
    draw_mentors(frame, app, root, &config, bottom[0]);
    draw_activity(frame, app, &paths, &config, bottom[1]);
}

fn draw_countdown(frame: &mut Frame<'_>, app: &AppState, config: &Config, area: Rect) {
    let now = Local::now();
    let start = parse_local_time(&config.start).ok();
    let deadline = parse_local_time(&config.deadline).ok();
    let upcoming = start.is_some_and(|date| now < date);
    let target = if upcoming { start } else { deadline };
    let title = if upcoming {
        "Time to Kickoff"
    } else {
        "Time to Deadline"
    };
    let countdown = target
        .map(|date| format_countdown((date - now).num_seconds()))
        .unwrap_or_else(|| "-".into());
    let progress = match (start, deadline) {
        (Some(start), Some(deadline)) if deadline > start => {
            ((now - start).num_seconds().max(0) * 100 / (deadline - start).num_seconds()) as usize
        }
        _ => 0,
    }
    .min(100);
    let date = target
        .map(|date| date.format("%a %d %b %Y %H:%M").to_string())
        .unwrap_or_else(|| "-".into());

    let spinner = ["-", "\\", "|", "/"];
    let s_frame = spinner[current_anim_frame(120, spinner.len())];
    let pulse = ["[*]", "[#]", "[!]", "[~]"][current_anim_frame(400, 4)];

    let lines = vec![
        Line::from(vec![
            Span::styled(format!("{pulse} {countdown}  "), Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD)),
            Span::styled(format!("[ {s_frame} Final Sprint · ~2h to Stop ]"), Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(Span::styled(
            text_bar(progress, area.width.saturating_sub(6) as usize),
            Style::default().fg(Color::LightGreen),
        )),
        Line::from(vec![
            Span::styled(
                format!("{progress}% elapsed  "),
                Style::default().fg(app.theme.dim),
            ),
            Span::styled(format!("Hard Stop: {date}"), Style::default().fg(app.theme.fg)),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(panel(&app.theme, title))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg)),
        area,
    );
}

fn draw_overview(frame: &mut Frame<'_>, app: &AppState, config: &Config, area: Rect) {
    let registered = config
        .teams
        .iter()
        .filter(|team| !team.repo.trim().is_empty() || !team.members.is_empty())
        .count();
    let members = config
        .teams
        .iter()
        .map(|team| team.members.len())
        .sum::<usize>();
    let repos = config
        .teams
        .iter()
        .filter(|team| !team.repo.trim().is_empty())
        .count();
    let values = [
        ("Teams", Some((registered, config.teams.len()))),
        ("Members", Some((members, config.teams.len() * MAX_MEMBERS))),
        ("Repos linked", Some((repos, config.teams.len()))),
        ("Mentors online", None),
    ];
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area.inner(ratatui::layout::Margin {
            vertical: 1,
            horizontal: 1,
        }));
    let cards = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(columns[0]);
    let cards_right = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(columns[1]);
    let places = [cards[0], cards[1], cards_right[0], cards_right[1]];
    for (index, (label, value)) in values.iter().enumerate() {
        let (display, percent) = value
            .map(|(count, total)| {
                (
                    format!("{count}/{total}"),
                    if total == 0 { 0 } else { count * 100 / total },
                )
            })
            .unwrap_or_else(|| ("-".into(), 0));
        let color = if *label == "Mentors online" {
            app.theme.dim
        } else {
            app.theme.accent
        };
        let text = format!(
            "{display}\n{}",
            if *label == "Mentors online" {
                "-".into()
            } else {
                text_bar(percent, 10)
            }
        );
        frame.render_widget(
            Paragraph::new(text)
                .block(panel(&app.theme, *label))
                .style(Style::default().fg(color).bg(app.theme.bg2)),
            places[index],
        );
    }
    frame.render_widget(
        Block::default()
            .borders(Borders::ALL)
            .border_type(app.theme.border_type)
            .border_style(Style::default().fg(app.theme.border))
            .title(Span::styled(
                "Overview",
                Style::default()
                    .fg(app.theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
        area,
    );
}

fn draw_timeline(frame: &mut Frame<'_>, app: &AppState, config: &Config, area: Rect) {
    let start = parse_local_time(&config.start).ok();
    let deadline = parse_local_time(&config.deadline).ok();
    let now = Local::now();
    let (progress, marker) = match (start, deadline) {
        (Some(start), Some(deadline)) if deadline > start => {
            if now < start {
                (
                    0,
                    format!(
                        "now: {}d {}h before kickoff",
                        (start - now).num_days(),
                        (start - now).num_hours() % 24
                    ),
                )
            } else {
                (
                    ((now - start).num_seconds().max(0) * 100 / (deadline - start).num_seconds())
                        as usize,
                    format!("now: {}", now.format("%a %H:%M")),
                )
            }
        }
        _ => (0, "now: -".into()),
    };
    let segments = start
        .zip(deadline)
        .map(|(start, deadline)| {
            timeline_segments(start, deadline, area.width.saturating_sub(4) as usize)
        })
        .unwrap_or_default();
    let segments = if segments.is_empty() {
        "—".into()
    } else {
        segments
    };
    let bar_width = area.width.saturating_sub(14) as usize;
    let mut progress_bar = text_bar(progress.min(100), bar_width)
        .chars()
        .collect::<Vec<_>>();
    if !progress_bar.is_empty() {
        let marker_pos = (progress.min(100) * (progress_bar.len().saturating_sub(1)) / 100)
            .min(progress_bar.len() - 1);
        progress_bar[marker_pos] = '│';
    }
    let mut lines = vec![
        Line::from(Span::styled(
            segments,
            Style::default().fg(app.theme.accent2),
        )),
        Line::from(Span::styled(
            format!(
                "{}% {}  {}",
                progress.min(100),
                progress_bar.into_iter().collect::<String>(),
                marker
            ),
            Style::default().fg(app.theme.fg),
        )),
        Line::from(vec![
            Span::styled("Kickoff", Style::default().fg(app.theme.accent)),
            Span::raw("  Mentors "),
            Span::styled("-", Style::default().fg(app.theme.dim)),
            Span::raw("  Freeze "),
            Span::styled("-", Style::default().fg(app.theme.dim)),
            Span::raw("  "),
            Span::styled("Deadline", Style::default().fg(app.theme.err)),
        ]),
    ];

    // Day milestones & activities (Food, Games, Checkpoints)
    if let (Some(s), Some(d)) = (start, deadline) {
        let total_days = (d.date_naive() - s.date_naive()).num_days() + 1;
        let day_num = if now < s {
            0
        } else {
            ((now.date_naive() - s.date_naive()).num_days() + 1).min(total_days)
        };
        let day_label = if day_num == 0 {
            "Pre-Kickoff".to_string()
        } else {
            format!("Day {} of {}", day_num, total_days.max(2))
        };

        lines.push(Line::from(vec![
            Span::styled(
                "Today ",
                Style::default()
                    .fg(app.theme.accent2)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(day_label, Style::default().fg(app.theme.ok)),
        ]));
        let agenda = app
            .event
            .as_ref()
            .and_then(|paths| crate::judging::Judging::load(&paths.config).ok())
            .map(|judging| judging.agenda)
            .unwrap_or_else(|| crate::judging::Judging::default().agenda);
        for item in agenda {
            lines.push(Line::from(Span::styled(
                format!("  {item}"),
                Style::default().fg(app.theme.fg),
            )));
        }
    }
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(panel(&app.theme, "Event timeline"))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg)),
        area,
    );
}

fn timeline_segments(start: DateTime<Local>, deadline: DateTime<Local>, width: usize) -> String {
    if deadline <= start || width == 0 {
        return String::new();
    }
    let total_seconds = (deadline - start).num_seconds().max(1) as usize;
    let mut cursor = start;
    let mut segments = Vec::new();
    while cursor < deadline && segments.len() < 3 {
        let next_day = cursor
            .date_naive()
            .succ_opt()
            .and_then(|date| date.and_hms_opt(0, 0, 0))
            .and_then(|date| date.and_local_timezone(Local).single())
            .unwrap_or(deadline);
        let end = next_day.min(deadline);
        let seconds = (end - cursor).num_seconds().max(1) as usize;
        segments.push((cursor.format("%a").to_string(), seconds));
        cursor = end;
    }
    let bar_width = width.saturating_sub(segments.len().saturating_sub(1) * 2);
    let mut used = 0usize;
    segments
        .iter()
        .enumerate()
        .map(|(index, (day, seconds))| {
            let segment_width = if index + 1 == segments.len() {
                bar_width.saturating_sub(used).max(1)
            } else {
                (bar_width * *seconds / total_seconds).max(1)
            };
            used += segment_width;
            format!("{day} {}", "━".repeat(segment_width))
        })
        .collect::<Vec<_>>()
        .join("  ")
}

fn readiness_percent(done: usize, total: usize) -> usize {
    if total == 0 {
        0
    } else {
        done.min(total) * 100 / total
    }
}

fn draw_readiness(frame: &mut Frame<'_>, app: &AppState, config: &Config, area: Rect) {
    let repo_count = config
        .teams
        .iter()
        .filter(|team| !team.repo.trim().is_empty())
        .count();
    let registered = config
        .teams
        .iter()
        .filter(|team| !team.repo.trim().is_empty() || !team.members.is_empty())
        .count();
    let seated = config
        .teams
        .iter()
        .filter(|team| team.seat.as_deref().is_some_and(|seat| !seat.is_empty()))
        .count();
    let missing_repos = config
        .teams
        .iter()
        .filter(|team| team.repo.trim().is_empty())
        .map(|team| format!("#{:02} {}", team.id, team.name))
        .collect::<Vec<_>>();
    let statuses: [(&str, Option<bool>, String); 6] = [
        (
            "Rules published",
            Some(!config.rules.is_empty()),
            String::new(),
        ),
        (
            "Teams registered",
            Some(registered == config.teams.len()),
            format!("{registered}/{}", config.teams.len()),
        ),
        (
            "Repos linked",
            Some(repo_count == config.teams.len()),
            if missing_repos.is_empty() {
                format!("{repo_count}/{}", config.teams.len())
            } else {
                format!(
                    "{repo_count}/{} missing {}",
                    config.teams.len(),
                    missing_repos.join(", ")
                )
            },
        ),
        (
            "Mentors confirmed",
            Some(!config.mentors.is_empty()),
            if config.mentors.is_empty() { "-".into() } else { config.mentors.join(", ") },
        ),
        (
            "Seats assigned",
            Some(seated == config.teams.len()),
            format!("{seated}/{}", config.teams.len()),
        ),
        ("Wall tested", None, "-".into()),
    ];
    let done = statuses
        .iter()
        .filter(|(_, ok, _)| *ok == Some(true))
        .count();
    let percent = readiness_percent(done, statuses.len());
    let mut lines = vec![Line::from(Span::styled(
        format!("Readiness {percent}%  [{}]", text_bar(percent, 10)),
        Style::default()
            .fg(app.theme.accent)
            .add_modifier(Modifier::BOLD),
    ))];
    for (label, status, detail) in statuses {
        let (mark, color) = match status {
            Some(true) => ("[x]", app.theme.ok),
            Some(false) => ("[~]", app.theme.warn),
            None => ("[-]", app.theme.dim),
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{mark} "), Style::default().fg(color)),
            Span::styled(label, Style::default().fg(app.theme.fg)),
            Span::styled(
                if detail.is_empty() {
                    String::new()
                } else {
                    format!("  {detail}")
                },
                Style::default().fg(if status.is_none() {
                    app.theme.dim
                } else {
                    color
                }),
            ),
        ]));
    }
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(panel(&app.theme, "Readiness"))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg)),
        area,
    );
}

fn draw_team_health(
    frame: &mut Frame<'_>,
    app: &AppState,
    paths: &EventPaths,
    config: &Config,
    area: Rect,
) {
    let live = event_phase(config) == "live";
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area.inner(ratatui::layout::Margin {
            vertical: 1,
            horizontal: 1,
        }));
    let mut lines: [Vec<Line<'static>>; 2] = [Vec::new(), Vec::new()];
    for (index, team) in config.teams.iter().enumerate() {
        let activity = stats(paths, team);
        let state = if live {
            state(paths, team, &activity)
        } else if team.repo.trim().is_empty() {
            "NO REPO"
        } else if team.members.len() < MIN_MEMBERS {
            "SMALL"
        } else {
            "READY"
        };
        let state = if state == "NOT SYNCED" {
            "NO COMMITS"
        } else {
            state
        };
        let state_color = match state {
            "READY" | "ACTIVE" => app.theme.ok,
            "SMALL" | "OK" => app.theme.warn,
            "STALE" | "NO COMMITS" | "NO REPO" => app.theme.err,
            _ => app.theme.dim,
        };
        let pulse_sym = if state == "ACTIVE" {
            ["●", "•", "·", "•"][current_anim_frame(250, 4)]
        } else {
            "●"
        };
        let name = clip_words(&team.name, 15);
        lines[index % 2].push(Line::from(vec![
            Span::styled(format!("{pulse_sym} "), Style::default().fg(state_color)),
            Span::styled(
                format!("#{:02} ", team.id),
                Style::default().fg(app.theme.accent2).add_modifier(Modifier::BOLD),
            ),
            Span::styled(name, Style::default().fg(app.theme.fg)),
            Span::raw(" "),
            Span::styled(format!("({}c)", activity.commits), Style::default().fg(Color::Cyan)),
            Span::raw(" "),
            Span::styled(state, Style::default().fg(state_color).add_modifier(Modifier::BOLD)),
        ]));
    }
    for column in 0..2 {
        frame.render_widget(
            Paragraph::new(Text::from(lines[column].clone()))
                .style(Style::default().fg(app.theme.fg).bg(app.theme.bg)),
            columns[column],
        );
    }
    frame.render_widget(
        Block::default()
            .borders(Borders::ALL)
            .border_type(app.theme.border_type)
            .border_style(Style::default().fg(app.theme.border))
            .title(Span::styled(
                "Team Health & Activity Radar",
                Style::default()
                    .fg(app.theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
        area,
    );
}

fn draw_mentors(frame: &mut Frame<'_>, app: &AppState, root: &Path, config: &Config, area: Rect) {
    let live = event_phase(config) == "live";
    let title = if live { "Mentor queue" } else { "Mentors" };
    let mut lines = Vec::new();
    if live {
        let current_slug = app.event.as_ref().map(|paths| paths.slug.as_str());
        for item in queue_rows(root)
            .into_iter()
            .filter(|item| Some(item.slug.as_str()) == current_slug)
        {
            let color = if item.needs {
                app.theme.err
            } else {
                app.theme.warn
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("#{:02} ", item.id),
                    Style::default().fg(app.theme.accent2),
                ),
                Span::styled(item.team, Style::default().fg(app.theme.fg)),
                Span::raw("  "),
                Span::styled(item.state, Style::default().fg(color)),
                Span::styled(
                    if item.needs { "  NEEDS" } else { "" },
                    Style::default().fg(app.theme.err),
                ),
            ]));
        }
    }
    if !live {
        lines.extend(config.mentors.iter().map(|name| {
            Line::from(vec![Span::styled("• ", Style::default().fg(app.theme.accent)), Span::raw(name.clone())])
        }));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "-",
            Style::default().fg(app.theme.dim),
        )));
    }
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(panel(&app.theme, title))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg)),
        area,
    );
}

fn draw_activity(
    frame: &mut Frame<'_>,
    app: &AppState,
    paths: &EventPaths,
    config: &Config,
    area: Rect,
) {
    let live = event_phase(config) == "live";
    let mut lines = Vec::new();
    for team in &config.teams {
        if live {
            let activity = stats(paths, team);
            if let Some(timestamp) = activity.last {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("#{:02} ", team.id),
                        Style::default().fg(app.theme.accent2),
                    ),
                    Span::styled(ago(Some(timestamp)), Style::default().fg(app.theme.dim)),
                    Span::raw(format!("  {} commits  {}", activity.commits, activity.msg)),
                ]));
            }
        } else {
            for member in &team.members {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("#{:02} ", team.id),
                        Style::default().fg(app.theme.accent2),
                    ),
                    Span::styled(&member.name, Style::default().fg(app.theme.fg)),
                    Span::styled(" registered", Style::default().fg(app.theme.dim)),
                ]));
            }
        }
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "-",
            Style::default().fg(app.theme.dim),
        )));
    }
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(panel(
                &app.theme,
                if live {
                    "Activity · commits"
                } else {
                    "Activity · registrations"
                },
            ))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg))
            .wrap(Wrap { trim: true }),
        area,
    );
}

#[cfg(any())]
fn draw_events(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let events = list_events(root).unwrap_or_default();
    let rows = events.iter().map(|slug| match event_overview(root, slug) {
        Ok((_paths, config, progress, needs)) => {
            let status = event_phase(&config);
            let has_goals = load_mentor(&_paths).ok().is_some_and(|mentor| {
                config.teams.iter().any(|team| {
                    mentor
                        .get(&team.id.to_string())
                        .is_some_and(|data| !data.goals.is_empty())
                })
            });
            Row::new(vec![
                Cell::from(slug.clone()),
                Cell::from(config.event),
                Cell::from(config.start),
                Cell::from(config.deadline),
                Cell::from(config.teams.len().to_string()),
                Cell::from(status).style(Style::default().fg(phase_color(&app.theme, status))),
                Cell::from(if has_goals {
                    text_bar(progress as usize, 8)
                } else {
                    "-".into()
                })
                .style(Style::default().fg(if has_goals {
                    app.theme.accent2
                } else {
                    app.theme.dim
                })),
                Cell::from(if needs == 0 {
                    "-".into()
                } else {
                    needs.to_string()
                })
                .style(Style::default().fg(if needs == 0 {
                    app.theme.dim
                } else {
                    app.theme.err
                })),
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
    draw_table(
        frame,
        app,
        area,
        rows.collect(),
        [
            "Slug", "Event", "Start", "Deadline", "Teams", "Status", "Goals", "Needs",
        ],
        Some(app.selected),
        "Events · Enter open · c create · m mentor queue",
    );
}

#[cfg(any())]
fn draw_event(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let Some(paths) = &app.event else {
        frame.render_widget(
            Paragraph::new("No event selected")
                .block(panel(&app.theme, "Event"))
                .style(Style::default().fg(app.theme.dim).bg(app.theme.bg)),
            area,
        );
        return;
    };
    let Ok(config) = read_config(&paths.config) else {
        frame.render_widget(
            Paragraph::new("Unable to read event data")
                .block(panel(&app.theme, "Event"))
                .style(Style::default().fg(app.theme.err).bg(app.theme.bg)),
            area,
        );
        return;
    };
    let mentor = load_mentor(paths).unwrap_or_default();
    let rows = config.teams.iter().map(|team| {
        let activity = stats(paths, team);
        let data = mentor
            .get(&team.id.to_string())
            .cloned()
            .unwrap_or_default();
        let team_state = state(paths, team, &activity);
        Row::new(vec![
            Cell::from(format!("{:02}", team.id)),
            Cell::from(team.name.clone()),
            Cell::from(team.seat.clone().unwrap_or_else(|| "-".into())),
            Cell::from(team_state).style(Style::default().fg(state_color(&app.theme, team_state))),
            Cell::from(if data.goals.is_empty() {
                "-".into()
            } else {
                text_bar(goal_percent(&data) as usize, 8)
            })
            .style(Style::default().fg(if data.goals.is_empty() {
                app.theme.dim
            } else {
                app.theme.accent2
            })),
            Cell::from(activity.commits.to_string()),
            Cell::from(ago(activity.last)),
            Cell::from(activity.spark.clone()),
            Cell::from(flags(&activity)),
            Cell::from(if data.needs { "NEEDS" } else { "-" }).style(Style::default().fg(
                if data.needs {
                    app.theme.err
                } else {
                    app.theme.dim
                },
            )),
        ])
    });
    let title = format!(
        "{} · {} · Enter opens team",
        config.event,
        countdown(&config)
    );
    draw_table(
        frame,
        app,
        area,
        rows.collect(),
        [
            "#", "Team", "Seat", "State", "Goals", "Commits", "Last", "12h", "Flags", "Needs",
        ],
        Some(app.selected),
        &title,
    );
}

/// One table row: the text the `/` filter searches, and its cells.
type KeyedRow = (String, Vec<Cell<'static>>);

fn draw_table<const N: usize>(
    frame: &mut Frame<'_>,
    app: &AppState,
    area: Rect,
    rows: Vec<KeyedRow>,
    headers: [&str; N],
    selected: Option<usize>,
    title: &str,
) {
    draw_table_sized(frame, app, area, rows, headers, selected, title, vec![Constraint::Ratio(1, N as u32); N]);
}

/// `draw_table` with explicit column widths (one per header).
#[allow(clippy::too_many_arguments)]
fn draw_table_sized<const N: usize>(
    frame: &mut Frame<'_>,
    app: &AppState,
    area: Rect,
    rows: Vec<KeyedRow>,
    headers: [&str; N],
    selected: Option<usize>,
    title: &str,
    columns: Vec<Constraint>,
) {
    let filter = if filterable(app.screen) { app.filter.as_str() } else { "" };
    let total = rows.len();
    let dim = Style::default().fg(app.theme.dim);
    let rows: Vec<Row<'static>> = rows
        .into_iter()
        .filter(|(key, _)| matches_filter(filter, key))
        .enumerate()
        .map(|(index, (_, cells))| {
            Row::new(std::iter::once(Cell::from(format!("{:>3}", index + 1)).style(dim)).chain(cells))
        })
        .collect();
    let shown = rows.len();

    let mut widths = vec![Constraint::Length(4)];
    widths.extend(columns);
    let header = Row::new(std::iter::once("  #").chain(headers).map(Cell::from)).style(
        Style::default()
            .fg(app.theme.dim)
            .add_modifier(Modifier::BOLD),
    );

    // Top-right corner: live filter input and the row count.
    let mut corner = Vec::new();
    if app.filter_typing && filterable(app.screen) {
        corner.push(Span::styled(
            format!(" / {}▏", app.filter),
            Style::default().fg(app.theme.bg).bg(app.theme.accent).add_modifier(Modifier::BOLD),
        ));
    } else if !filter.is_empty() {
        corner.push(Span::styled(format!(" filter: {} ", filter), Style::default().fg(app.theme.warn)));
    } else if filterable(app.screen) {
        corner.push(Span::styled(" / filter ", dim));
    }
    let count = if filter.is_empty() {
        format!(" {total} total ")
    } else {
        format!(" {shown} of {total} ")
    };
    corner.push(Span::styled(count, Style::default().fg(app.theme.accent).add_modifier(Modifier::BOLD)));
    let block = panel(&app.theme, title).title_top(Line::from(corner).right_aligned());

    if shown == 0 && !filter.is_empty() {
        frame.render_widget(
            Paragraph::new(format!("\n  No rows match \"{filter}\".  Backspace to edit, Esc to clear."))
                .style(dim.bg(app.theme.bg))
                .block(block),
            area,
        );
        return;
    }

    let mut state = TableState::default();
    state.select(clamp_table_selection(selected, shown));
    let table = Table::new(rows, widths)
        .style(Style::default().fg(app.theme.fg).bg(app.theme.bg))
        .header(header)
        .row_highlight_style(Style::default().bg(app.theme.sel).fg(app.theme.fg))
        .highlight_symbol(Span::styled("▌", Style::default().fg(app.theme.accent)))
        .block(block);
    frame.render_stateful_widget(table, area, &mut state);
}

fn clamp_table_selection(selected: Option<usize>, row_count: usize) -> Option<usize> {
    selected
        .filter(|_| row_count > 0)
        .map(|index| index.min(row_count - 1))
}

fn load_table_rows(app: &AppState) -> Vec<(EventPaths, Config)> {
    active_config(app).into_iter().collect()
}

#[cfg(any())]
fn draw_members(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let mut rows = Vec::new();
    for (_, config) in load_table_rows(root) {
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
    draw_table(
        frame,
        app,
        area,
        rows,
        ["Event", "Team", "Member", "GitHub"],
        Some(app.selected),
        "Members",
    );
}

#[cfg(any())]
fn draw_teams(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let mut rows = Vec::new();
    for (paths, config) in load_table_rows(root) {
        for team in config.teams {
            let activity = stats(&paths, &team);
            let team_state = if team.repo.trim().is_empty() {
                "NO REPO"
            } else if activity.last.is_none() {
                "NO COMMITS"
            } else {
                state(&paths, &team, &activity)
            };
            let member_style = if team.members.len() > MAX_MEMBERS {
                app.theme.err
            } else if team.members.len() < MIN_MEMBERS {
                app.theme.warn
            } else {
                app.theme.fg
            };
            rows.push(Row::new(vec![
                Cell::from(format!("{:02}", team.id)),
                Cell::from(team.name),
                Cell::from(team.seat.unwrap_or_else(|| "-".into())),
                Cell::from(format!("{}/{}", team.members.len(), MAX_MEMBERS))
                    .style(Style::default().fg(member_style)),
                Cell::from(if team.repo.is_empty() {
                    "-".into()
                } else {
                    team.repo
                }),
                Cell::from(team_state)
                    .style(Style::default().fg(state_color(&app.theme, team_state))),
                Cell::from(activity.commits.to_string()),
            ]));
        }
    }
    draw_table(
        frame,
        app,
        area,
        rows,
        ["#", "Team", "Seat", "Members", "Repo", "State", "Commits"],
        Some(app.selected),
        "Teams",
    );
}

#[cfg(any())]
fn draw_deadlines(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let now = Local::now();
    let mut deadlines = Vec::<(DateTime<Local>, String, String)>::new();
    for (_, config) in load_table_rows(root) {
        if let Ok(start) = parse_local_time(&config.start) {
            deadlines.push((
                start,
                format!("{} · Kickoff", config.event),
                start.format("%a %d %b %H:%M").to_string(),
            ));
        }
        if let Ok(deadline) = parse_local_time(&config.deadline) {
            deadlines.push((
                deadline,
                format!("{} · Deadline", config.event),
                deadline.format("%a %d %b %H:%M").to_string(),
            ));
        }
    }
    deadlines.sort_by_key(|item| item.0);
    let next = deadlines.iter().position(|(when, _, _)| *when >= now);
    let rows = deadlines
        .iter()
        .enumerate()
        .map(|(index, (when, milestone, display))| {
            let status = if *when < now {
                ("done", app.theme.ok)
            } else if Some(index) == next {
                ("next", app.theme.warn)
            } else {
                ("later", app.theme.dim)
            };
            let remaining = (*when - now).num_seconds();
            let in_text = if remaining < 0 {
                format!("{} ago", format_countdown(-remaining))
            } else {
                format_countdown(remaining)
            };
            Row::new(vec![
                Cell::from(milestone.clone()),
                Cell::from(display.clone()),
                Cell::from(in_text),
                Cell::from(status.0).style(Style::default().fg(status.1)),
            ])
        });
    draw_table(
        frame,
        app,
        area,
        rows.collect(),
        ["Milestone", "When", "In", "Status"],
        Some(app.selected),
        "Deadlines",
    );
}

#[cfg(any())]
fn draw_projects(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let mut rows = Vec::new();
    for (paths, config) in load_table_rows(root) {
        for team in config.teams {
            let activity = stats(&paths, &team);
            let team_state = state(&paths, &team, &activity).to_string();
            rows.push(Row::new(vec![
                Cell::from(config.event.clone()),
                Cell::from(team.name.clone()),
                Cell::from(if team.repo.is_empty() {
                    "-".into()
                } else {
                    team.repo.clone()
                }),
                Cell::from(team.seat.clone().unwrap_or_else(|| "-".into())),
                Cell::from(team_state.clone())
                    .style(Style::default().fg(state_color(&app.theme, &team_state))),
                Cell::from(activity.commits.to_string()),
            ]));
        }
    }
    draw_table(
        frame,
        app,
        area,
        rows,
        ["Event", "Team", "Repo", "Seat", "State", "Commits"],
        Some(app.selected),
        "Projects · read-only repository references",
    );
}

fn draw_queue(frame: &mut Frame<'_>, app: &AppState, root: &Path, area: Rect) {
    let rows = current_event_queue(app, root)
        .into_iter()
        .map(|row| {
            (String::new(), vec![
                Cell::from(format!("#{:02}", row.id)),
                Cell::from(row.team),
                Cell::from(row.state),
                Cell::from(text_bar(row.progress as usize, 8)),
                Cell::from(if row.needs { "NEEDS" } else { "-" }).style(Style::default().fg(
                    if row.needs {
                        app.theme.err
                    } else {
                        app.theme.dim
                    },
                )),
                Cell::from(row.notes.to_string()),
            ])
        })
        .collect();
    let title = app
        .event
        .as_ref()
        .map(|paths| format!("Mentor queue · {}", paths.slug))
        .unwrap_or_else(|| "Mentor queue · no event selected".into());
    draw_table(
        frame,
        app,
        area,
        rows,
        ["#", "Team", "State", "Goals", "Flag", "Notes"],
        Some(app.selected),
        &title,
    );
}

/// Commit type tag and color from a conventional-commit style message.
fn commit_tag(msg: &str, theme: &Theme) -> (Color, &'static str) {
    let msg = msg.to_ascii_lowercase();
    let has = |prefixes: &[&str]| prefixes.iter().any(|p| msg.starts_with(p));
    if has(&["feat", "add"]) {
        (Color::LightGreen, "[+]")
    } else if has(&["fix", "revert", "bug"]) {
        (Color::LightRed, "[-]")
    } else if has(&["perf", "opt"]) {
        (Color::LightMagenta, "[*]")
    } else if has(&["chore", "refactor"]) {
        (Color::LightYellow, "[~]")
    } else if has(&["docs", "style"]) {
        (Color::LightCyan, "[#]")
    } else if has(&["test"]) {
        (Color::Blue, "[?]")
    } else {
        (theme.fg, "[.]")
    }
}

/// Section divider inside the team dashboard: a top rule with a title.
fn section<'a>(theme: &Theme, title: &'a str) -> Block<'a> {
    Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(theme.border))
        .title(Span::styled(format!(" {title} "), Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)))
}

/// Single-team dashboard, shown full screen (Team screen) or as a popup over another tab.
fn draw_team(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let area = if app.team_popup {
        let popup = centered_rect(94, area.height.saturating_mul(96) / 100, area);
        frame.render_widget(Clear, popup);
        popup
    } else {
        area
    };
    let (Some(paths), Some(team_id)) = (&app.event, app.team_id) else {
        return;
    };
    let loaded = read_config(&paths.config)
        .and_then(|config| team_by_id(&config, team_id).cloned())
        .and_then(|team| load_mentor(paths).map(|m| (team, m)));
    let (team, mentor) = match loaded {
        Ok(v) => v,
        Err(error) => {
            frame.render_widget(
                Paragraph::new(error)
                    .block(panel(&app.theme, "Team dashboard"))
                    .style(Style::default().fg(app.theme.err).bg(app.theme.bg))
                    .wrap(Wrap { trim: true }),
                area,
            );
            return;
        }
    };
    let theme = &app.theme;
    let dim = Style::default().fg(theme.dim);
    let bold = |color: Color| Style::default().fg(color).add_modifier(Modifier::BOLD);
    let activity = stats(paths, &team);
    let data = mentor.get(&team.id.to_string()).cloned().unwrap_or_default();
    let judging = crate::judging::Judging::load(&paths.config).unwrap_or_default();
    let slides = judging.slide_files(&paths.config, team.id);
    let is_pdf = |p: &std::path::PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let has_pdf = slides.iter().any(is_pdf);
    let has_deck = slides.iter().any(|p| !is_pdf(p));
    let mark = |ok: bool| if ok { "✓" } else { "✗" };
    let mark_color = |ok: bool| if ok { theme.ok } else { theme.err };

    let outer = panel(theme, format!(" TEAM #{:02} · {} ", team.id, team.name.to_uppercase()));
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let goals_done = data.goals.iter().filter(|g| g.done).count();
    let lower_height = (data.goals.len().max(5) as u16 + 1).min(9);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),                               // header
            Constraint::Length(3),                               // KPI strip
            Constraint::Length(team.members.len() as u16 + 2),   // members
            Constraint::Length(6),                               // recent commits (5)
            Constraint::Length(lower_height),                    // goals | judging
            Constraint::Length(3),                               // notes
            Constraint::Length(2),                               // keys
            Constraint::Min(0),
        ])
        .split(inner);

    // Header
    let state_str = state(paths, &team, &activity);
    let repo_short = team.repo.trim_end_matches('/').rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or("-");
    let halves = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(rows[0]);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(clip_words(team.project.as_deref().unwrap_or(&team.name), 60), bold(theme.fg))),
            Line::from(vec![
                Span::styled("Leader: ", dim),
                Span::raw(team.members.first().map_or("-", |m| m.name.as_str()).to_string()),
                Span::styled("   Phone: ", dim),
                Span::raw(team.phone.clone().unwrap_or_else(|| "-".into())),
            ]),
        ]),
        halves[0],
    );
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec![
                Span::styled(format!("● {state_str}"), bold(state_color(theme, state_str))),
                Span::styled(
                    team.locked_at.as_ref().map_or(String::new(), |at| format!("   LOCKED {at}")),
                    bold(theme.warn),
                ),
                Span::styled("      Seat ", dim),
                Span::styled(team.seat.clone().unwrap_or_else(|| "-".into()), bold(theme.accent)),
            ]),
            Line::from(vec![Span::styled("Repo: ", dim), Span::raw(repo_short.to_string())]),
        ]),
        halves[1],
    );

    // KPI strip
    let pitch = if slides.is_empty() {
        "missing".to_string()
    } else {
        format!("{} {}", if has_pdf { "PDF" } else { "PPTX" }, mark(has_pdf || has_deck))
    };
    let kpis = [
        ("MEMBERS", team.members.len().to_string()),
        ("COMMITS", activity.commits.to_string()),
        ("LAST ACTIVITY", ago(activity.last)),
        ("GOALS", format!("{goals_done}/{}", data.goals.len())),
        ("PITCH", pitch),
    ];
    let strip = section(theme, "");
    let strip_area = strip.inner(rows[1]);
    frame.render_widget(strip, rows[1]);
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Ratio(1, 5); 5])
        .split(strip_area);
    for ((label, value), col) in kpis.iter().zip(cols.iter()) {
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(*label, dim)),
                Line::from(Span::styled(value.clone(), bold(theme.accent))),
            ])
            .alignment(Alignment::Center),
            *col,
        );
    }

    // Members & contributions
    let member_stats: Vec<(String, usize, Option<i64>)> = team
        .members
        .iter()
        .map(|m| {
            let (commits, last) = member_commit_summary(&activity, m);
            (m.name.clone(), commits, last)
        })
        .collect();
    let top = member_stats.iter().map(|m| m.1).max().unwrap_or(0).max(1);
    let member_rows = member_stats.iter().map(|(name, commits, last)| {
        Row::new(vec![
            Cell::from(name.clone()),
            Cell::from(commits.to_string()).style(bold(theme.accent)),
            Cell::from(ago(*last)).style(dim),
            Cell::from("█".repeat(commits * 16 / top)).style(Style::default().fg(theme.accent2)),
        ])
    });
    frame.render_widget(
        Table::new(
            member_rows,
            [Constraint::Percentage(34), Constraint::Length(9), Constraint::Length(13), Constraint::Min(10)],
        )
        .header(Row::new(["Member", "Commits", "Last active", "Contribution"]).style(dim.add_modifier(Modifier::BOLD)))
        .block(section(theme, "MEMBERS & CONTRIBUTIONS")),
        rows[2],
    );

    // Recent commits: time (HH:MM), tag, author first name, subject
    // All remote branches; commits off the default branch get a [branch] tag.
    let reference = ref_name(paths, &team);
    let max_commits = rows[3].height.saturating_sub(1).max(1).to_string();
    let log = if activity.branches.is_empty() {
        Err("no local repository history".to_string())
    } else {
        git_cached(
            paths,
            &team,
            &[
                "log",
                "--remotes=origin",
                "--source",
                "-n",
                &max_commits,
                "--format=%ad\x1f%an\x1f%S\x1f%s",
                "--date=format-local:%H:%M",
            ],
        )
    };
    let commit_lines: Vec<Line> = match log {
        Ok(log) if !log.trim().is_empty() => log
            .lines()
            .filter_map(|line| {
                let mut fields = line.splitn(4, '\x1f');
                Some((fields.next()?, fields.next()?, fields.next()?, fields.next()?))
            })
            .map(|(time, author, source, msg)| {
                let (color, tag) = commit_tag(msg, theme);
                let first = author.split_whitespace().next().unwrap_or(author);
                let branch = if source == reference || source.ends_with("/HEAD") {
                    String::new()
                } else {
                    format!("[{}] ", source.strip_prefix("origin/").unwrap_or(source))
                };
                Line::from(vec![
                    Span::styled(format!("{time} "), dim),
                    Span::styled(format!("{tag} "), Style::default().fg(color)),
                    Span::styled(format!("{first:<12}"), Style::default().fg(Color::Cyan)),
                    Span::styled(branch, Style::default().fg(theme.warn)),
                    Span::raw(msg.to_string()),
                ])
            })
            .collect(),
        Ok(_) => vec![Line::from(Span::styled("No commits yet.", dim))],
        Err(error) => vec![Line::from(Span::styled(error, dim))],
    };
    let branch_names: Vec<&str> = activity.branches.iter().map(|(name, _)| name.as_str()).collect();
    let commits_title = format!("RECENT COMMITS · branches: {}", branch_names.join(", "));
    frame.render_widget(Paragraph::new(commit_lines).block(section(theme, &commits_title)), rows[3]);

    // Goals | Judging & presentation
    let lower = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[4]);
    let goal_items: Vec<ListItem> = if data.goals.is_empty() {
        vec![ListItem::new(Span::styled("No goals yet · g to add", dim))]
    } else {
        data.goals
            .iter()
            .map(|goal| {
                ListItem::new(Line::from(vec![
                    Span::styled(format!("[{}] ", if goal.done { "✓" } else { " " }), Style::default().fg(if goal.done { theme.ok } else { theme.warn })),
                    Span::raw(goal.t.clone()),
                ]))
            })
            .collect()
    };
    let mut goal_state = ListState::default();
    if !data.goals.is_empty() {
        goal_state.select(Some(app.goal_index.min(data.goals.len() - 1)));
    }
    frame.render_stateful_widget(
        List::new(goal_items)
            .block(section(theme, "PROJECT GOALS"))
            .highlight_style(Style::default().bg(theme.sel)),
        lower[0],
        &mut goal_state,
    );
    let day_line = |day: usize| {
        let value = match (judging.total(team.id, day), judging.score(team.id, day)) {
            (Some(total), Some(s)) => format!(
                "{total}/{}{}",
                judging.day_max(day),
                if s.locked { "" } else { " (draft)" }
            ),
            _ => "-".into(),
        };
        Line::from(vec![Span::styled(format!("Day {:<12}", day + 1), dim), Span::styled(value, bold(theme.fg))])
    };
    let presence = judging.tally(team.id, None);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec![
                Span::styled(format!("{:<16}", "Presence"), dim),
                Span::styled(scores::presence_text(&presence), bold(theme.fg)),
            ]),
            day_line(0),
            day_line(1),
            Line::from(vec![
                Span::styled(format!("{:<16}", "Result"), dim),
                Span::styled(format!("{:.0}%", judging.weighted(team.id)), bold(theme.accent)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled(format!("{:<14}", "Presentation"), dim),
                Span::styled(format!("{} PPTX  ", mark(has_deck)), Style::default().fg(mark_color(has_deck))),
                Span::styled(format!("{} PDF", mark(has_pdf)), Style::default().fg(mark_color(has_pdf))),
            ]),
        ])
        .block(section(theme, "JUDGING & PRESENTATION")),
        lower[1],
    );

    // Mentor notes: newest two (notes are stored newest first)
    let notes: Vec<Line> = if data.notes.is_empty() {
        vec![Line::from(Span::styled("No notes yet · n to add", dim))]
    } else {
        data.notes
            .iter()
            .take(2)
            .map(|note| Line::from(vec![Span::styled("• ", Style::default().fg(theme.accent)), Span::raw(note.text.clone()), Span::styled(format!("  {}", note.ts), dim)]))
            .collect()
    };
    frame.render_widget(Paragraph::new(notes).block(section(theme, "MENTOR NOTES")), rows[5]);

    // Keys
    let keys = [("r", "Refresh"), ("R", "All"), ("e", "Edit"), ("M", "Member"), ("o", "Open repo"), ("g", "Goal"), ("Space", "Toggle"), ("s", "Score"), ("p", "Pitch"), ("n", "Note"), ("f", "Fetch"), ("u", "Pull"), ("m", "Flag"), ("Esc", "Back")];
    let key_spans: Vec<Span> = keys
        .iter()
        .flat_map(|(k, label)| [Span::styled(format!("[{k}] "), bold(theme.accent)), Span::raw(format!("{label}  "))])
        .collect();
    frame.render_widget(Paragraph::new(Line::from(key_spans)).block(section(theme, "")), rows[6]);
}

#[cfg(any())]
fn draw_settings(frame: &mut Frame<'_>, app: &AppState, area: Rect) {
    let mut lines = vec![
        Line::from(Span::styled(
            "Themes",
            Style::default()
                .fg(app.theme.accent)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "↑/↓ move · Enter save · t cycle",
            Style::default().fg(app.theme.dim),
        )),
    ];
    for (index, name) in Theme::NAMES.iter().enumerate() {
        let swatch = Theme::builtin(name).unwrap_or_else(|_| Theme::monochrome());
        let style = if index == app.settings_selection {
            Style::default().fg(app.theme.fg).bg(app.theme.sel)
        } else {
            Style::default().fg(app.theme.fg)
        };
        lines.push(Line::from(vec![
            Span::styled(
                if index == app.settings_selection {
                    "▌ "
                } else {
                    "  "
                },
                Style::default().fg(app.theme.accent),
            ),
            Span::styled(*name, style),
            Span::raw("  "),
            Span::styled("██", Style::default().fg(swatch.accent)),
            Span::styled("██", Style::default().fg(swatch.accent2)),
            Span::styled("██", Style::default().fg(swatch.ok)),
            Span::styled("██", Style::default().fg(swatch.warn)),
            Span::styled("██", Style::default().fg(swatch.err)),
            Span::styled("██", Style::default().fg(swatch.sel)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Border",
        Style::default()
            .fg(app.theme.accent)
            .add_modifier(Modifier::BOLD),
    )));
    for (offset, border) in ["Rounded", "Plain", "Double"].iter().enumerate() {
        let index = 6 + offset;
        lines.push(Line::from(vec![
            Span::styled(
                if index == app.settings_selection {
                    "▌ "
                } else {
                    "  "
                },
                Style::default().fg(app.theme.accent),
            ),
            Span::styled(
                *border,
                if index == app.settings_selection {
                    Style::default().fg(app.theme.fg).bg(app.theme.sel)
                } else {
                    Style::default().fg(app.theme.fg)
                },
            ),
        ]));
    }
    lines.push(Line::from(Span::styled(
        "Accent",
        Style::default()
            .fg(app.theme.accent)
            .add_modifier(Modifier::BOLD),
    )));
    for (offset, accent) in ["Theme default", "Accent 2", "OK", "Warning"]
        .iter()
        .enumerate()
    {
        let index = 9 + offset;
        lines.push(Line::from(vec![
            Span::styled(
                if index == app.settings_selection {
                    "▌ "
                } else {
                    "  "
                },
                Style::default().fg(app.theme.accent),
            ),
            Span::styled(
                *accent,
                if index == app.settings_selection {
                    Style::default().fg(app.theme.fg).bg(app.theme.sel)
                } else {
                    Style::default().fg(app.theme.fg)
                },
            ),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Generated theme.toml · read only",
        Style::default().fg(app.theme.dim),
    )));
    let preview = toml::to_string_pretty(&app.theme_file)
        .unwrap_or_else(|_| "[theme]\nname = \"tokyo-night\"".into());
    lines.extend(preview.lines().map(|line| {
        Line::from(Span::styled(
            line.to_string(),
            Style::default().fg(app.theme.dim),
        ))
    }));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Event rules",
        Style::default()
            .fg(app.theme.accent)
            .add_modifier(Modifier::BOLD),
    )));
    match app
        .event
        .as_ref()
        .and_then(|paths| read_config(&paths.config).ok())
    {
        Some(config) if !config.rules.is_empty() => {
            lines.extend(
                config
                    .rules
                    .iter()
                    .map(|rule| Line::from(format!("  {rule}"))),
            );
        }
        Some(_) => lines.push(Line::from(Span::styled(
            "-",
            Style::default().fg(app.theme.dim),
        ))),
        None => lines.push(Line::from(Span::styled(
            "No event selected",
            Style::default().fg(app.theme.dim),
        ))),
    }
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(panel(&app.theme, "Settings · theme preview"))
            .style(Style::default().fg(app.theme.fg).bg(app.theme.bg))
            .wrap(Wrap { trim: true }),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::{clamp_table_selection, readiness_percent};

    #[test]
    fn computes_readiness_from_completed_items() {
        assert_eq!(readiness_percent(3, 6), 50);
        assert_eq!(readiness_percent(8, 6), 100);
        assert_eq!(readiness_percent(0, 0), 0);
    }

    #[test]
    fn clamps_table_selection_without_underflow_on_empty_tables() {
        assert_eq!(clamp_table_selection(Some(0), 0), None);
        assert_eq!(clamp_table_selection(Some(4), 3), Some(2));
    }
}
