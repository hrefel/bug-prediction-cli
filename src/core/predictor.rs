use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use super::features::FileFeatures;

#[derive(Debug)]
pub struct Prediction {
    pub file: String,
    pub risk_score: f64,
}

/// Try the ML model first; fall back to heuristic scoring.
pub fn predict(features: &[FileFeatures]) -> Vec<Prediction> {
    match predict_ml(features) {
        Ok(p) => p,
        Err(_) => predict_heuristic(features),
    }
}

/// Heuristic risk scorer that works without an external model.
/// Normalizes each metric to [0,1] using the dataset max, then computes
/// a weighted sum.
fn predict_heuristic(features: &[FileFeatures]) -> Vec<Prediction> {
    if features.is_empty() {
        return Vec::new();
    }

    let max_commits = features
        .iter()
        .map(|f| f.commit_frequency)
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    let max_lines = features
        .iter()
        .map(|f| f.lines_changed)
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    let max_recent = features
        .iter()
        .map(|f| f.recent_changes)
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    let max_devs = features
        .iter()
        .map(|f| f.developer_count)
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    let max_age = features
        .iter()
        .map(|f| f.file_age)
        .max()
        .unwrap_or(1)
        .max(1) as f64;

    features
        .iter()
        .map(|f| {
            let commit_norm = f.commit_frequency as f64 / max_commits;
            let lines_norm = f.lines_changed as f64 / max_lines;
            let recent_norm = f.recent_changes as f64 / max_recent;
            let devs_norm = f.developer_count as f64 / max_devs;
            // Newer files are riskier: invert age
            let age_norm = 1.0 - (f.file_age as f64 / max_age);

            let score = 0.30 * commit_norm
                + 0.25 * recent_norm
                + 0.20 * lines_norm
                + 0.15 * devs_norm
                + 0.10 * age_norm;

            Prediction {
                file: f.file.clone(),
                risk_score: score.clamp(0.0, 1.0),
            }
        })
        .collect()
}

fn ml_script_path() -> std::path::PathBuf {
    // Look for predict.py relative to the binary's location: ../ml-python/predict.py
    if let Ok(exe) = std::env::current_exe() {
        let candidate = exe
            .parent()
            .unwrap_or(Path::new("."))
            .join("../../ml-python/predict.py");
        if candidate.exists() {
            return candidate;
        }
    }
    // Fallback: sibling directory from project root
    let candidate = Path::new("../ml-python/predict.py");
    if candidate.exists() {
        return candidate.to_path_buf();
    }
    // Last resort: check BUGPRED_MODEL_DIR env var
    if let Ok(dir) = std::env::var("BUGPRED_MODEL_DIR") {
        return Path::new(&dir).join("predict.py");
    }
    Path::new("predict.py").to_path_buf()
}

fn predict_ml(features: &[FileFeatures]) -> Result<Vec<Prediction>, String> {
    let script = ml_script_path();

    let vectors: Vec<serde_json::Value> = features
        .iter()
        .map(|f| {
            serde_json::json!({
                "file": f.file,
                "features": f.feature_vector(),
            })
        })
        .collect();

    let input =
        serde_json::to_string(&vectors).map_err(|e| format!("JSON serialize error: {e}"))?;

    let mut child = Command::new("python3")
        .arg(&script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn python3: {e}"))?;

    child
        .stdin
        .take()
        .ok_or("failed to open stdin")?
        .write_all(input.as_bytes())
        .map_err(|e| format!("failed to write to stdin: {e}"))?;

    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed to wait on python3: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("predict.py failed: {stderr}"));
    }

    let results: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("failed to parse prediction output: {e}"))?;

    results
        .iter()
        .map(|v| {
            let file = v["file"]
                .as_str()
                .ok_or("missing 'file' in prediction output")?
                .to_owned();
            let risk_score = v["risk_score"]
                .as_f64()
                .ok_or("missing 'risk_score' in prediction output")?;
            Ok(Prediction { file, risk_score })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_features(
        file: &str,
        commits: u32,
        lines: u32,
        recent: u32,
        devs: u32,
        age: u64,
    ) -> FileFeatures {
        FileFeatures {
            file: file.to_owned(),
            file_age: age,
            commit_frequency: commits,
            lines_changed: lines,
            recent_changes: recent,
            developer_count: devs,
        }
    }

    #[test]
    fn predict_falls_back_to_heuristic() {
        let features = vec![make_features("test.rs", 5, 200, 2, 3, 100)];
        // Without predict.py, predict() should still succeed via heuristic
        let result = predict(&features);
        assert_eq!(result.len(), 1);
        assert!(result[0].risk_score >= 0.0 && result[0].risk_score <= 1.0);
    }

    #[test]
    fn heuristic_scores_are_bounded() {
        let features = vec![
            make_features("high.rs", 100, 5000, 20, 10, 5),
            make_features("low.rs", 1, 10, 0, 1, 365),
        ];
        let results = predict_heuristic(&features);
        for r in &results {
            assert!(r.risk_score >= 0.0 && r.risk_score <= 1.0);
        }
    }

    #[test]
    fn heuristic_higher_churn_means_higher_risk() {
        let features = vec![
            make_features("hot.rs", 50, 1000, 10, 5, 100),
            make_features("cold.rs", 1, 10, 0, 1, 100),
        ];
        let results = predict_heuristic(&features);
        let hot = results.iter().find(|r| r.file == "hot.rs").unwrap();
        let cold = results.iter().find(|r| r.file == "cold.rs").unwrap();
        assert!(hot.risk_score > cold.risk_score);
    }

    #[test]
    fn heuristic_empty_input() {
        let results = predict_heuristic(&[]);
        assert!(results.is_empty());
    }

    #[test]
    fn predict_always_returns_results() {
        // predict() must always succeed regardless of ML model availability
        let features = vec![
            make_features("a.rs", 10, 500, 5, 3, 50),
            make_features("b.rs", 2, 20, 1, 1, 200),
        ];
        let results = predict(&features);
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.risk_score >= 0.0 && r.risk_score <= 1.0));
    }
}
