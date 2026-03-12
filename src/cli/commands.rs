use std::path::PathBuf;

use clap::Subcommand;
use colored::Colorize;
use indicatif::{ProgressBar, ProgressStyle};

use crate::core::{analyzer, dataset, features, filter, git_parser, metrics};

#[derive(Subcommand)]
pub enum Command {
    /// Analyze git history and predict per-file bug risk scores
    ///
    /// Walks the full commit history, computes churn metrics (commit frequency,
    /// lines changed, contributor count, recent activity, file age), and ranks
    /// every tracked file by predicted risk. Output is a colored table with
    /// heuristic explanations for each risk factor.
    Scan {
        /// Path to the git repository (defaults to current directory)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Show only the top N riskiest files
        #[arg(long, value_name = "N")]
        top: Option<usize>,

        /// Output results as JSON instead of a colored table
        #[arg(long)]
        json: bool,

        /// Additional file patterns to exclude (e.g. "*.json", "docs/", "generated")
        #[arg(long = "exclude", value_name = "PATTERN")]
        excludes: Vec<String>,

        /// Disable default file exclusions (lock files, images, build artifacts, etc.)
        #[arg(long)]
        no_default_excludes: bool,
    },
    /// Generate training data CSV from git history
    ///
    /// Exports per-file feature vectors (age, commits, lines, recent changes,
    /// developer count) to dataset/dataset.csv for ML model training.
    TrainData {
        /// Additional file patterns to exclude
        #[arg(long = "exclude", value_name = "PATTERN")]
        excludes: Vec<String>,

        /// Disable default file exclusions
        #[arg(long)]
        no_default_excludes: bool,
    },
}

impl Command {
    pub fn execute(&self) {
        match self {
            Command::Scan {
                path,
                top,
                json,
                excludes,
                no_default_excludes,
            } => self.run_scan(path, *top, *json, excludes, *no_default_excludes),
            Command::TrainData {
                excludes,
                no_default_excludes,
            } => self.run_train_data(excludes, *no_default_excludes),
        }
    }

    fn run_scan(
        &self,
        path: &std::path::Path,
        top: Option<usize>,
        json: bool,
        excludes: &[String],
        no_default_excludes: bool,
    ) {
        let spinner = ProgressBar::new_spinner();
        spinner.set_style(
            ProgressStyle::default_spinner()
                .template("{spinner:.cyan} {msg}")
                .expect("invalid spinner template"),
        );
        spinner.set_message("Analyzing git history...");
        spinner.enable_steady_tick(std::time::Duration::from_millis(80));

        let changes = match git_parser::parse_history(path) {
            Ok(c) if c.is_empty() => {
                spinner.finish_and_clear();
                eprintln!("{} No commits found in repository.", "error:".red().bold());
                std::process::exit(1);
            }
            Ok(c) => c,
            Err(e) => {
                spinner.finish_and_clear();
                eprintln!("{} {e}", "error:".red().bold());
                std::process::exit(1);
            }
        };

        let changes = filter::filter_changes(changes, excludes, no_default_excludes);

        spinner.set_message("Computing metrics...");
        let file_metrics = metrics::aggregate(&changes);
        let file_features = features::build_features(&changes, &file_metrics);

        spinner.set_message("Predicting risk scores...");
        let ranked = analyzer::rank_by_risk(&file_features);
        spinner.finish_and_clear();

        let ranked = apply_top(ranked, top);

        if json {
            print_json(&ranked);
        } else {
            print_ranking_colored(&ranked);
            print_summary(&ranked);
        }
    }

    fn run_train_data(&self, excludes: &[String], no_default_excludes: bool) {
        let path = std::path::Path::new(".");
        let changes = match git_parser::parse_history(path) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("{} {e}", "error:".red().bold());
                std::process::exit(1);
            }
        };

        let changes = filter::filter_changes(changes, excludes, no_default_excludes);

        let file_metrics = metrics::aggregate(&changes);
        let file_features = features::build_features(&changes, &file_metrics);

        match dataset::export_csv(&file_features, &changes) {
            Ok(()) => println!(
                "{} Dataset written to dataset/dataset.csv ({} rows)",
                "done:".green().bold(),
                file_features.len()
            ),
            Err(e) => {
                eprintln!("{} {e}", "error:".red().bold());
                std::process::exit(1);
            }
        }
    }
}

fn apply_top(ranked: Vec<analyzer::RankedFile>, top: Option<usize>) -> Vec<analyzer::RankedFile> {
    match top {
        Some(n) => ranked.into_iter().take(n).collect(),
        None => ranked,
    }
}

fn risk_color(score: f64) -> colored::ColoredString {
    let text = format!("{score:.2}");
    if score >= 0.7 {
        text.red().bold()
    } else if score >= 0.4 {
        text.yellow()
    } else {
        text.green()
    }
}

fn risk_bar(score: f64) -> String {
    let filled: usize = (score * 20.0).round() as usize;
    let empty: usize = 20 - filled;
    format!("{}{}", "#".repeat(filled), "-".repeat(empty))
}

fn print_ranking_colored(ranked: &[analyzer::RankedFile]) {
    println!("\n{}\n", "Bug Risk Report".bold().underline());
    for (i, entry) in ranked.iter().enumerate() {
        let rank: colored::ColoredString = format!("{:>3}.", i + 1).dimmed();
        let score: colored::ColoredString = risk_color(entry.risk_score);
        let bar: String = risk_bar(entry.risk_score);
        let bar_colored: String = if entry.risk_score >= 0.7 {
            bar.red().to_string()
        } else if entry.risk_score >= 0.4 {
            bar.yellow().to_string()
        } else {
            bar.green().to_string()
        };
        println!("  {rank} {:<50} {score}  {bar_colored}", entry.file);
        if !entry.reasons.is_empty() {
            let reasons = entry
                .reasons
                .iter()
                .map(|r| r.dimmed().to_string())
                .collect::<Vec<_>>()
                .join(" | ");
            println!("       {reasons}");
        }
    }
    println!();
}

fn print_summary(ranked: &[analyzer::RankedFile]) {
    if ranked.is_empty() {
        return;
    }
    let total = ranked.len();
    let high = ranked.iter().filter(|r| r.risk_score >= 0.7).count();
    let medium = ranked
        .iter()
        .filter(|r| r.risk_score >= 0.4 && r.risk_score < 0.7)
        .count();
    let low = ranked.iter().filter(|r| r.risk_score < 0.4).count();

    let avg = ranked.iter().map(|r| r.risk_score).sum::<f64>() / total as f64;

    println!(
        "  {} {} files analyzed | avg risk {:.2} | {} high | {} medium | {} low",
        "Summary:".bold(),
        total,
        avg,
        high.to_string().red(),
        medium.to_string().yellow(),
        low.to_string().green(),
    );
    println!();
}

fn print_json(ranked: &[analyzer::RankedFile]) {
    #[derive(serde::Serialize)]
    struct Entry {
        file: String,
        risk_score: f64,
        reasons: Vec<String>,
    }
    let entries: Vec<Entry> = ranked
        .iter()
        .map(|r| Entry {
            file: r.file.clone(),
            risk_score: r.risk_score,
            reasons: r.reasons.iter().map(|s| s.to_string()).collect(),
        })
        .collect();
    let out = serde_json::to_string_pretty(&entries).expect("failed to serialize");
    println!("{out}");
}
