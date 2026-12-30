use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use clap::{Parser, Subcommand};
use claustro::live::{self, Machine, Source};
use claustro::saved::{self, Candidate, Store};
use jiff::Timestamp;

/// List, save, kill, jump to and resume Claude Code, Codex and Grok sessions.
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
    /// Claude Code, Codex and Grok sessions running now, most recently active first.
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
            let scan = live::scan(&machine);
            if let Some(warning) = scan.warning() {
                eprintln!("claustro: {warning}")
            }
            let sessions = scan.sessions;
            let mut store = Store::load(&cli.data_dir)?;
            if store.follow_names(&sessions) {
                store.write()?;
            }
            if json {
                return emit(serde_json::to_string_pretty(&sessions)? + "\n");
            }
            let mut out = String::new();
            for session in &sessions {
                let status = session.status.label();
                let mark = if store.get(&session.key).is_some() {
                    saved::SAVED_MARK
                } else {
                    " "
                };
                out += &format!(
                    "{:<6} {status:<7} {mark} {:<24}  {:<36}  {:<10}  {}\n",
                    session.key.provider.label(),
                    session.name,
                    live::tilde(&session.cwd),
                    session.place(),
                    session
                        .title()
                        .filter(|title| *title != session.name)
                        .unwrap_or("")
                );
            }
            emit(out)
        }
        Some(Command::Save { session, note }) => {
            let mut store = load_candidates(&cli.data_dir, &machine)?;
            let scan = live::scan(&machine);
            if let Some(warning) = scan.warning() {
                eprintln!("claustro: {warning}")
            }
            let sessions = scan.sessions;
            let mut candidates: Vec<_> = sessions
                .iter()
                .map(|s| Candidate {
                    key: &s.key,
                    name: &s.name,
                    pid: Some(s.pid),
                })
                .collect();
            candidates.extend(
                store
                    .entries
                    .iter()
                    .filter(|e| !sessions.iter().any(|s| s.key == e.key))
                    .map(|e| Candidate {
                        key: &e.key,
                        name: &e.name,
                        pid: None,
                    }),
            );
            let index = saved::resolve(&session, &candidates)?;
            if let Some(live) = sessions.get(index) {
                store.save(live, note, now)
            } else if let Some(note) = note {
                let key = candidates[index].key.clone();
                store.set_note(&key, note, now);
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
            let scan = live::scan(&machine);
            if let Some(warning) = scan.warning() {
                eprintln!("claustro: {warning}")
            }
            let sessions = scan.sessions;
            let mut store = Store::load(&cli.data_dir)?;
            if store.follow_names(&sessions) {
                store.write()?;
            }
            let views = saved::views(&store.entries, &sessions, &scan.failures, |id| {
                machine.summary(id)
            });
            if json {
                return emit(serde_json::to_string_pretty(&views)? + "\n");
            }
            let mut out = String::new();
            for view in &views {
                let state = view.state.label();
                out += &format!(
                    "{:<6} {state:<7}  {:<24}  {:<36}  {:>4}  {}\n",
                    view.entry.key.provider.label(),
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

/// Parked threads can be renamed while claustro is closed.
fn load_candidates(dir: &std::path::Path, machine: &Machine) -> anyhow::Result<Store> {
    let mut store = Store::load(dir)?;
    for entry in &mut store.entries {
        if entry.key.provider == live::Provider::Codex
            && let Some(name) = machine.codex.thread_name(&entry.key.session_id)
        {
            entry.name = name;
            entry.title = Some(entry.name.clone());
        }
    }
    Ok(store)
}

/// The saved list with names brought up to date when the live list can be read.
fn load_store(dir: &std::path::Path, machine: &Machine) -> anyhow::Result<Store> {
    let mut store = load_candidates(dir, machine)?;
    if store.follow_names(&live::scan(machine).sessions) {
        store.write()?;
    }
    Ok(store)
}

fn resolve_saved(query: &str, store: &Store) -> anyhow::Result<live::Key> {
    let candidates: Vec<Candidate> = store
        .entries
        .iter()
        .map(|e| Candidate {
            key: &e.key,
            name: &e.name,
            pid: None,
        })
        .collect();
    let index = saved::resolve(query, &candidates).context("among saved sessions")?;
    Ok(store.entries[index].key.clone())
}

/// Writes to stdout; a closed pipe (`| head`) is not an error.
fn emit(text: String) -> anyhow::Result<()> {
    use std::io::Write;
    match std::io::stdout().lock().write_all(text.as_bytes()) {
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}
