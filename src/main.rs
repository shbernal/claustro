use clap::Parser;

/// List, save, kill, jump to and resume Claude Code sessions.
#[derive(Parser)]
#[command(version)]
struct Cli {}

fn main() {
    let _cli = Cli::parse();
}
