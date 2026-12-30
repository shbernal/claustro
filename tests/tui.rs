use claustro::live::Key;
mod common;

use std::path::PathBuf;

use claustro::live::Machine;
use claustro::saved::{SavedEntry, Store};
use claustro::tui::{self, Action, App, Effect, Overlay, Tab, draw};
use common::Fixture;
use jiff::Timestamp;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

const NOW: i64 = 1_790_010_000;

fn entry(id: &str, name: &str, note: &str, saved_at: i64) -> SavedEntry {
    SavedEntry {
        key: Key::claude(id),
        cwd: PathBuf::from(format!("/tmp/{}", name.split('-').next().unwrap())),
        name: name.to_owned(),
        title: None,
        note: note.to_owned(),
        saved_at: Timestamp::from_second(saved_at).unwrap(),
        updated_at: Timestamp::from_second(saved_at).unwrap(),
    }
}

fn store() -> Store {
    Store {
        path: PathBuf::from("/nonexistent/saved.json"),
        entries: vec![
            entry(
                "aaaaaaaa-0000-4000-8000-000000000001",
                "alpha-01",
                "Reread the ppid answer\nthen close",
                NOW - 7200,
            ),
            entry(
                "ffffffff-0000-4000-8000-000000000006",
                "foxtrot-06",
                "tmux trick to try",
                NOW - 3 * 86_400,
            ),
            entry(
                "00000000-0000-4000-8000-00000000dead",
                "golf-07",
                "",
                NOW - 60,
            ),
        ],
    }
}

fn app() -> App {
    let mut app = App::new(Ok(store()), Timestamp::from_second(NOW).unwrap());
    refresh(&mut app, &Fixture { tmux: true });
    app
}

/// An app whose store writes to a fresh temp dir.
fn writable_app(name: &str) -> (App, PathBuf) {
    let dir = std::env::temp_dir().join(format!("claustro-tui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut store = store();
    store.path = dir.join("saved.json");
    let mut app = App::new(Ok(store), Timestamp::from_second(NOW).unwrap());
    refresh(&mut app, &Fixture { tmux: true });
    (app, dir)
}

fn on_disk(dir: &std::path::Path) -> Store {
    Store::load(dir).unwrap()
}

fn confirm_message(app: &App) -> String {
    match &app.overlay {
        Some(Overlay::Confirm { message, .. }) => message.clone(),
        other => panic!("expected a confirmation, got {other:?}"),
    }
}

fn refresh(app: &mut App, source: &impl claustro::live::Source) {
    let mut snapshot = tui::load_snapshot(source, &app.saved_ids());
    snapshot.at = Timestamp::from_second(NOW).unwrap();
    app.apply(snapshot);
}

fn screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn press(app: &mut App, code: KeyCode) -> Effect {
    app.on_key(KeyEvent::from(code))
}

fn select(app: &mut App, name: &str) {
    press(app, KeyCode::Home);
    for _ in 0..20 {
        let current = match app.tab {
            Tab::Live => &app.selected_live().unwrap().name,
            Tab::Saved => &app.selected_view().unwrap().entry.name,
        };
        if current == name {
            return;
        }
        press(app, KeyCode::Down);
    }
    panic!("{name} not in the list");
}

fn assert_contains(screen: &str, texts: &[&str]) {
    for text in texts {
        assert!(screen.contains(text), "missing {text:?} in\n{screen}");
    }
}

#[test]
fn renders_the_live_tab() {
    let mut app = app();
    select(&mut app, "alpha-01");
    let screen = screen(&app, 140, 30);
    assert_contains(
        &screen,
        &[
            "Live 5 · 1 busy",
            "Saved 3 · 1 running",
            "● claude alpha-01",
            "○ claude bravo-02",
            "? claude charlie-03",
            "work:1.1",
            "★",
            "Parsing proc stat files",
            "aaaaaaaa-0000-4000-8000-000000000001",
            "Reread the ppid answer",
            "Last prompt",
            "And the ppid field?",
            "Last answer",
            "The ppid is the fourth field",
        ],
    );
}

#[test]
fn question_mark_shows_every_key_until_any_key() {
    let mut app = app();
    press(&mut app, KeyCode::Char('?'));
    assert!(matches!(app.overlay, Some(Overlay::Help)));
    let screen = screen(&app, 120, 30);
    for (key, _, what) in tui::KEYS {
        assert_contains(&screen, &[key, what]);
    }
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.overlay, None);
}

#[test]
fn renders_the_saved_tab() {
    let mut app = app();
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.tab, Tab::Saved);
    select(&mut app, "foxtrot-06");
    let screen = screen(&app, 140, 30);
    assert_contains(
        &screen,
        &[
            "running claude alpha-01",
            "parked  claude foxtrot-06",
            "gone    claude golf-07",
            "2h  Reread the ppid answer",
            "3d  tmux trick to try",
            "Keeping tmux panes open",
            "Set remain-on-exit on the window",
        ],
    );
    assert!(
        !screen.contains("then close"),
        "only the note's first line in the row"
    );
}

