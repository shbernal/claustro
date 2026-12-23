use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Tabs, Wrap};

use super::app::{App, KEYS, Overlay, Tab};
use crate::age;
use crate::live::{LiveSession, Status, tilde};
use crate::saved::{SAVED_MARK, SavedView, State};
use crate::transcript::Transcript;

/// Below this width the detail goes under the list.
const WIDE: u16 = 100;

pub fn draw(frame: &mut Frame, app: &App) {
    let [tabs, main, status, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    draw_tabs(frame, app, tabs);
    let [list, detail] = if main.width >= WIDE {
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(main)
    } else {
        Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(main)
    };
    draw_list(frame, app, list);
    draw_detail(frame, app, detail);
    draw_status(frame, app, status);
    draw_footer(frame, app, footer);
    draw_overlay(frame, app);
}

fn draw_tabs(frame: &mut Frame, app: &App, area: Rect) {
    let live = format!(" Live {} · {} busy ", app.live.len(), app.busy_count());
    let saved = format!(
        " Saved {} · {} running ",
        app.views.len(),
        app.running_count()
    );
    let tabs = Tabs::new([live, saved])
        .select(app.tab.index())
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD))
        .divider("│");
    let [left, right] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(12)]).areas(area);
    frame.render_widget(tabs, left);
    if app.refreshing {
        frame.render_widget(Line::from("refreshing").dark_gray().right_aligned(), right);
    }
}

fn draw_list(frame: &mut Frame, app: &App, area: Rect) {
    let rows = app.rows(app.tab);
    let filter = &app.filter[app.tab.index()];
    let mut title = match app.tab {
        Tab::Live => " Running ".to_owned(),
        Tab::Saved => " Saved ".to_owned(),
    };
    if app.filtering || !filter.is_empty() {
        title = format!(" /{filter}{} ", if app.filtering { "▏" } else { "" });
    }
    let width = area.width.saturating_sub(4) as usize;
    let items: Vec<ListItem> = rows
        .iter()
        .map(|&(_, i)| match app.tab {
            Tab::Live => live_row(app, &app.live[i], width),
            Tab::Saved => saved_row(app, &app.views[i], width),
        })
        .collect();
    let empty = items.is_empty();
    let list = List::new(items)
        .block(Block::bordered().title(title))
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("▌");
    let offset = &app.list_offset[app.tab.index()];
    let mut state = ListState::default()
        .with_offset(offset.get())
        .with_selected((!empty).then(|| app.cursor()));
    frame.render_stateful_widget(list, area, &mut state);
    offset.set(state.offset());
    if empty {
        let text = if !app.loaded {
            "loading…"
        } else if !filter.is_empty() {
            "nothing matches the filter"
        } else {
            match app.tab {
                Tab::Live => "no session running",
                Tab::Saved => "nothing saved yet",
            }
        };
        let inner = area.inner(ratatui::layout::Margin::new(2, 1));
        frame.render_widget(Line::from(text).dark_gray(), inner);
    }
}

fn live_row<'a>(app: &App, session: &'a LiveSession, width: usize) -> ListItem<'a> {
    let (glyph, color) = status_glyph(session.status);
    let target = session.place();
    let saved = if app.is_saved(&session.key) {
        SAVED_MARK
    } else {
        " "
    };
    let name_width = 22.min(width / 3);
    let rest = width.saturating_sub(name_width + 7 + 2 + 2 + 2 + 13);
    ListItem::new(Line::from(vec![
        Span::styled(format!("{glyph} "), Style::new().fg(color)),
        Span::raw(format!("{:<7}", session.key.provider.label())).cyan(),
        Span::raw(fit(&session.name, name_width)).bold(),
        Span::raw("  "),
        Span::raw(fit(&short_path(&tilde(&session.cwd), rest), rest)).dark_gray(),
        Span::raw("  "),
        Span::raw(fit(target, 12)).cyan(),
        Span::styled(format!(" {saved}"), Style::new().fg(Color::Yellow)),
    ]))
}

fn saved_row<'a>(app: &App, view: &'a SavedView, width: usize) -> ListItem<'a> {
    let (state, color) = state_label(view.state);
    let name_width = 16.min(width / 3);
    let fixed = 15 + name_width + 2 + 4 + 2;
    // The note matters more than the cwd, which the name usually echoes.
    let cwd_width = if width >= fixed + 16 + 2 + 24 { 16 } else { 0 };
    let note_width = width.saturating_sub(fixed + if cwd_width > 0 { cwd_width + 2 } else { 0 });
    let note = view.entry.note.lines().next().unwrap_or("");
    let mut spans = vec![
        Span::styled(format!("{state:<7} "), Style::new().fg(color)),
        Span::raw(format!("{:<7}", view.entry.key.provider.label())).cyan(),
        Span::raw(fit(&view.entry.name, name_width)).bold(),
        Span::raw("  "),
    ];
    if cwd_width > 0 {
        let cwd = short_path(&tilde(&view.entry.cwd), cwd_width);
        spans.push(Span::raw(fit(&cwd, cwd_width)).dark_gray());
        spans.push(Span::raw("  "));
    }
    spans.push(Span::raw(format!("{:>4}", age(view.entry.saved_at, app.now))).dark_gray());
    spans.push(Span::raw("  "));
    spans.push(Span::raw(fit(note, note_width)));
    ListItem::new(Line::from(spans))
}

