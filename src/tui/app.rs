use std::collections::HashMap;

use jiff::Timestamp;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::live::{LiveSession, Status};
use crate::saved::{self, SavedView, State, Store};
use crate::transcript::Transcript;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Live,
    Saved,
}

impl Tab {
    fn index(self) -> usize {
        match self {
            Tab::Live => 0,
            Tab::Saved => 1,
        }
    }
}

/// What the background refresher delivers.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub live: Result<Vec<LiveSession>, String>,
    /// Transcripts of saved sessions that are not running, by session id.
    pub transcripts: HashMap<String, Option<Transcript>>,
    pub at: Timestamp,
}

/// What the event loop does after a key, outside the app state.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    Refresh,
}

pub struct App {
    pub tab: Tab,
    pub live: Vec<LiveSession>,
    /// `None` when the store failed to load; the error is in `status`.
    pub store: Option<Store>,
    pub transcripts: HashMap<String, Option<Transcript>>,
    pub views: Vec<SavedView>,
    pub now: Timestamp,
    /// Selected session id per tab, kept across refreshes.
    selected: [Option<String>; 2],
    cursor: [usize; 2],
    pub filter: [String; 2],
    /// The filter of the current tab is being typed.
    pub filtering: bool,
    pub scroll: u16,
    /// Latest error or message, shown in the status line.
    pub status: Option<String>,
    pub live_error: Option<String>,
    pub refreshing: bool,
    pub loaded: bool,
}

impl App {
    pub fn new(store: anyhow::Result<Store>, now: Timestamp) -> Self {
        let (store, status) = match store {
            Ok(store) => (Some(store), None),
            Err(error) => (None, Some(format!("{error:#}"))),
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
            filter: [String::new(), String::new()],
            filtering: false,
            scroll: 0,
            status,
            live_error: None,
            refreshing: true,
            loaded: false,
        };
        app.rebuild();
        app
    }

    /// Session ids the refresher looks transcripts up for.
    pub fn saved_ids(&self) -> Vec<String> {
        self.store
            .iter()
            .flat_map(|s| s.entries.iter().map(|e| e.session_id.clone()))
            .collect()
    }

    pub fn apply(&mut self, snapshot: Snapshot) {
        match snapshot.live {
            Ok(live) => {
                self.live = live;
                self.live_error = None;
            }
            // Keep the last good list on screen.
            Err(error) => self.live_error = Some(error),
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
        self.views = saved::views(entries, &self.live, |id| {
            self.transcripts.get(id).cloned().flatten()
        });
        for tab in [Tab::Live, Tab::Saved] {
            let ids: Vec<String> = self.rows(tab).iter().map(|r| r.0.to_owned()).collect();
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

    pub fn is_saved(&self, session_id: &str) -> bool {
        self.store
            .as_ref()
            .is_some_and(|s| s.get(session_id).is_some())
    }

    pub fn note(&self, session_id: &str) -> Option<&str> {
        let note = &self.store.as_ref()?.get(session_id)?.note;
        (!note.is_empty()).then_some(note.as_str())
    }

    /// The visible rows of a tab: session id and index into `live` or `views`.
    pub fn rows(&self, tab: Tab) -> Vec<(&str, usize)> {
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
                        &s.name,
                        &s.cwd.to_string_lossy(),
                        s.title().unwrap_or(""),
                        self.note(&s.session_id).unwrap_or(""),
                    ])
                })
                .map(|(i, s)| (s.session_id.as_str(), i))
                .collect(),
            Tab::Saved => self
                .views
                .iter()
                .enumerate()
                .filter(|(_, v)| {
                    hit(&[
                        &v.entry.name,
                        &v.entry.cwd.to_string_lossy(),
                        v.entry.title.as_deref().unwrap_or(""),
                        &v.entry.note,
                    ])
                })
                .map(|(i, v)| (v.entry.session_id.as_str(), i))
                .collect(),
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor[self.tab.index()]
    }

    pub fn selected_id(&self) -> Option<&str> {
        self.selected[self.tab.index()].as_deref()
    }

    pub fn selected_live(&self) -> Option<&LiveSession> {
        let id = self.selected[Tab::Live.index()].as_deref()?;
        self.live.iter().find(|s| s.session_id == id)
    }

    pub fn selected_view(&self) -> Option<&SavedView> {
        let id = self.selected[Tab::Saved.index()].as_deref()?;
        self.views.iter().find(|v| v.entry.session_id == id)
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
        let cursor = self.cursor[i].saturating_add_signed(delta).min(len - 1);
        self.select_row(cursor);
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
            KeyCode::Esc => return Effect::Quit,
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
            KeyCode::Char('r') => {
                self.refreshing = true;
                return Effect::Refresh;
            }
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
}
