use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use clap::{Parser, Subcommand};
use claustro::live::{self, LiveSession, Machine, Source, Status};
use claustro::saved::{self, Candidate, State, Store};
use jiff::Timestamp;

/// List, save, kill, jump to and resume Claude Code sessions.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Where the saved list is kept.
    #[arg(long, env = "CLAUSTRO_DATA_DIR", default_value_os_t = saved::default_dir(), global = true)]
    data_dir: PathBuf,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Claude Code sessions running now, most recently active first.
    List {
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Save a running session for later; on a saved one, update it.
    Save {
        /// Session id (or unique prefix), name or pid.
        session: String,
        #[arg(long)]
        note: Option<String>,
    },
    /// Remove a session from the saved list.
    Unsave {
        /// Session id (or unique prefix) or name.
        session: String,
    },
    /// Set the note of a saved session; without text, opens $EDITOR.
    Note {
        /// Session id (or unique prefix) or name.
        session: String,
        text: Option<String>,
    },
    /// Saved sessions and whether they are running, parked or gone.
    Saved {
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("claustro: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    if cli.data_dir == saved::default_dir()
        && let Some(legacy) = saved::legacy_dir()
        && let Some(old) = saved::adopt(&legacy, &cli.data_dir)?
    {
        eprintln!(
            "claustro: moved the saved list from {} to {}",
            old.display(),
            cli.data_dir.display()
        );
    }
    let machine = Machine::default();
    let now = Timestamp::now();
    match cli.command {
        None => {
            if let Some(command) = claustro::tui::run(&cli.data_dir)? {
                println!("{command}");
            }
            Ok(())
        }
        Some(Command::List { json }) => {
            let sessions = live::load(&machine)?;
            if json {
                return emit(serde_json::to_string_pretty(&sessions)? + "\n");
            }
            let store = Store::load(&cli.data_dir)?;
            let mut out = String::new();
            for session in &sessions {
                let status = match session.status {
                    Status::Busy => "busy",
                    Status::Idle => "idle",
                    Status::Unknown => "?",
                };
                let mark = if store.get(&session.session_id).is_some() {
                    "*"
                } else {
                    " "
                };
                out += &format!(
                    "{status:<4} {mark} {:<24}  {:<36}  {:<10}  {}\n",
                    session.name,
                    live::tilde(&session.cwd),
                    session.pane.as_ref().map_or("-", |p| p.target.as_str()),
                    session.title().unwrap_or("")
                );
            }
            emit(out)
        }
        Some(Command::Save { session, note }) => {
            let mut store = Store::load(&cli.data_dir)?;
            let sessions = live::load(&machine)?;
            match resolve_live(&session, &sessions) {
                Ok(live) => store.save(live, note, now),
                Err(live_error) => {
                    // A saved session that is no longer running can still get its note updated.
                    let Ok(id) = resolve_saved(&session, &store) else {
                        return Err(live_error);
                    };
                    if let Some(note) = note {
                        store.set_note(&id, note, now);
                    }
                }
            }
            store.write()
        }
        Some(Command::Unsave { session }) => {
            let mut store = load_store(&cli.data_dir, &machine)?;
            let id = resolve_saved(&session, &store)?;
            store.unsave(&id);
            store.write()
        }
        Some(Command::Note { session, text }) => {
            let mut store = load_store(&cli.data_dir, &machine)?;
            let id = resolve_saved(&session, &store)?;
            let text = match text {
                Some(text) => text,
                None => claustro::edit_in_editor(&store.get(&id).unwrap().note)?,
            };
            store.set_note(&id, text, now);
            store.write()
        }
        Some(Command::Saved { json }) => {
            let sessions = live::load(&machine)?;
            let mut store = Store::load(&cli.data_dir)?;
            if store.follow_names(&sessions) {
                store.write()?;
            }
            let views = saved::views(&store.entries, &sessions, |id| machine.transcript(id));
            if json {
                return emit(serde_json::to_string_pretty(&views)? + "\n");
            }
            let mut out = String::new();
            for view in &views {
                let state = match view.state {
                    State::Running => "running",
                    State::Parked => "parked",
                    State::Gone => "gone",
                };
                out += &format!(
                    "{state:<7}  {:<24}  {:<36}  {:>4}  {}\n",
                    view.entry.name,
                    live::tilde(&view.entry.cwd),
                    claustro::age(view.entry.saved_at, now),
                    view.entry.note.lines().next().unwrap_or("")
                );
            }
            emit(out)
        }
    }
}

/// The saved list with names brought up to date when the live list can be read.
fn load_store(dir: &std::path::Path, machine: &Machine) -> anyhow::Result<Store> {
    let mut store = Store::load(dir)?;
    if let Ok(sessions) = live::load(machine)
        && store.follow_names(&sessions)
    {
        store.write()?;
    }
    Ok(store)
}

fn resolve_live<'a>(query: &str, sessions: &'a [LiveSession]) -> anyhow::Result<&'a LiveSession> {
    let candidates: Vec<Candidate> = sessions
        .iter()
        .map(|s| Candidate {
            session_id: &s.session_id,
            name: &s.name,
            pid: Some(s.pid),
        })
        .collect();
    Ok(&sessions[saved::resolve(query, &candidates)?])
}

fn resolve_saved(query: &str, store: &Store) -> anyhow::Result<String> {
    let candidates: Vec<Candidate> = store
        .entries
        .iter()
        .map(|e| Candidate {
            session_id: &e.session_id,
            name: &e.name,
            pid: None,
        })
        .collect();
    let index = saved::resolve(query, &candidates).context("among saved sessions")?;
    Ok(store.entries[index].session_id.clone())
}

/// Writes to stdout; a closed pipe (`| head`) is not an error.
fn emit(text: String) -> anyhow::Result<()> {
    use std::io::Write;
    match std::io::stdout().lock().write_all(text.as_bytes()) {
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}