fn status_glyph(status: Status) -> (&'static str, Color) {
    match status {
        Status::Busy => ("●", Color::Yellow),
        Status::Idle => ("○", Color::Green),
        Status::Unknown => ("?", Color::DarkGray),
    }
}

fn state_label(state: State) -> (&'static str, Color) {
    let color = match state {
        State::Running => Color::Green,
        State::Parked => Color::Blue,
        State::Unknown | State::Gone => Color::DarkGray,
    };
    (state.label(), color)
}

fn draw_detail(frame: &mut Frame, app: &App, area: Rect) {
    let text = match app.tab {
        Tab::Live => app.selected_live().map(|s| live_detail(app, s)),
        Tab::Saved => app.selected_view().map(|v| saved_detail(app, v)),
    }
    .unwrap_or_default();
    let detail = Paragraph::new(text)
        .block(Block::bordered().title(" Detail "))
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0));
    frame.render_widget(detail, area);
}

fn live_detail<'a>(app: &'a App, s: &'a LiveSession) -> Text<'a> {
    let mut lines = vec![title_line(s.title().unwrap_or(&s.name)), Line::default()];
    let (glyph, color) = status_glyph(s.status);
    lines.push(Line::from(vec![
        label("status"),
        Span::styled(
            format!("{glyph} {}", s.status.label()),
            Style::new().fg(color),
        ),
        Span::raw(format!("  pid {}", s.pid)).dark_gray(),
    ]));
    lines.push(field("name", &s.name));
    lines.push(field("cwd", &tilde(&s.cwd)));
    lines.push(field("session", &s.key.session_id));
    lines.push(match &s.pane {
        Some(pane) => Line::from(vec![
            label(pane.backend.label()),
            Span::raw(pane.target.clone()).cyan(),
            Span::raw(format!("  {} {}", pane.title, pane.id)).dark_gray(),
        ]),
        None => field("where", s.host.as_deref().unwrap_or("-")),
    });
    lines.push(field(
        "started",
        &format!(
            "{} ago, active {} ago",
            age(s.started_at, app.now),
            age(s.active_at, app.now)
        ),
    ));
    if let Some(note) = app.note(&s.key) {
        section(&mut lines, "Note", note);
    }
    transcript_sections(&mut lines, s.transcript.as_ref());
    Text::from(lines)
}

fn saved_detail<'a>(app: &'a App, v: &'a SavedView) -> Text<'a> {
    let e = &v.entry;
    let title = v
        .transcript
        .as_ref()
        .and_then(|t| t.title.as_deref())
        .or(e.title.as_deref())
        .unwrap_or(&e.name);
    let mut lines = vec![title_line(title), Line::default()];
    let (state, color) = state_label(v.state);
    let mut state_line = vec![label("state"), Span::styled(state, Style::new().fg(color))];
    if let Some(live) = &v.live {
        state_line
            .push(Span::raw(format!("  {}  pid {}", live.status.label(), live.pid)).dark_gray());
    }
    lines.push(Line::from(state_line));
    lines.push(field("name", &e.name));
    lines.push(field("cwd", &tilde(&e.cwd)));
    lines.push(field("session", &e.key.session_id));
    if let Some(pane) = v.live.as_ref().and_then(|l| l.pane.as_ref()) {
        lines.push(Line::from(vec![
            label(pane.backend.label()),
            Span::raw(pane.target.clone()).cyan(),
            Span::raw(format!("  {} {}", pane.title, pane.id)).dark_gray(),
        ]));
    }
    lines.push(field(
        "saved",
        &format!(
            "{} ago, edited {} ago",
            age(e.saved_at, app.now),
            age(e.updated_at, app.now)
        ),
    ));
    if !e.note.is_empty() {
        section(&mut lines, "Note", &e.note);
    }
    transcript_sections(&mut lines, v.transcript.as_ref());
    Text::from(lines)
}

fn transcript_sections<'a>(lines: &mut Vec<Line<'a>>, transcript: Option<&'a Transcript>) {
    let Some(t) = transcript else {
        lines.push(Line::default());
        lines.push(Line::from("no transcript").dark_gray());
        return;
    };
    if let Some(prompt) = &t.last_prompt {
        section(lines, "Last prompt", prompt);
    }
    if let Some(answer) = &t.last_answer {
        section(lines, "Last answer", answer);
    }
}

