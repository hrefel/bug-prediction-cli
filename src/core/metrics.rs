use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use rayon::prelude::*;
use serde::Serialize;

use super::git_parser::FileChange;

const RECENT_WINDOW_DAYS: u64 = 30;

#[derive(Debug, Serialize)]
pub struct FileMetrics {
    pub file: String,
    pub commit_frequency: u32,
    pub lines_changed: u32,
    pub developer_count: u32,
    pub recent_changes: u32,
}

struct Accumulator {
    commit_frequency: u32,
    lines_changed: u32,
    developers: HashSet<String>,
    recent_changes: u32,
}

impl Accumulator {
    fn new() -> Self {
        Self {
            commit_frequency: 0,
            lines_changed: 0,
            developers: HashSet::new(),
            recent_changes: 0,
        }
    }
}

pub fn aggregate(changes: &[FileChange]) -> Vec<FileMetrics> {
    let cutoff: String = recent_cutoff_date();

    let map: HashMap<&str, Accumulator> = changes
        .par_iter()
        .fold(HashMap::<&str, Accumulator>::new, |mut map: HashMap<&str, Accumulator>, change| {
            let acc: &mut Accumulator = map.entry(&change.file).or_insert_with(Accumulator::new);
            acc.commit_frequency += 1;
            acc.lines_changed += change.lines_added + change.lines_deleted;
            acc.developers.insert(change.author.clone());
            if change.date >= cutoff {
                acc.recent_changes += 1;
            }
            map
        })
        .reduce(HashMap::new, |mut a, b| {
            for (file, acc_b) in b {
                a.entry(file)
                    .and_modify(|acc_a: &mut Accumulator| {
                        acc_a.commit_frequency += acc_b.commit_frequency;
                        acc_a.lines_changed += acc_b.lines_changed;
                        acc_a.developers.extend(acc_b.developers.iter().cloned());
                        acc_a.recent_changes += acc_b.recent_changes;
                    })
                    .or_insert(acc_b);
            }
            a
        });

    let mut results: Vec<FileMetrics> = map
        .into_iter()
        .map(|(file, acc)| FileMetrics {
            file: file.to_owned(),
            commit_frequency: acc.commit_frequency,
            lines_changed: acc.lines_changed,
            developer_count: acc.developers.len() as u32,
            recent_changes: acc.recent_changes,
        })
        .collect();

    results.par_sort_unstable_by(|a, b| b.commit_frequency.cmp(&a.commit_frequency));
    results
}

fn recent_cutoff_date() -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("system clock before unix epoch");
    let cutoff_secs = now.as_secs().saturating_sub(RECENT_WINDOW_DAYS * 86400);
    epoch_to_date(cutoff_secs as i64)
}

fn epoch_to_date(seconds: i64) -> String {
    let days = seconds / 86400;
    let mut year = 1970i64;
    let mut remaining = days;

    loop {
        let dy = if is_leap(year) { 366 } else { 365 };
        if remaining < dy {
            break;
        }
        remaining -= dy;
        year += 1;
    }

    let months: [i64; 12] = if is_leap(year) {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };

    let mut month = 1;
    for (i, &d) in months.iter().enumerate() {
        if remaining < d {
            month = i + 1;
            break;
        }
        remaining -= d;
    }

    let day = remaining + 1;
    format!("{year}-{month:02}-{day:02}")
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_change(file: &str, author: &str, added: u32, deleted: u32) -> FileChange {
        make_change_with_date(file, author, added, deleted, "2026-01-01")
    }

    fn make_change_with_date(
        file: &str,
        author: &str,
        added: u32,
        deleted: u32,
        date: &str,
    ) -> FileChange {
        FileChange {
            file: file.to_owned(),
            commit: "abc123".to_owned(),
            author: author.to_owned(),
            date: date.to_owned(),
            lines_added: added,
            lines_deleted: deleted,
            message: String::new(),
        }
    }

    #[test]
    fn single_file_single_commit() {
        let changes = vec![make_change("src/main.rs", "alice", 10, 2)];
        let metrics = aggregate(&changes);
        assert_eq!(metrics.len(), 1);
        assert_eq!(metrics[0].file, "src/main.rs");
        assert_eq!(metrics[0].commit_frequency, 1);
        assert_eq!(metrics[0].lines_changed, 12);
        assert_eq!(metrics[0].developer_count, 1);
    }

    #[test]
    fn multiple_commits_multiple_developers() {
        let changes = vec![
            make_change("src/auth.ts", "alice", 20, 5),
            make_change("src/auth.ts", "bob", 10, 3),
            make_change("src/auth.ts", "alice", 8, 2),
            make_change("src/db.ts", "carol", 50, 0),
        ];
        let metrics = aggregate(&changes);
        assert_eq!(metrics.len(), 2);

        let auth = metrics.iter().find(|m| m.file == "src/auth.ts").unwrap();
        assert_eq!(auth.commit_frequency, 3);
        assert_eq!(auth.lines_changed, 48);
        assert_eq!(auth.developer_count, 2);

        let db = metrics.iter().find(|m| m.file == "src/db.ts").unwrap();
        assert_eq!(db.commit_frequency, 1);
        assert_eq!(db.lines_changed, 50);
        assert_eq!(db.developer_count, 1);
    }

    #[test]
    fn empty_input() {
        let metrics = aggregate(&[]);
        assert!(metrics.is_empty());
    }

    #[test]
    fn sorted_by_frequency_descending() {
        let changes = vec![
            make_change("rare.rs", "alice", 1, 0),
            make_change("frequent.rs", "alice", 1, 0),
            make_change("frequent.rs", "bob", 1, 0),
            make_change("frequent.rs", "carol", 1, 0),
        ];
        let metrics = aggregate(&changes);
        assert_eq!(metrics[0].file, "frequent.rs");
        assert_eq!(metrics[1].file, "rare.rs");
    }

    #[test]
    fn recent_changes_counts_only_last_30_days() {
        let cutoff = recent_cutoff_date();
        let changes = vec![
            // Recent: today's cutoff or later
            make_change_with_date("src/cart.ts", "alice", 5, 1, &cutoff),
            make_change_with_date("src/cart.ts", "bob", 3, 0, "2099-01-01"),
            // Old: well before cutoff
            make_change_with_date("src/cart.ts", "alice", 2, 1, "2020-01-01"),
        ];
        let metrics = aggregate(&changes);
        assert_eq!(metrics.len(), 1);
        assert_eq!(metrics[0].commit_frequency, 3);
        assert_eq!(metrics[0].recent_changes, 2);
    }

    #[test]
    fn all_old_commits_zero_recent() {
        let changes = vec![
            make_change_with_date("old.rs", "alice", 10, 0, "2020-06-15"),
            make_change_with_date("old.rs", "bob", 5, 2, "2021-03-01"),
        ];
        let metrics = aggregate(&changes);
        assert_eq!(metrics[0].recent_changes, 0);
    }
}
