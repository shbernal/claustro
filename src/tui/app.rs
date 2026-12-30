use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;

use jiff::Timestamp;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::actions::Outcome;
use crate::host::Backend;
use crate::live::{Key, LiveSession, Pane, Status};
use crate::saved::{self, SavedView, State, Store};
use crate::transcript::Transcript;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Live,
    Saved,
}

impl Tab {
    pub fn index(self) -> usize {
        match self {
            Tab::Live => 0,
            Tab::Saved => 1,
        }
    }
}

/// What the background refresher delivers.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub live: crate::live::Scan,
    /// Transcripts of saved sessions that are not running, by session id.
    pub transcripts: HashMap<Key, Option<Transcript>>,
    pub at: Timestamp,
}

/// What the event loop does after a key, outside the app state.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    Refresh,
    Act(Action),
    /// Edit a note in `$EDITOR`, then hand it to `App::finish_note`.
    Editor {
        key: Key,
        text: String,
    },
}

/// A side effect on sessions or tmux, run by the event loop through `actions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Jump {
        key: Key,
        pid: u32,
        pane: Pane,
    },
    Resume {
        key: Key,
        name: String,
        cwd: PathBuf,
    },
    StopWriter {
        key: Key,
        pid: u32,
        start_ticks: u64,
        pane: Option<Pane>,
    },
    Kill {
        pid: u32,
        key: Key,
    },
    KillWithPane {
        pid: u32,
        key: Key,
        pane: Pane,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    Act(Action),
    /// Save the session (when not saved), then act.
    Park(Action),
    Unsave(Key),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    Confirm {
        message: String,
        then: Confirmed,
    },
    /// Single-line note editor.
    Note {
        key: Key,
        text: String,
    },
    /// The key bindings, `KEYS`.
    Help,
}

