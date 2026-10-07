mod common;

use std::path::PathBuf;

use claustro::live::Machine;
use claustro::saved::{SavedEntry, Store};
use claustro::tui::{self, App, Effect, Tab, draw};
use common::Fixture;
use jiff::Timestamp;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

const NOW: i64 = 1_790_010_000;

fn entry(id: &str, name: &str, note: &str, saved_at: i64) -> SavedEntry {
    SavedEntry {
        session_id: id.to_owned(),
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
        let id = app.selected_id().unwrap().to_owned();
        let current = match app.tab {
            Tab::Live => app
                .live
                .iter()
                .find(|s| s.session_id == id)
                .unwrap()
                .name
                .clone(),
            Tab::Saved => app
                .views
                .iter()
                .find(|v| v.entry.session_id == id)
                .unwrap()
                .entry
                .name
                .clone(),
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
            "● alpha-01",
            "○ bravo-02",
            "? charlie-03",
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
fn renders_the_saved_tab() {
    let mut app = app();
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.tab, Tab::Saved);
    select(&mut app, "foxtrot-06");
    let screen = screen(&app, 140, 30);
    assert_contains(
        &screen,
        &[
            "run   alpha-01",
            "park  foxtrot-06",
            "gone  golf-07",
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
        live: Err("running `claude agents --json`: not found".to_owned()),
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