#[test]
fn keeps_the_selection_across_refreshes() {
    let mut app = app();
    select(&mut app, "bravo-02");
    let id = app.selected_id().unwrap().to_owned();
    // Without tmux the order and panes change, the session is still there.
    refresh(&mut app, &Fixture { tmux: false });
    assert_eq!(app.selected_id(), Some(id.as_str()));
}

#[test]
fn filters_the_current_list() {
    let mut app = app();
    press(&mut app, KeyCode::Char('/'));
    for c in "charl".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Enter);
    let screen = screen(&app, 140, 30);
    assert_contains(&screen, &["/charl", "charlie-03"]);
    assert!(!screen.contains("alpha-01"), "{screen}");
    // The filter matches notes too.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('/'));
    for c in "ppid answer".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    assert_eq!(app.rows(Tab::Live).len(), 1);
}

#[test]
fn stacks_on_narrow_terminals() {
    let app = app();
    let screen = screen(&app, 80, 40);
    let line_of = |text: &str| screen.lines().position(|l| l.contains(text)).unwrap();
    assert!(line_of(" Detail ") > line_of(" Running "), "{screen}");
}

#[test]
fn shows_errors_and_still_opens() {
    let mut app = App::new(
        Err(anyhow::anyhow!("saved.json does not parse")),
        Timestamp::from_second(NOW).unwrap(),
    );
    let screen_text = screen(&app, 120, 20);
    assert_contains(&screen_text, &["saved.json does not parse", "loading…"]);
    refresh(&mut app, &Fixture { tmux: true });
    assert_eq!(app.live.len(), 5);
    app.apply(tui::Snapshot {
        live: claustro::live::Scan {
            sessions: vec![],
            failures: vec![(
                claustro::live::Provider::Claude,
                "running `claude agents --json`: not found".to_owned(),
            )],
        },
        transcripts: Default::default(),
        at: Timestamp::from_second(NOW).unwrap(),
    });
    let screen_text = screen(&app, 120, 20);
    // The last good list stays.
    assert_contains(&screen_text, &["claude agents --json", "alpha-01"]);
}

#[test]
fn quits_and_refreshes() {
    let mut app = app();
    assert_eq!(press(&mut app, KeyCode::Char('r')), Effect::Refresh);
    assert_eq!(press(&mut app, KeyCode::Char('q')), Effect::Quit);
}

#[test]
fn enter_jumps_to_the_pane() {
    let mut app = app();
    select(&mut app, "alpha-01");
    assert!(
        matches!(press(&mut app, KeyCode::Enter), Effect::Act(Action::Jump{pane,..}) if pane.id == "%1")
    );
    select(&mut app, "charlie-03");
    assert_eq!(press(&mut app, KeyCode::Enter), Effect::None);
    assert!(
        app.notice
            .as_ref()
            .unwrap()
            .text
            .contains("nothing to jump to")
    );
}