/// Every key binding: keys, the tabs where they work, what they do. Shown by `?`.
pub const KEYS: &[(&str, &str, &str)] = &[
    ("enter", "live", "jump to the session's pane or window"),
    (
        "enter",
        "saved",
        "running: jump; parked: resume in a new tab",
    ),
    ("s", "live", "save with a note; if saved, show it in Saved"),
    ("n", "both", "edit the note; ctrl-e there opens $EDITOR"),
    ("u", "saved", "unsave"),
    ("x", "live", "kill the process, keep the pane"),
    ("X", "live", "kill the process and close its pane"),
    ("K", "both", "park: save, then kill and close the pane"),
    ("/", "both", "filter by name, cwd, title or note"),
    ("j k ↑ ↓", "both", "move the cursor (wraps at the ends)"),
    ("g G home end", "both", "first, last session"),
    ("tab 1 2", "both", "switch tabs"),
    ("space pgdn pgup", "both", "scroll the detail panel"),
    ("ctrl-d ctrl-u", "both", "scroll the detail panel"),
    ("r", "both", "refresh"),
    ("?", "both", "this help"),
    ("q ctrl-c", "both", "quit"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

pub struct App {
    pub tab: Tab,
    pub live: Vec<LiveSession>,
    /// `None` when the store failed to load; the error is in `notice`.
    pub store: Option<Store>,
    pub transcripts: HashMap<Key, Option<Transcript>>,
    pub views: Vec<SavedView>,
    pub now: Timestamp,
    /// Selected session id per tab, kept across refreshes.
    selected: [Option<Key>; 2],
    cursor: [usize; 2],
    /// First visible row of each tab's list, kept between frames so the view only scrolls when the cursor reaches an edge.
    pub list_offset: [Cell<usize>; 2],
    pub filter: [String; 2],
    /// The filter of the current tab is being typed.
    pub filtering: bool,
    pub scroll: u16,
    pub overlay: Option<Overlay>,
    /// Latest error or message, shown in the status line.
    pub notice: Option<Notice>,
    failures: Vec<(crate::live::Provider, String)>,
    pub live_error: Option<String>,
    pub refreshing: bool,
    pub loaded: bool,
}

impl App {
    pub fn new(store: anyhow::Result<Store>, now: Timestamp) -> Self {
        let (store, notice) = match store {
            Ok(store) => (Some(store), None),
            Err(error) => (None, Some(Notice::error(format!("{error:#}")))),
        };
        let mut app = Self {
            tab: Tab::Live,
            live: Vec::new(),
            store,
            transcripts: HashMap::new(),
            views: Vec::new(),
            now,
            selected: [None, None],
            cursor: [0, 0],
            list_offset: Default::default(),
            filter: [String::new(), String::new()],
            filtering: false,
            scroll: 0,
            overlay: None,
            notice,
            failures: vec![],
            live_error: None,
            refreshing: true,
            loaded: false,
        };
        app.rebuild();
        app
    }

    /// Session ids the refresher looks transcripts up for.
    pub fn saved_ids(&self) -> Vec<Key> {
        self.store
            .iter()
            .flat_map(|s| s.entries.iter().map(|e| e.key.clone()))
            .collect()
    }

    pub fn apply(&mut self, snapshot: Snapshot) {
        self.live_error = snapshot.live.warning();
        self.failures = snapshot.live.failures;
        self.live
            .retain(|s| self.failures.iter().any(|(p, _)| *p == s.key.provider));
        self.live.extend(snapshot.live.sessions);
        self.live.sort_by_key(|s| std::cmp::Reverse(s.active_at));
        if let Some(store) = self.store.as_mut()
            && store.follow_names(&self.live)
            && let Err(error) = store.write()
        {
            self.notice = Some(Notice::error(format!("{error:#}")));
        }
        self.transcripts = snapshot.transcripts;
        self.now = snapshot.at;
        self.refreshing = false;
        self.loaded = true;
        self.rebuild();
    }

    /// Recomputes the saved views and keeps each tab's selection on its session.
    fn rebuild(&mut self) {
        let entries = self.store.as_ref().map_or(&[][..], |s| &s.entries[..]);
        self.views = saved::views(entries, &self.live, &self.failures, |id| {
            self.transcripts.get(id).cloned().flatten()
        });
        for tab in [Tab::Live, Tab::Saved] {
            let ids: Vec<Key> = self.rows(tab).iter().map(|r| r.0.to_owned()).collect();
            let i = tab.index();
            let position = self.selected[i]
                .as_ref()
                .and_then(|id| ids.iter().position(|row| row == id));
            self.cursor[i] = position.unwrap_or(self.cursor[i].min(ids.len().saturating_sub(1)));
            let id = ids.get(self.cursor[i]).cloned();
            if id != self.selected[i] && tab == self.tab {
                self.scroll = 0;
            }
            self.selected[i] = id;
        }
    }

    pub fn is_saved(&self, key: &Key) -> bool {
        self.store.as_ref().is_some_and(|s| s.get(key).is_some())
    }

    pub fn note(&self, key: &Key) -> Option<&str> {
        let note = &self.store.as_ref()?.get(key)?.note;
        (!note.is_empty()).then_some(note.as_str())
    }

    /// The visible rows of a tab: session id and index into `live` or `views`.
    pub fn rows(&self, tab: Tab) -> Vec<(&Key, usize)> {
        let filter = self.filter[tab.index()].to_lowercase();
        let hit = |fields: &[&str]| {
            filter.is_empty() || fields.iter().any(|f| f.to_lowercase().contains(&filter))
        };
        match tab {
            Tab::Live => self
                .live
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    hit(&[
                        s.key.provider.label(),
                        &s.name,
                        &s.cwd.to_string_lossy(),
                        s.title().unwrap_or(""),
                        self.note(&s.key).unwrap_or(""),
                    ])
                })
                .map(|(i, s)| (&s.key, i))
                .collect(),
            Tab::Saved => self
                .views
                .iter()
                .enumerate()
                .filter(|(_, v)| {
                    hit(&[
                        v.entry.key.provider.label(),
                        &v.entry.name,
                        &v.entry.cwd.to_string_lossy(),
                        v.entry.title.as_deref().unwrap_or(""),
                        &v.entry.note,
                    ])
                })
                .map(|(i, v)| (&v.entry.key, i))
                .collect(),
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor[self.tab.index()]
    }

    pub fn selected_id(&self) -> Option<&str> {
        self.selected[self.tab.index()]
            .as_ref()
            .map(|k| k.session_id.as_str())
    }

    pub fn selected_live(&self) -> Option<&LiveSession> {
        let id = self.selected[Tab::Live.index()].as_ref()?;
        self.live.iter().find(|s| &s.key == id)
    }

    pub fn selected_view(&self) -> Option<&SavedView> {
        let id = self.selected[Tab::Saved.index()].as_ref()?;
        self.views.iter().find(|v| &v.entry.key == id)
    }

    pub fn busy_count(&self) -> usize {
        self.live
            .iter()
            .filter(|s| s.status == Status::Busy)
            .count()
    }

    pub fn running_count(&self) -> usize {
        self.views
            .iter()
            .filter(|v| v.state == State::Running)
            .count()
    }

    fn move_cursor(&mut self, delta: isize) {
        let len = self.rows(self.tab).len();
        if len == 0 {
            return;
        }
        let i = self.tab.index();
        let cursor = (self.cursor[i] as isize + delta).rem_euclid(len as isize);
        self.select_row(cursor as usize);
    }

    fn select_row(&mut self, cursor: usize) {
        let id = self.rows(self.tab).get(cursor).map(|r| r.0.to_owned());
        let i = self.tab.index();
        if id != self.selected[i] {
            self.scroll = 0;
        }
        self.cursor[i] = cursor;
        self.selected[i] = id;
    }

    pub fn switch_tab(&mut self, tab: Tab) {
        if tab != self.tab {
            self.tab = tab;
            self.filtering = false;
            self.scroll = 0;
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Effect {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Effect::Quit;
        }
        if self.overlay.is_some() {
            return self.on_overlay_key(key);
        }
        if self.filtering {
            self.on_filter_key(key);
            return Effect::None;
        }
        let page = 10;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('q') => return Effect::Quit,
            KeyCode::Esc if !self.filter[self.tab.index()].is_empty() => {
                self.filter[self.tab.index()].clear();
                self.rebuild();
            }
            KeyCode::Tab | KeyCode::BackTab => self.switch_tab(match self.tab {
                Tab::Live => Tab::Saved,
                Tab::Saved => Tab::Live,
            }),
            KeyCode::Char('1') => self.switch_tab(Tab::Live),
            KeyCode::Char('2') => self.switch_tab(Tab::Saved),
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1),
            KeyCode::Home | KeyCode::Char('g') => self.select_row(0),
            KeyCode::End | KeyCode::Char('G') => {
                self.select_row(self.rows(self.tab).len().saturating_sub(1));
            }
            KeyCode::PageDown | KeyCode::Char(' ') => {
                self.scroll = self.scroll.saturating_add(page)
            }
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(page),
            KeyCode::Char('d') if ctrl => self.scroll = self.scroll.saturating_add(page),
            KeyCode::Char('u') if ctrl => self.scroll = self.scroll.saturating_sub(page),
            KeyCode::Char('/') => self.filtering = true,
            KeyCode::Char('?') => self.overlay = Some(Overlay::Help),
            KeyCode::Char('r') => {
                self.refreshing = true;
                return Effect::Refresh;
            }
            KeyCode::Enter => return self.enter(),
            KeyCode::Char('s') if self.tab == Tab::Live => self.save_selected(),
            KeyCode::Char('u') if self.tab == Tab::Saved => self.ask_unsave(),
            KeyCode::Char('n') => return self.edit_note(),
            KeyCode::Char('x') if self.tab == Tab::Live => self.ask_kill(false, false),
            KeyCode::Char('X') if self.tab == Tab::Live => self.ask_kill(true, false),
            KeyCode::Char('K') => self.ask_kill(true, true),
            _ => {}
        }
        Effect::None
    }

    fn on_filter_key(&mut self, key: KeyEvent) {
        let filter = &mut self.filter[self.tab.index()];
        match key.code {
            KeyCode::Enter => self.filtering = false,
            KeyCode::Esc => {
                filter.clear();
                self.filtering = false;
            }
            KeyCode::Backspace => {
                filter.pop();
            }
            KeyCode::Char(c) => filter.push(c),
            _ => return,
        }
        self.rebuild();
    }

    fn on_overlay_key(&mut self, event: KeyEvent) -> Effect {
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        match self.overlay.take() {
            Some(Overlay::Confirm { message, then }) => match event.code {
                KeyCode::Char('y') | KeyCode::Enter => return self.confirmed(then),
                KeyCode::Char('n') | KeyCode::Esc => {}
                _ => self.overlay = Some(Overlay::Confirm { message, then }),
            },
            Some(Overlay::Note { key, mut text }) => match event.code {
                KeyCode::Char('e') if ctrl => return Effect::Editor { key, text },
                KeyCode::Enter => self.set_note(&key, text),
                KeyCode::Esc => {}
                code => {
                    match code {
                        KeyCode::Backspace => {
                            text.pop();
                        }
                        KeyCode::Char(c) if !ctrl => text.push(c),
                        _ => {}
                    }
                    self.overlay = Some(Overlay::Note { key, text });
                }
            },
            // Any key closes the help.
            Some(Overlay::Help) | None => {}
        }
        Effect::None
    }

    fn confirmed(&mut self, then: Confirmed) -> Effect {
        match then {
            Confirmed::Act(action) => Effect::Act(action),
            Confirmed::Park(action) => {
                let (key, pid) = match &action {
                    Action::StopWriter { key, pid, .. }
                    | Action::Kill { key, pid, .. }
                    | Action::KillWithPane { key, pid, .. } => (key, pid),
                    _ => return Effect::None,
                };
                let Some(session) = self
                    .live
                    .iter()
                    .find(|s| &s.key == key && s.pid == *pid)
                    .cloned()
                else {
                    self.notice = Some(Notice::error("Session changed before saving".into()));
                    return Effect::None;
                };
                if !self.with_store(|store, now| store.save(&session, None, now)) {
                    return Effect::None;
                }
                Effect::Act(action)
            }
            Confirmed::Unsave(key) => {
                let name = self
                    .store
                    .as_ref()
                    .and_then(|s| s.get(&key))
                    .map(|e| e.name.clone())
                    .unwrap_or_default();
                if self.with_store(|store, _| {
                    store.unsave(&key);
                }) {
                    self.notice = Some(Notice::info(format!("unsaved {name}")));
                }
                Effect::None
            }
        }
    }

    fn enter(&mut self) -> Effect {
        match self.tab {
            Tab::Live => {
                let Some(session) = self.selected_live() else {
                    return Effect::None;
                };
                match &session.pane {
                    Some(pane) => Effect::Act(Action::Jump {
                        key: session.key.clone(),
                        pid: session.pid,
                        pane: pane.clone(),
                    }),
                    None => {
                        self.notice = Some(Notice::error(format!(
                            "{} runs in {}; nothing to jump to",
                            session.name,
                            session.host.as_deref().unwrap_or("no known terminal")
                        )));
                        Effect::None
                    }
                }
            }
            Tab::Saved => {
                let Some(view) = self.selected_view() else {
                    return Effect::None;
                };
                let entry = &view.entry;
                match view.state {
                    State::Running => match view.live.as_ref().and_then(|l| l.pane.clone()) {
                        Some(pane) => Effect::Act(Action::Jump {
                            key: entry.key.clone(),
                            pid: view.live.as_ref().unwrap().pid,
                            pane,
                        }),
                        None => {
                            self.notice = Some(Notice::error(format!(
                                "{} runs in {}; nothing to jump to",
                                entry.name,
                                view.live
                                    .as_ref()
                                    .and_then(|l| l.host.as_deref())
                                    .unwrap_or("no known terminal")
                            )));
                            Effect::None
                        }
                    },
                    State::Parked if entry.cwd.is_dir() => Effect::Act(Action::Resume {
                        key: entry.key.clone(),
                        name: entry.name.clone(),
                        cwd: entry.cwd.clone(),
                    }),
                    State::Parked if entry.key.provider != crate::live::Provider::Claude => {
                        self.notice = Some(Notice::error(format!(
                            "Restore {} before resuming",
                            entry.cwd.display()
                        )));
                        Effect::None
                    }
                    State::Parked => {
                        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
                        self.overlay = Some(Overlay::Confirm {
                            message: format!(
                                "{} no longer exists. Resume {} from {}?",
                                entry.cwd.display(),
                                entry.name,
                                home.display()
                            ),
                            then: Confirmed::Act(Action::Resume {
                                key: entry.key.clone(),
                                name: entry.name.clone(),
                                cwd: home,
                            }),
                        });
                        Effect::None
                    }
                    State::Unknown => {
                        self.notice = Some(Notice::error(
                            "Discovery unavailable, cannot verify session".into(),
                        ));
                        Effect::None
                    }
                    State::Gone => {
                        self.notice = Some(Notice::error(format!(
                            "{} has no accessible transcript; it can only be unsaved",
                            entry.name
                        )));
                        Effect::None
                    }
                }
            }
        }
    }

    fn save_selected(&mut self) {
        let Some(session) = self.selected_live().cloned() else {
            return;
        };
        if self.is_saved(&session.key) {
            self.filter[Tab::Saved.index()].clear();
            self.selected[Tab::Saved.index()] = Some(session.key);
            self.switch_tab(Tab::Saved);
            self.rebuild();
            return;
        }
        if self.with_store(|store, now| store.save(&session, None, now)) {
            self.notice = Some(Notice::info(format!("saved {}", session.name)));
            self.overlay = Some(Overlay::Note {
                key: session.key,
                text: String::new(),
            });
        }
    }

    fn ask_unsave(&mut self) {
        if let Some(view) = self.selected_view() {
            self.overlay = Some(Overlay::Confirm {
                message: format!("Unsave {}? Its note is lost.", view.entry.name),
                then: Confirmed::Unsave(view.entry.key.clone()),
            });
        }
    }

    fn edit_note(&mut self) -> Effect {
        let Some(key) = self.selected[self.tab.index()].clone() else {
            return Effect::None;
        };
        let text = self.note(&key).unwrap_or("").to_owned();
        // The inline editor holds one line; a longer note goes to $EDITOR whole.
        if text.contains('\n') {
            return Effect::Editor { key, text };
        }
        self.overlay = Some(Overlay::Note { key, text });
        Effect::None
    }

    /// The result of editing a note in `$EDITOR`.
    pub fn finish_note(&mut self, key: &Key, edited: anyhow::Result<String>) {
        match edited {
            Ok(text) => self.set_note(key, text),
            Err(error) => self.notice = Some(Notice::error(format!("{error:#}"))),
        }
    }

    /// Sets the note, saving the session first when it is only live.
    fn set_note(&mut self, key: &Key, text: String) {
        let live = self.live.iter().find(|s| &s.key == key).cloned();
        self.with_store(|store, now| {
            if store.get(key).is_some() {
                store.set_note(key, text, now);
            } else if let Some(session) = &live {
                store.save(session, Some(text), now);
            }
        });
    }

    /// `x` (`with_pane: false`), `X`, and `K` (`park: true`).
    fn ask_kill(&mut self, with_pane: bool, park: bool) {
        let session = match self.tab {
            Tab::Live => self.selected_live().cloned(),
            Tab::Saved => self.selected_view().and_then(|v| v.live.clone()),
        };
        let Some(session) = session else {
            if self.tab == Tab::Saved && self.selected_view().is_some() {
                self.notice = Some(Notice::error("not running; nothing to park".to_owned()));
            }
            return;
        };
        if self
            .failures
            .iter()
            .any(|(p, _)| *p == session.key.provider)
            || (session.key.provider != crate::live::Provider::Claude
                && !session.writer.is_some_and(|w| w.exclusive))
        {
            self.notice = Some(Notice::error(
                "Cannot verify an exclusive process. Save or jump instead.".into(),
            ));
            return;
        }
        let name = &session.name;
        let kill = Action::Kill {
            pid: session.pid,
            key: session.key.clone(),
        };
        let (action, message) = match (&session.pane, with_pane) {
            (_, false) => (
                kill,
                format!("Kill {name} (pid {})? Its pane stays.", session.pid),
            ),
            (Some(pane), true) if pane.closable() => (
                Action::KillWithPane {
                    pid: session.pid,
                    key: session.key.clone(),
                    pane: pane.clone(),
                },
                format!("Kill {name} and close its pane {}?", pane.target),
            ),
            (Some(pane), true) if pane.backend == Backend::Window => (
                kill,
                format!(
                    "Its {} window stays. Kill only {name} (pid {})?",
                    pane.target, session.pid
                ),
            ),
            (Some(pane), true) => (
                kill,
                format!(
                    "Pane {} runs other processes, so it stays. Kill only {name} (pid {})?",
                    pane.target, session.pid
                ),
            ),
            (None, true) => (
                kill,
                format!(
                    "{name} is not in a pane claustro can close. Kill it (pid {})?",
                    session.pid
                ),
            ),
        };
        let action = match (session.key.provider, session.writer) {
            (crate::live::Provider::Codex | crate::live::Provider::Grok, Some(writer)) => {
                Action::StopWriter {
                    key: session.key.clone(),
                    pid: session.pid,
                    start_ticks: writer.start_ticks,
                    pane: session.pane.filter(|p| with_pane && p.closable()),
                }
            }
            _ => action,
        };
        let (message, then) = if park {
            let save = if self.is_saved(&session.key) {
                ""
            } else {
                "Save it, then: "
            };
            (format!("Park. {save}{message}"), Confirmed::Park(action))
        } else {
            (message, Confirmed::Act(action))
        };
        self.overlay = Some(Overlay::Confirm { message, then });
    }

    /// Changes the store and writes it. False when the store is unavailable or the
    /// write failed; the reason is in `notice`.
    fn with_store(&mut self, change: impl FnOnce(&mut Store, Timestamp)) -> bool {
        let Some(store) = self.store.as_mut() else {
            self.notice = Some(Notice::error(
                "the saved list did not load; fix it and restart".to_owned(),
            ));
            return false;
        };
        let mut next = store.clone();
        change(&mut next, Timestamp::now());
        let written = next.write();
        if written.is_ok() {
            *store = next
        }
        self.rebuild();
        match written {
            Ok(()) => true,
            Err(error) => {
                self.notice = Some(Notice::error(format!("{error:#}")));
                false
            }
        }
    }

    /// The result of an `Effect::Act` that did not leave the TUI.
    pub fn acted(&mut self, result: anyhow::Result<Outcome>) {
        self.notice = Some(match result {
            Ok(Outcome::Done(text) | Outcome::Exit(text)) => Notice::info(text),
            Err(error) => Notice::error(format!("{error:#}")),
        });
        self.refreshing = true;
    }
}

impl Notice {
    pub fn info(text: String) -> Self {
        Self { text, error: false }
    }

    pub fn error(text: String) -> Self {
        Self { text, error: true }
    }
}
