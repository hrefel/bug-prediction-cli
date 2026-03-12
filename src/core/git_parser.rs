use std::path::Path;

use git2::{DiffOptions, Repository};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct FileChange {
    pub file: String,
    pub commit: String,
    pub author: String,
    pub date: String,
    pub lines_added: u32,
    pub lines_deleted: u32,
    pub message: String,
}

pub fn parse_history(repo_path: &Path) -> Result<Vec<FileChange>, git2::Error> {
    let repo = Repository::open(repo_path).map_err(|e| {
        git2::Error::from_str(&format!(
            "could not open git repository at '{}': {e}",
            repo_path.display()
        ))
    })?;
    let mut revwalk = repo.revwalk()?;
    revwalk
        .push_head()
        .map_err(|_| git2::Error::from_str("no commits found — HEAD does not exist"))?;
    revwalk.set_sorting(git2::Sort::TIME)?;

    let mut changes = Vec::new();

    for oid in revwalk {
        let oid = oid?;
        let commit = repo.find_commit(oid)?;
        let commit_hash = oid.to_string();
        let author = commit.author().name().unwrap_or("unknown").to_string();
        let message = commit.message().unwrap_or("").to_string();
        let time = commit.time();
        let date = format_epoch(time.seconds());

        let tree = commit.tree()?;
        let parent_tree = if commit.parent_count() > 0 {
            Some(commit.parent(0)?.tree()?)
        } else {
            None
        };

        let mut diff_opts = DiffOptions::new();
        let diff =
            repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut diff_opts))?;

        diff.foreach(
            &mut |delta, _progress| {
                let path = delta
                    .new_file()
                    .path()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();

                changes.push(FileChange {
                    file: path,
                    commit: commit_hash.clone(),
                    author: author.clone(),
                    date: date.clone(),
                    lines_added: 0,
                    lines_deleted: 0,
                    message: message.clone(),
                });
                true
            },
            None,
            None,
            None,
        )?;

        // Second pass: collect line stats per file
        let stats_diff = repo.diff_tree_to_tree(
            parent_tree.as_ref(),
            Some(&tree),
            Some(&mut DiffOptions::new()),
        )?;

        let mut file_index = changes.len();
        // Walk backwards to find entries we just pushed for this commit
        let commit_start = changes
            .iter()
            .rposition(|c| c.commit != commit_hash)
            .map(|i| i + 1)
            .unwrap_or(0);

        stats_diff.foreach(
            &mut |_delta, _progress| {
                file_index = commit_start;
                true
            },
            None,
            None,
            Some(&mut |delta, _hunk, line| {
                if let Some(path) = delta.new_file().path() {
                    let path_str = path.to_string_lossy();
                    // Find matching entry
                    for entry in &mut changes[commit_start..] {
                        if entry.file == path_str.as_ref() {
                            match line.origin() {
                                '+' => entry.lines_added += 1,
                                '-' => entry.lines_deleted += 1,
                                _ => {}
                            }
                            break;
                        }
                    }
                }
                true
            }),
        )?;
    }

    Ok(changes)
}

fn format_epoch(seconds: i64) -> String {
    let secs_per_day = 86400;
    let days = seconds / secs_per_day;

    // Days from epoch to year, accounting for leap years
    let mut year = 1970;
    let mut remaining_days = days;

    loop {
        let days_in_year = if is_leap(year) { 366 } else { 365 };
        if remaining_days < days_in_year {
            break;
        }
        remaining_days -= days_in_year;
        year += 1;
    }

    let days_in_months: [i64; 12] = if is_leap(year) {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };

    let mut month = 0;
    for (i, &d) in days_in_months.iter().enumerate() {
        if remaining_days < d {
            month = i + 1;
            break;
        }
        remaining_days -= d;
    }

    let day = remaining_days + 1;
    format!("{year}-{month:02}-{day:02}")
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}
