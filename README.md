# bugpred

CLI tool that analyzes git repositories and predicts which files are most likely to contain bugs.

Walks the full commit history, computes churn metrics, and ranks every tracked file by risk score with human-readable explanations.

## Install

```
cargo install --path .
```

## Usage

### Scan a repository

```
bugpred scan
```

Analyzes the current directory's git history and prints a colored risk report:

```
Bug Risk Report

    1. src/auth/login.ts                                    0.92  ####################
       High churn | Unstable file | Too many contributors
    2. src/ui/dashboard.tsx                                  0.78  ################----
       Unstable file | Too many contributors | Large change volume
    3. src/cart/checkout.ts                                  0.65  #############-------
       High churn | Unstable file
    4. src/payment/stripe.ts                                 0.31  ######--------------
    5. src/utils/logger.ts                                   0.08  ##------------------

  Summary: 5 files analyzed | avg risk 0.55 | 2 high | 1 medium | 2 low
```

### Options

```
bugpred scan [PATH] [--top N] [--json]
```

| Flag       | Description                                      |
|------------|--------------------------------------------------|
| `PATH`     | Path to a git repository (defaults to `.`)       |
| `--top N`  | Show only the N riskiest files                   |
| `--json`   | Output results as JSON instead of a colored table |

#### Scan a different repo

```
bugpred scan /path/to/repo
```

#### Top 10 riskiest files

```
bugpred scan --top 10
```

#### JSON output (for CI/scripts)

```
bugpred scan --json
```

```json
[
  {
    "file": "src/auth/login.ts",
    "risk_score": 0.92,
    "reasons": ["High churn", "Unstable file", "Too many contributors"]
  }
]
```

### Generate training data

```
bugpred train-data
```

Exports per-file feature vectors to `dataset/dataset.csv` for ML model training. See `examples/dataset.csv` for the expected format.

## How it works

1. **Git parsing** -- Walks every commit via libgit2, extracts per-file change records (lines added/deleted, author, date).

2. **Metric aggregation** -- Parallel reduction (rayon) computes per-file metrics: commit frequency, total lines changed, unique developer count, recent changes (last 30 days).

3. **Feature engineering** -- Computes file age (days since first commit) and builds a 5-dimensional feature vector per file.

4. **Risk prediction** -- Tries an external ML model (`predict.py` via stdin/stdout JSON). Falls back to a built-in heuristic scorer that normalizes metrics and applies weighted scoring:
   - Commit frequency (30%)
   - Recent changes (25%)
   - Lines changed (20%)
   - Developer count (15%)
   - File newness (10%)

5. **Explanations** -- Heuristic rules flag specific risk factors: "High churn", "Unstable file", "Too many contributors", "Large change volume", "Newly added file".

## Risk thresholds

| Score       | Level  | Color  |
|-------------|--------|--------|
| >= 0.70     | High   | Red    |
| 0.40 - 0.69 | Medium | Yellow |
| < 0.40     | Low    | Green  |

## License

MIT
