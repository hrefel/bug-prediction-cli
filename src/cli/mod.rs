mod commands;

use clap::Parser;
use commands::Command;

/// Predict which files in a git repository are most likely to contain bugs.
///
/// Analyzes full commit history to compute churn metrics and ranks files
/// by predicted risk score using heuristic or ML-based models.
#[derive(Parser)]
#[command(name = "bugpred", version, about, long_about)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

impl Cli {
    pub fn run() {
        let cli = Self::parse();
        cli.command.execute();
    }
}
