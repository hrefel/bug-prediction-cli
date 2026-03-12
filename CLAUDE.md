# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

CLI tool that analyzes git repositories and predicts risky files using machine learning. Written in Rust (edition 2024).

## Build Commands

- **Build:** `cargo build`
- **Run:** `cargo run -- <command>`
- **Test:** `cargo test`
- **Run single test:** `cargo test <test_name>`
- **Check (fast compile check):** `cargo check`
- **Lint:** `cargo clippy`
- **Format:** `cargo fmt`

## CLI Usage

- `bugpred scan [path] [--top N] [--json]` — Analyze git history, predict per-file risk scores, and display a colored ranked list (highest risk first) with summary stats. `--top N` limits output to the N riskiest files. `--json` outputs results as JSON. Falls back to JSON metrics if the prediction model is unavailable. Defaults to current directory.
- `bugpred train-data` — Generate training data from git history

## Architecture

Single-binary Rust CLI using clap (derive API). Entry point is `src/main.rs`.

- **`src/cli/`** — Command parsing and dispatch. `mod.rs` defines the top-level `Cli` struct (clap `Parser`). `commands.rs` defines the `Command` enum (clap `Subcommand`) with an `execute()` method that dispatches to the appropriate logic.
- **`src/core/`** — Git analysis and risk scoring.
  - `git_parser.rs` — Walks full git history via `git2`, extracts per-file change records (`FileChange`: file path, commit hash, author, date, lines added/deleted).
  - `metrics.rs` — Parallel aggregator (rayon) that reduces `FileChange` records into per-file `FileMetrics` (commit_frequency, lines_changed, developer_count, recent_changes) using fold/reduce over thread-local HashMaps. `recent_changes` counts commits in the last 30 days using a date cutoff derived from `SystemTime`.
  - `features.rs` — Builds `FileFeatures` from raw changes and metrics using parallel fold/reduce (rayon) for first-seen dates and parallel map for feature construction. Computes `file_age` (days since earliest commit) and exposes a `feature_vector()` method returning `[f64; 5]` for ML input.
  - `predictor.rs` — Shells out to `predict.py` via stdin/stdout JSON. Sends feature vectors, receives `Prediction` (file + risk_score).
  - `explanations.rs` — Heuristic explanation engine. `explain()` takes `FileFeatures` and returns per-file human-readable reasons (e.g. "High churn", "Unstable file", "Too many contributors", "Large change volume", "Newly added file") based on threshold rules.
  - `analyzer.rs` — Risk ranking engine. `rank_by_risk()` collects features, calls the predictor and explanation engine, and sorts results by risk score descending. `RankedFile` includes a `reasons` field with heuristic explanations.
  - `dataset.rs` — Exports `FileFeatures` to CSV (`dataset/dataset.csv`) for ML training.
- **`src/ml/`** — ML model training and inference (not yet implemented).
- **`src/dataset/`** — Training data generation and storage (not yet implemented).
