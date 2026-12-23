//! The TUI: a `Live` and a `Saved` tab over the live-session and saved-store modules.
//! Live data is loaded off the UI thread.

mod app;
mod ui;

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use jiff::Timestamp;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

pub use app::{Action, App, Confirmed, Effect, KEYS, Notice, Overlay, Snapshot, Tab};
pub use ui::draw;

use crate::actions::{self, Outcome, Runner, System};
use crate::live::{self, Key, Machine, Provider, Source};
use crate::saved::Store;

/// How often live data is reloaded without asking.
const REFRESH: Duration = Duration::from_secs(3);

/// Returns a command for the user to run when an action leaves the TUI (outside a
/// multiplexer).
pub fn run(data_dir: &Path) -> anyhow::Result<Option<String>> {
    let mut app = App::new(Store::load(data_dir), Timestamp::now());
    let machine = Machine::default();
    let (requests, snapshots) = spawn_refresher(machine.clone());
    let _ = requests.send(app.saved_ids());
    // `init` also restores the terminal on panic.
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, &mut app, &machine, &requests, &snapshots);
    ratatui::restore();
    result
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    machine: &Machine,
    requests: &Sender<Vec<Key>>,
    snapshots: &Receiver<Snapshot>,
) -> anyhow::Result<Option<String>> {
    loop {
        while let Ok(snapshot) = snapshots.try_recv() {
            app.apply(snapshot);
        }
        terminal.draw(|frame| draw(frame, app))?;
        if !event::poll(Duration::from_millis(200))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        let saved = app.saved_ids();
        match app.on_key(key) {
            Effect::Quit => return Ok(None),
            Effect::Refresh => {
                let _ = requests.send(app.saved_ids());
            }
            Effect::Act(action) => {
                app.notice = Some(Notice::info("working…".to_owned()));
                terminal.draw(|frame| draw(frame, app))?;
                match act(&System, machine, &action) {
                    Ok(Outcome::Exit(command)) => return Ok(Some(command)),
                    result => app.acted(result),
                }
                let _ = requests.send(app.saved_ids());
            }
            Effect::Editor { key, text } => {
                let edited = suspend(terminal, || crate::edit_in_editor(&text))?;
                app.finish_note(&key, edited);
                let _ = requests.send(app.saved_ids());
            }
            Effect::None => {
                if app.saved_ids() != saved {
                    let _ = requests.send(app.saved_ids());
                }
            }
        }
    }
}

pub fn act(runner: &impl Runner, source: &impl Source, action: &Action) -> anyhow::Result<Outcome> {
    match action {
        Action::StopCodex {
            key,
            pid,
            start_ticks,
            pane,
        } => actions::stop_codex(runner, source, key, *pid, *start_ticks, pane.as_ref()),
        Action::Kill { key, .. } | Action::KillWithPane { key, .. }
            if key.provider == Provider::Codex =>
        {
            anyhow::bail!("action unavailable for Codex")
        }
        Action::Jump { key, pid, pane } => {
            let rows = match key.provider {
                Provider::Claude => live::load(source)?,
                Provider::Codex => live::load_codex(source)?,
            };
            let current = rows
                .iter()
                .find(|s| s.pid == *pid && s.key == *key)
                .and_then(|s| s.pane.as_ref())
                .filter(|p| p.same(pane))
                .ok_or_else(|| {
                    anyhow::anyhow!("Session moved or exited, refresh before jumping")
                })?;
            actions::jump(runner, current)
        }
        Action::Resume { key, name, cwd } => actions::revisit(runner, source, key, name, cwd),
        Action::Kill { pid, key } => actions::kill(runner, source, *pid, &key.session_id),
        Action::KillWithPane { pid, key, pane } => {
            actions::kill_with_pane(runner, source, *pid, &key.session_id, pane)
        }
    }
}

/// Hands the terminal to another program, then takes it back.
fn suspend<T>(terminal: &mut DefaultTerminal, run: impl FnOnce() -> T) -> io::Result<T> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    let result = run();
    execute!(io::stdout(), EnterAlternateScreen)?;
    enable_raw_mode()?;
    terminal.clear()?;
    Ok(result)
}

/// Loads a snapshot every `REFRESH`, or right away when asked. A request carries the
/// saved session ids whose transcripts it should look up.
fn spawn_refresher(machine: Machine) -> (Sender<Vec<Key>>, Receiver<Snapshot>) {
    let (request_tx, request_rx) = mpsc::channel::<Vec<Key>>();
    let (snapshot_tx, snapshot_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut saved_ids = Vec::new();
        loop {
            match request_rx.recv_timeout(REFRESH) {
                Ok(ids) => saved_ids = ids,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            while let Ok(ids) = request_rx.try_recv() {
                saved_ids = ids;
            }
            let snapshot = load_snapshot(&machine, &saved_ids);
            if snapshot_tx.send(snapshot).is_err() {
                return;
            }
        }
    });
    (request_tx, snapshot_rx)
}

pub fn load_snapshot(source: &impl Source, saved_ids: &[Key]) -> Snapshot {
    let live = live::scan(source);
    let running: Vec<&Key> = live.sessions.iter().map(|s| &s.key).collect();
    let transcripts: HashMap<Key, _> = saved_ids
        .iter()
        .filter(|id| !running.contains(id))
        .map(|id| (id.clone(), source.summary(id)))
        .collect();
    Snapshot {
        live,
        transcripts,
        at: Timestamp::now(),
    }
}
