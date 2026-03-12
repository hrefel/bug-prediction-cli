use std::collections::HashMap;
use std::time::SystemTime;

use rayon::prelude::*;
use serde::Serialize;

use super::git_parser::FileChange;
use super::metrics::FileMetrics;

#[derive(Debug, Serialize)]
pub struct FileFeatures {
    pub file: String,
    pub file_age: u64,
    pub commit_frequency: u32,
    pub lines_changed: u32,
    pub recent_changes: u32,
    pub developer_count: u32,
}

impl FileFeatures {
    pub fn feature_vector(&self) -> [f64; 5] {
        [
            self.file_age as f64,
            self.commit_frequency as f64,
            self.lines_changed as f64,
            self.recent_changes as f64,
            self.developer_count as f64,
        ]
    }
}

pub fn build_features(changes: &[FileChange], metrics: &[FileMetrics]) -> Vec<FileFeatures> {
    let today = current_date_string();
    let today_days = date_to_days(&today);

    // Find earliest commit date per file (parallel fold/reduce)
    let first_seen: HashMap<&str, &str> = changes
        .par_iter()
        .fold(HashMap::<&str, &str>::new, |mut map, change| {
            let entry = map.entry(&change.file).or_insert(&change.date);
            if change.date.as_str() < *entry {
                *entry = &change.date;
            }
            map
        })
        .reduce(HashMap::new, |mut a, b| {
            for (file, date_b) in b {
                let entry = a.entry(file).or_insert(date_b);
                if date_b < *entry {
                    *entry = date_b;
                }
            }
            a
        });

    let metrics_map: HashMap<&str, &FileMetrics> =
        metrics.iter().map(|m| (m.file.as_str(), m)).collect();

    let first_seen_vec: Vec<_> = first_seen.into_iter().collect();

    let mut results: Vec<FileFeatures> = first_seen_vec
        .par_iter()
        .filter_map(|&(file, first_date)| {
            let m = metrics_map.get(file)?;
            let first_days = date_to_days(first_date);
            let age = today_days.saturating_sub(first_days);
            Some(FileFeatures {
                file: file.to_owned(),
                file_age: age,
                commit_frequency: m.commit_frequency,
                lines_changed: m.lines_changed,
                recent_changes: m.recent_changes,
                developer_count: m.developer_count,
            })
        })
        .collect();

    results.par_sort_unstable_by(|a, b| b.commit_frequency.cmp(&a.commit_frequency));
    results
}

fn current_date_string() -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("system clock before unix epoch");
    epoch_secs_to_date(now.as_secs() as i64)
}

fn date_to_days(date: &str) -> u64 {
    // Parse "YYYY-MM-DD" and convert to days since epoch
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() != 3 {
        return 0;
    }
    let year: i64 = parts[0].parse().unwrap_or(1970);
    let month: u32 = parts[1].parse().unwrap_or(1);
    let day: u32 = parts[2].parse().unwrap_or(1);

    // Count days from epoch to start of year
    let mut days: i64 = 0;
    for y in 1970..year {
        days += if is_leap(y) { 366 } else { 365 };
    }

    let months: [u32; 12] = if is_leap(year) {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };

    for &m in months.iter().take(month.saturating_sub(1) as usize) {
        days += m as i64;
    }
    days += day.saturating_sub(1) as i64;

    days.max(0) as u64
}

fn epoch_secs_to_date(seconds: i64) -> String {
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
    use crate::core::git_parser::FileChange;
    use crate::core::metrics::FileMetrics;

    fn make_change(file: &str, date: &str) -> FileChange {
        FileChange {
            file: file.to_owned(),
            commit: "abc123".to_owned(),
            author: "alice".to_owned(),
            date: date.to_owned(),
            lines_added: 5,
            lines_deleted: 1,
            message: String::new(),
        }
    }

    fn make_metrics(file: &str) -> FileMetrics {
        FileMetrics {
            file: file.to_owned(),
            commit_frequency: 3,
            lines_changed: 18,
            developer_count: 2,
            recent_changes: 1,
        }
    }

    #[test]
    fn file_age_computed_from_earliest_commit() {
        let changes = vec![
            make_change("src/payment.ts", "2025-07-19"),
            make_change("src/payment.ts", "2025-09-01"),
            make_change("src/payment.ts", "2025-06-01"),
        ];
        let metrics = vec![make_metrics("src/payment.ts")];
        let features = build_features(&changes, &metrics);

        assert_eq!(features.len(), 1);
        assert_eq!(features[0].file, "src/payment.ts");
        // file_age should be days from 2025-06-01 to today
        let expected = date_to_days(&current_date_string()) - date_to_days("2025-06-01");
        assert_eq!(features[0].file_age, expected);
    }

    #[test]
    fn feature_vector_order() {
        let changes = vec![make_change("a.rs", "2025-01-01")];
        let metrics = vec![FileMetrics {
            file: "a.rs".to_owned(),
            commit_frequency: 10,
            lines_changed: 200,
            developer_count: 3,
            recent_changes: 5,
        }];
        let features = build_features(&changes, &metrics);
        let v = features[0].feature_vector();

        assert_eq!(v[0], features[0].file_age as f64);
        assert_eq!(v[1], 10.0);
        assert_eq!(v[2], 200.0);
        assert_eq!(v[3], 5.0);
        assert_eq!(v[4], 3.0);
    }

    #[test]
    fn date_to_days_basic() {
        assert_eq!(date_to_days("1970-01-01"), 0);
        assert_eq!(date_to_days("1970-01-02"), 1);
        assert_eq!(date_to_days("1970-02-01"), 31);
    }

    #[test]
    fn empty_inputs() {
        let features = build_features(&[], &[]);
        assert!(features.is_empty());
    }
}