#[test]
fn saves_with_a_note() {
    let (mut app, dir) = writable_app("save");
    select(&mut app, "bravo-02");
    press(&mut app, KeyCode::Char('s'));
    assert!(matches!(app.overlay, Some(Overlay::Note { .. })));
    assert!(
        on_disk(&dir)
            .get(&Key::claude("bbbbbbbb-0000-4000-8000-000000000002"))
            .is_some()
    );
    for c in "read later".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    assert!(screen(&app, 120, 30).contains("read later▏"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        on_disk(&dir)
            .get(&Key::claude("bbbbbbbb-0000-4000-8000-000000000002"))
            .unwrap()
            .note,
        "read later"
    );

    // `s` on a saved session shows it in the Saved tab.
    select(&mut app, "alpha-01");
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.tab, Tab::Saved);
    assert_eq!(
        app.selected_id(),
        Some("aaaaaaaa-0000-4000-8000-000000000001")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_multi_line_note_goes_to_the_editor() {
    let mut app = app();
    select(&mut app, "alpha-01");
    assert!(
        matches!(press(&mut app, KeyCode::Char('n')), Effect::Editor { text, .. } if text.contains("then close"))
    );
}

#[test]
fn kills_after_confirmation() {
    let mut app = app();
    select(&mut app, "alpha-01");
    press(&mut app, KeyCode::Char('x'));
    assert!(confirm_message(&app).contains("Its pane stays"));
    assert!(screen(&app, 120, 30).contains("Confirm"));
    assert_eq!(press(&mut app, KeyCode::Char('n')), Effect::None);
    assert!(app.overlay.is_none());

    press(&mut app, KeyCode::Char('X'));
    assert!(confirm_message(&app).contains("close its pane work:1.1"));
    assert_eq!(
        press(&mut app, KeyCode::Char('y')),
        Effect::Act(Action::KillWithPane {
            pid: 100,
            key: Key::claude("aaaaaaaa-0000-4000-8000-000000000001"),
            pane: app.selected_live().unwrap().pane.clone().unwrap(),
        })
    );
}

#[test]
fn kill_with_pane_falls_back_when_the_pane_is_shared() {
    let mut app = app();
    select(&mut app, "echo-05");
    press(&mut app, KeyCode::Char('X'));
    assert!(confirm_message(&app).contains("runs other processes"));
    assert!(matches!(
        press(&mut app, KeyCode::Enter),
        Effect::Act(Action::Kill { pid: 500, .. })
    ));
}

#[test]
fn park_saves_then_kills() {
    let (mut app, dir) = writable_app("park");
    select(&mut app, "bravo-02");
    press(&mut app, KeyCode::Char('K'));
    assert!(confirm_message(&app).starts_with("Park. Save it"));
    assert!(matches!(
        press(&mut app, KeyCode::Char('y')),
        Effect::Act(Action::Kill { pid: 200, .. })
    ));
    assert!(
        on_disk(&dir)
            .get(&Key::claude("bbbbbbbb-0000-4000-8000-000000000002"))
            .is_some()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn enter_on_saved_resumes_or_explains() {
    let (mut app, dir) = writable_app("resume");
    press(&mut app, KeyCode::Tab);
    select(&mut app, "golf-07");
    assert_eq!(press(&mut app, KeyCode::Enter), Effect::None);
    assert!(
        app.notice
            .as_ref()
            .unwrap()
            .text
            .contains("only be unsaved")
    );

    // /tmp/foxtrot does not exist: offer the home directory.
    select(&mut app, "foxtrot-06");
    press(&mut app, KeyCode::Enter);
    assert!(confirm_message(&app).contains("no longer exists"));
    let home = std::env::home_dir().unwrap();
    assert!(
        matches!(press(&mut app, KeyCode::Char('y')), Effect::Act(Action::Resume { cwd, .. }) if cwd == home)
    );

    select(&mut app, "alpha-01");
    assert!(matches!(
        press(&mut app, KeyCode::Enter),
        Effect::Act(Action::Jump { .. })
    ));

    press(&mut app, KeyCode::Char('u'));
    assert!(confirm_message(&app).contains("Unsave alpha-01"));
    press(&mut app, KeyCode::Char('y'));
    assert!(
        on_disk(&dir)
            .get(&Key::claude("aaaaaaaa-0000-4000-8000-000000000001"))
            .is_none()
    );
    assert_eq!(app.views.len(), 2);
    assert!(app.selected_id().is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn resumes_in_an_existing_directory() {
    let mut store = store();
    store.entries[1].cwd = std::env::temp_dir();
    let mut app = App::new(Ok(store), Timestamp::from_second(NOW).unwrap());
    refresh(&mut app, &Fixture { tmux: true });
    press(&mut app, KeyCode::Tab);
    select(&mut app, "foxtrot-06");
    assert!(
        matches!(press(&mut app, KeyCode::Enter), Effect::Act(Action::Resume { name, .. }) if name == "foxtrot-06")
    );
}

/// `cargo test --test tui -- --ignored --nocapture` prints the TUI over this machine.
#[test]
#[ignore]
fn prints_this_machine() {
    let store = Store::load(&claustro::saved::default_dir());
    let mut app = App::new(store, Timestamp::now());
    app.apply(tui::load_snapshot(&Machine::default(), &app.saved_ids()));
    println!("{}", screen(&app, 140, 40));
    press(&mut app, KeyCode::Tab);
    println!("{}", screen(&app, 140, 40));
}

#[test]
fn the_cursor_wraps_around() {
    let mut app = app();
    let rows = app.rows(Tab::Live).len();
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.cursor(), 0);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.cursor(), rows - 1);
}

#[test]
fn the_list_scrolls_only_at_its_edges() {
    let mut app = app();
    let rows = app.rows(Tab::Live).len();
    // Two visible rows: tabs, status and footer lines plus the list border take five.
    let height = 7;
    press(&mut app, KeyCode::End);
    let first_row = |app: &App| -> String {
        let screen = screen(app, 140, height);
        screen
            .lines()
            .nth(2)
            .unwrap()
            .chars()
            .skip(2)
            .take(30)
            .collect()
    };
    let before = first_row(&app);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.cursor(), rows - 2);
    assert_eq!(first_row(&app), before);
}

#[test]
fn providers_refresh_independently() {
    use claustro::{live::Provider, saved::State};
    let (mut app, dir) = writable_app("both");
    let mut source = common::Mixed {
        claude_down: true,
        ..Default::default()
    };
    refresh(&mut app, &source);
    assert_eq!(app.views[0].state, State::Unknown);
    let key = app
        .live
        .iter()
        .find(|s| s.key.provider == Provider::Codex)
        .unwrap()
        .key
        .clone();
    app.finish_note(&key, Ok("second".into()));
    source.claude_down = false;
    refresh(&mut app, &source);
    assert_eq!(app.live.len(), 6);
    app.switch_tab(Tab::Saved);
    select(&mut app, "codex-thread");
    source.codex_down = true;
    refresh(&mut app, &source);
    assert_eq!(app.selected_view().unwrap().state, State::Unknown);
    source.codex_down = false;
    source.exited = true;
    refresh(&mut app, &source);
    let view = app.selected_view().unwrap();
    assert_eq!(view.entry.note, "second");
    assert_eq!(view.state, State::Parked);
    assert_eq!(view.entry.key, key);
    assert_eq!(press(&mut app, KeyCode::Enter), Effect::None);
    assert!(app.notice.as_ref().unwrap().text.contains("Restore"));
    source.exited = false;
    let mut snapshot = tui::load_snapshot(&source, &app.saved_ids());
    snapshot
        .live
        .sessions
        .iter_mut()
        .find(|s| s.key == key)
        .unwrap()
        .pid = 987;
    app.apply(snapshot);
    let view = app.selected_view().unwrap();
    assert_eq!(view.live.as_ref().unwrap().pid, 987);
    assert_eq!(view.entry.note, "second");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn codex_park_requires_a_successful_save() {
    let (mut app, dir) = writable_app("codex-park");
    let mut source = common::Mixed {
        shared: true,
        ..Default::default()
    };
    refresh(&mut app, &source);
    select(&mut app, "codex-thread");
    let key = app.selected_live().unwrap().key.clone();
    press(&mut app, KeyCode::Char('K'));
    assert!(app.overlay.is_none());
    source.shared = false;
    refresh(&mut app, &source);
    let path = app.store.as_ref().unwrap().path.clone();
    std::fs::create_dir_all(&dir).unwrap();
    app.store.as_mut().unwrap().path = dir.clone();
    for _ in 0..2 {
        press(&mut app, KeyCode::Char('K'));
        assert_eq!(press(&mut app, KeyCode::Char('y')), Effect::None);
        assert!(!app.is_saved(&key));
    }
    app.store.as_mut().unwrap().path = path;
    press(&mut app, KeyCode::Char('K'));
    assert!(matches!(
        press(&mut app, KeyCode::Char('y')),
        Effect::Act(Action::StopWriter {
            start_ticks: 123,
            ..
        })
    ));
    app.acted(Err(anyhow::anyhow!("writer changed")));
    assert!(on_disk(&dir).get(&key).is_some());
    std::fs::remove_dir_all(dir).unwrap();
}
