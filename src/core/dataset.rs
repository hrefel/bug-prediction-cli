use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;

use super::features::FileFeatures;
use super::git_parser::FileChange;

const DATASET_DIR: &str = "dataset";
const DATASET_PATH: &str = "dataset/dataset.csv";

const BUG_KEYWORDS: &[&str] = &[
    "fix", "bug", "patch", "hotfix", "defect", "issue", "crash", "error", "fault", "resolve",
    "repair", "regression", "broken", "incorrect", "fail", "flaky", "vulnerable", "security", "leak", "overflow", "underflow", "null pointer", "memory corruption",
];

#[derive(Serialize)]
struct CsvRow<'a> {
    file: &'a str,
    age: u64,
    commits: u32,
    lines: u32,
    recent: u32,
    devs: u32,
    label: u8,
}

/// Files touched by commits whose message contains bug-related keywords.
fn buggy_files(changes: &[FileChange]) -> HashSet<String> {
    changes
        .iter()
        .filter(|c| {
            let msg = c.message.to_lowercase();
            BUG_KEYWORDS.iter().any(|kw| msg.contains(kw))
        })
        .map(|c| c.file.clone())
        .collect()
}

pub fn export_csv(features: &[FileFeatures], changes: &[FileChange]) -> io::Result<()> {
    export_csv_to(
        features,
        changes,
        Path::new(DATASET_DIR),
        Path::new(DATASET_PATH),
    )
}

fn export_csv_to(
    features: &[FileFeatures],
    changes: &[FileChange],
    dir: &Path,
    path: &Path,
) -> io::Result<()> {
    if !dir.exists() {
        fs::create_dir_all(dir)?;
    }

    let buggy = buggy_files(changes);
    let mut wtr = csv::Writer::from_path(path)?;

    for f in features {
        let label = if buggy.contains(&f.file) { 1 } else { 0 };
        wtr.serialize(CsvRow {
            file: &f.file,
            age: f.file_age,
            commits: f.commit_frequency,
            lines: f.lines_changed,
            recent: f.recent_changes,
            devs: f.developer_count,
            label,
        })?;
    }

    wtr.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_features(file: &str, age: u64, commits: u32) -> FileFeatures {
        FileFeatures {
            file: file.to_owned(),
            file_age: age,
            commit_frequency: commits,
            lines_changed: 100,
            recent_changes: 5,
            developer_count: 2,
        }
    }

    fn make_change(file: &str, message: &str) -> FileChange {
        FileChange {
            file: file.to_owned(),
            commit: "abc123".to_owned(),
            author: "alice".to_owned(),
            date: "2025-01-01".to_owned(),
            lines_added: 5,
            lines_deleted: 1,
            message: message.to_owned(),
        }
    }

    #[test]
    fn writes_csv_with_auto_labels() {
        let tmp = std::env::temp_dir().join("bugpred_test_label");
        let csv_path = tmp.join("dataset.csv");
        let features = vec![
            make_features("auth.ts", 200, 40),
            make_features("cart.ts", 120, 10),
        ];
        let changes = vec![
            make_change("auth.ts", "fix login crash"),
            make_change("cart.ts", "add checkout page"),
        ];

        export_csv_to(&features, &changes, &tmp, &csv_path).expect("failed to write csv");

        let content = fs::read_to_string(&csv_path).expect("failed to read csv");
        let lines: Vec<&str> = content.lines().collect();

        assert_eq!(lines[0], "file,age,commits,lines,recent,devs,label");
        assert_eq!(lines[1], "auth.ts,200,40,100,5,2,1"); // buggy
        assert_eq!(lines[2], "cart.ts,120,10,100,5,2,0"); // clean
        assert_eq!(lines.len(), 3);

        fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn buggy_files_detects_keywords() {
        let changes = vec![
            make_change("a.rs", "fix: null pointer"),
            make_change("b.rs", "add new feature"),
            make_change("c.rs", "hotfix for production bug"),
            make_change("d.rs", "refactor error handling"),
        ];
        let buggy = buggy_files(&changes);
        assert!(buggy.contains("a.rs"));
        assert!(!buggy.contains("b.rs"));
        assert!(buggy.contains("c.rs"));
        assert!(buggy.contains("d.rs")); // contains "error"
    }

    #[test]
    fn empty_features_writes_empty_file() {
        let tmp = std::env::temp_dir().join("bugpred_test_empty");
        let csv_path = tmp.join("dataset.csv");

        export_csv_to(&[], &[], &tmp, &csv_path).expect("failed to write csv");

        let content = fs::read_to_string(&csv_path).expect("failed to read csv");
        assert!(content.is_empty());

        fs::remove_dir_all(&tmp).ok();
    }
}
