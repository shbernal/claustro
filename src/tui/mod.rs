//! The TUI: a `Live` and a `Saved` tab over the live-session and saved-store modules.
//! Live data is loaded off the UI thread.

mod app;
mod ui;

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use jiff::Timestamp;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

pub use app::{App, Effect, Snapshot, Tab};
pub use ui::draw;

use crate::live::{self, Machine, Source};
use crate::saved::Store;

/// How often live data is reloaded without asking.
const REFRESH: Duration = Duration::from_secs(3);

pub fn run(data_dir: &Path) -> anyhow::Result<()> {
    let mut app = App::new(Store::load(data_dir), Timestamp::now());
    let (requests, snapshots) = spawn_refresher(Machine::default());
    let _ = requests.send(app.saved_ids());
    // `init` also restores the terminal on panic.
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, &mut app, &requests, &snapshots);
    ratatui::restore();
    result
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    requests: &Sender<Vec<String>>,
    snapshots: &Receiver<Snapshot>,
) -> anyhow::Result<()> {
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
        match app.on_key(key) {
            Effect::Quit => return Ok(()),
            Effect::Refresh => {
                let _ = requests.send(app.saved_ids());
            }
            Effect::None => {}
        }
    }
}

/// Loads a snapshot every `REFRESH`, or right away when asked. A request carries the
/// saved session ids whose transcripts it should look up.
fn spawn_refresher(machine: Machine) -> (Sender<Vec<String>>, Receiver<Snapshot>) {
    let (request_tx, request_rx) = mpsc::channel::<Vec<String>>();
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

pub fn load_snapshot(source: &impl Source, saved_ids: &[String]) -> Snapshot {
    let live = live::load(source).map_err(|error| format!("{error:#}"));
    let running: Vec<&str> = live
        .as_ref()
        .map(|l| l.iter().map(|s| s.session_id.as_str()).collect())
        .unwrap_or_default();
    let transcripts: HashMap<String, _> = saved_ids
        .iter()
        .filter(|id| !running.contains(&id.as_str()))
        .map(|id| (id.clone(), source.transcript(id)))
        .collect();
    Snapshot {
        live,
        transcripts,
        at: Timestamp::now(),
    }
}
