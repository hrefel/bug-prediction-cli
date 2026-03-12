use super::git_parser::FileChange;

/// File extensions that rarely contain meaningful bug-prone logic.
const EXCLUDED_EXTENSIONS: &[&str] = &[
    // Lock files & dependency manifests
    ".lock",
    ".sum",
    // Coverage & test reports
    ".lcov",
    ".gcov",
    ".gcno",
    ".gcda",
    ".coveragexml",
    // Build artifacts & compiled output
    ".o",
    ".so",
    ".dylib",
    ".dll",
    ".exe",
    ".class",
    ".pyc",
    ".pyo",
    ".wasm",
    ".min.js",
    ".min.css",
    ".map",
    // Images, fonts, media
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".svg",
    ".ico",
    ".webp",
    ".woff",
    ".woff2",
    ".ttf",
    ".eot",
    ".mp3",
    ".mp4",
    ".pdf",
    // Data & serialization
    ".csv",
    ".parquet",
    ".sqlite",
    ".db",
];

/// File paths (prefix match) that are typically non-source.
const EXCLUDED_PATHS: &[&str] = &[
    // Dependency directories
    "node_modules/",
    "vendor/",
    ".venv/",
    "venv/",
    "__pycache__/",
    // Build output
    "target/",
    "dist/",
    "build/",
    "out/",
    ".next/",
    // Coverage & CI
    "coverage/",
    ".nyc_output/",
    // IDE & editor
    ".idea/",
    ".vscode/",
    // Git
    ".git/",
];

/// File names (exact match) that are config/metadata, not bug-prone source.
const EXCLUDED_FILES: &[&str] = &[
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "composer.lock",
    "Gemfile.lock",
    "Pipfile.lock",
    "poetry.lock",
    ".gitignore",
    ".gitattributes",
    ".editorconfig",
    ".prettierrc",
    ".eslintrc",
    ".eslintrc.js",
    ".eslintrc.json",
    "prettier.config.js",
    ".dockerignore",
    "Dockerfile",
    "docker-compose.yml",
    "docker-compose.yaml",
    "Makefile",
    "Procfile",
    "LICENSE",
    "LICENSE.md",
    "CHANGELOG.md",
    "CHANGES.md",
    "CONTRIBUTING.md",
    ".env.example",
    "renovate.json",
    ".dependabot/config.yml",
];

fn is_excluded_by_default(path: &str) -> bool {
    let lower = path.to_lowercase();

    for ext in EXCLUDED_EXTENSIONS {
        if lower.ends_with(ext) {
            return true;
        }
    }

    for prefix in EXCLUDED_PATHS {
        if lower.starts_with(prefix) {
            return true;
        }
    }

    let file_name = path.rsplit('/').next().unwrap_or(path);
    for name in EXCLUDED_FILES {
        if file_name.eq_ignore_ascii_case(name) {
            return true;
        }
    }

    false
}

fn matches_custom_pattern(path: &str, pattern: &str) -> bool {
    if let Some(glob) = pattern.strip_prefix("*.") {
        // Extension glob: *.json
        path.ends_with(&format!(".{glob}"))
    } else if pattern.ends_with('/') {
        // Directory prefix: vendor/
        path.starts_with(pattern)
    } else {
        // Exact or substring
        path == pattern || path.contains(pattern)
    }
}

/// Filter out non-source files from change records.
/// Applies default exclusions (unless disabled) plus any user-supplied patterns.
pub fn filter_changes(
    changes: Vec<FileChange>,
    extra_excludes: &[String],
    no_default_excludes: bool,
) -> Vec<FileChange> {
    changes
        .into_iter()
        .filter(|c| {
            if !no_default_excludes && is_excluded_by_default(&c.file) {
                return false;
            }
            for pattern in extra_excludes {
                if matches_custom_pattern(&c.file, pattern) {
                    return false;
                }
            }
            true
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(file: &str) -> FileChange {
        FileChange {
            file: file.to_owned(),
            commit: "abc".to_owned(),
            author: "a".to_owned(),
            date: "2025-01-01".to_owned(),
            lines_added: 1,
            lines_deleted: 0,
            message: String::new(),
        }
    }

    #[test]
    fn excludes_lock_files() {
        assert!(is_excluded_by_default("Cargo.lock"));
        assert!(is_excluded_by_default("package-lock.json"));
        assert!(is_excluded_by_default("go.sum"));
    }

    #[test]
    fn excludes_build_dirs() {
        assert!(is_excluded_by_default("target/debug/bugpred"));
        assert!(is_excluded_by_default("node_modules/express/index.js"));
        assert!(is_excluded_by_default("dist/bundle.js"));
    }

    #[test]
    fn excludes_images_and_binaries() {
        assert!(is_excluded_by_default("logo.png"));
        assert!(is_excluded_by_default("app.wasm"));
        assert!(is_excluded_by_default("style.min.css"));
    }

    #[test]
    fn excludes_config_files() {
        assert!(is_excluded_by_default(".gitignore"));
        assert!(is_excluded_by_default("Dockerfile"));
        assert!(is_excluded_by_default("LICENSE"));
    }

    #[test]
    fn keeps_source_files() {
        assert!(!is_excluded_by_default("src/main.rs"));
        assert!(!is_excluded_by_default("lib/auth.ts"));
        assert!(!is_excluded_by_default("app/models/user.py"));
        assert!(!is_excluded_by_default("index.js"));
    }

    #[test]
    fn custom_extension_pattern() {
        assert!(matches_custom_pattern("config.json", "*.json"));
        assert!(!matches_custom_pattern("src/main.rs", "*.json"));
    }

    #[test]
    fn custom_directory_pattern() {
        assert!(matches_custom_pattern("docs/api.md", "docs/"));
        assert!(!matches_custom_pattern("src/main.rs", "docs/"));
    }

    #[test]
    fn custom_substring_pattern() {
        assert!(matches_custom_pattern("src/generated/api.ts", "generated"));
        assert!(!matches_custom_pattern("src/main.rs", "generated"));
    }

    #[test]
    fn filter_changes_applies_both() {
        let changes = vec![
            change("src/main.rs"),
            change("Cargo.lock"),
            change("docs/readme.md"),
            change("target/debug/app"),
        ];
        let filtered = filter_changes(changes, &["docs/".to_owned()], false);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].file, "src/main.rs");
    }

    #[test]
    fn no_default_excludes_keeps_everything() {
        let changes = vec![
            change("src/main.rs"),
            change("Cargo.lock"),
            change("target/debug/app"),
        ];
        let filtered = filter_changes(changes, &[], true);
        assert_eq!(filtered.len(), 3);
    }
}
