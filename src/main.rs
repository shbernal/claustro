use std::process::ExitCode;

use clap::{Parser, Subcommand};
use claustro::live::{self, Machine, Status};

/// List, save, kill, jump to and resume Claude Code sessions.
#[derive(Parser)]
#[command(version)]
struct Cli {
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
    let machine = Machine::default();
    match cli.command {
        None => Ok(()),
        Some(Command::List { json }) => {
            let sessions = live::load(&machine)?;
            if json {
                return emit(serde_json::to_string_pretty(&sessions)? + "\n");
            }
            let mut out = String::new();
            for session in &sessions {
                let status = match session.status {
                    Status::Busy => "busy",
                    Status::Idle => "idle",
                    Status::Unknown => "?",
                };
                out += &format!(
                    "{status:<4}  {:<24}  {:<36}  {:<10}  {}\n",
                    session.name,
                    live::tilde(&session.cwd),
                    session.pane.as_ref().map_or("-", |p| p.target.as_str()),
                    session.title().unwrap_or("")
                );
            }
            emit(out)
        }
    }
}

/// Writes to stdout; a closed pipe (`| head`) is not an error.
fn emit(text: String) -> anyhow::Result<()> {
    use std::io::Write;
    match std::io::stdout().lock().write_all(text.as_bytes()) {
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}