fn title_line(title: &str) -> Line<'_> {
    Line::from(title).bold()
}

fn label(name: &str) -> Span<'static> {
    Span::raw(format!("{name:<9}")).dark_gray()
}

fn field<'a>(name: &str, value: &str) -> Line<'a> {
    Line::from(vec![label(name), Span::raw(value.to_owned())])
}

fn section<'a>(lines: &mut Vec<Line<'a>>, heading: &'a str, body: &'a str) {
    lines.push(Line::default());
    lines.push(Line::from(heading).bold().underlined());
    lines.extend(body.lines().map(Line::from));
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let line = match (&app.live_error, &app.notice) {
        (Some(error), Some(notice)) => Line::from(format!(
            "{} | {}",
            first_line(&notice.text),
            first_line(error)
        ))
        .red(),
        (Some(error), None) => Line::from(first_line(error).to_owned()).red(),
        (_, Some(notice)) if notice.error => Line::from(first_line(&notice.text).to_owned()).red(),
        (_, Some(notice)) => Line::from(first_line(&notice.text).to_owned()).green(),
        (None, None) => return,
    };
    frame.render_widget(line, area);
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let hints: &[(&str, &str)] = match (&app.overlay, app.filtering, app.tab) {
        (Some(Overlay::Confirm { .. }), _, _) => &[("y", "yes"), ("n/esc", "no")],
        (Some(Overlay::Help), _, _) => &[("any key", "close")],
        (Some(Overlay::Note { .. }), _, _) => &[
            ("enter", "save note"),
            ("ctrl-e", "$EDITOR"),
            ("esc", "cancel"),
        ],
        (None, true, _) => &[("type", "filter"), ("enter", "keep"), ("esc", "clear")],
        (None, false, Tab::Live) => &[
            ("enter", "jump"),
            ("s", "save"),
            ("n", "note"),
            ("x", "kill"),
            ("X", "kill+pane"),
            ("K", "park"),
            ("/", "filter"),
            ("tab", "saved"),
            ("?", "help"),
            ("q", "quit"),
        ],
        (None, false, Tab::Saved) => &[
            ("enter", "jump/resume"),
            ("n", "note"),
            ("u", "unsave"),
            ("K", "park"),
            ("/", "filter"),
            ("tab", "live"),
            ("?", "help"),
            ("q", "quit"),
        ],
    };
    let spans: Vec<Span> = hints
        .iter()
        .flat_map(|(key, what)| {
            [
                Span::raw(*key).bold(),
                Span::raw(format!(" {what}  ")).dark_gray(),
            ]
        })
        .collect();
    frame.render_widget(Line::from(spans), area);
}

fn draw_overlay(frame: &mut Frame, app: &App) {
    let Some(overlay) = &app.overlay else {
        return;
    };
    let (title, text) = match overlay {
        Overlay::Confirm { message, .. } => (" Confirm ", Text::from(message.as_str())),
        Overlay::Help => (" Keys ", help_text()),
        Overlay::Note { text, .. } => (
            " Note ",
            Text::from(Line::from(vec![
                Span::raw(text.as_str()),
                Span::raw("▏").dark_gray(),
            ])),
        ),
    };
    let area = frame.area();
    let width = area.width.saturating_sub(4).min(72);
    let inner_width = width.saturating_sub(2).max(1) as usize;
    let lines: usize = text
        .lines
        .iter()
        .map(|line| line.width().div_ceil(inner_width).max(1))
        .sum();
    let lines = lines as u16;
    let height = (lines + 2).min(area.height);
    let popup = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .block(Block::bordered().title(title).yellow()),
        popup,
    );
}

fn help_text() -> Text<'static> {
    let key_width = KEYS
        .iter()
        .map(|(key, ..)| key.chars().count())
        .max()
        .unwrap_or(0);
    KEYS.iter()
        .map(|(key, tab, what)| {
            Line::from(vec![
                Span::raw(format!("{key:<key_width$}  ")).bold(),
                Span::raw(format!("{tab:<5}  ")).dark_gray(),
                Span::raw(*what),
            ])
        })
        .collect()
}

/// Pads or cuts `text` to exactly `width` characters.
fn fit(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        format!("{text}{}", " ".repeat(width - count))
    } else if width == 0 {
        String::new()
    } else {
        let cut: String = text.chars().take(width - 1).collect();
        format!("{cut}…")
    }
}

/// Keeps the end of a path that does not fit: `…/concepts/claustro`.
fn short_path(path: &str, width: usize) -> String {
    let count = path.chars().count();
    if count <= width || width < 2 {
        return path.to_owned();
    }
    let tail: String = path.chars().skip(count - (width - 1)).collect();
    format!("…{tail}")
}
