use super::features::FileFeatures;

pub struct Explanation {
    pub file: String,
    pub reasons: Vec<&'static str>,
}

pub fn explain(features: &[FileFeatures]) -> Vec<Explanation> {
    features
        .iter()
        .map(|f| {
            let mut reasons = Vec::new();

            if f.commit_frequency > 50 {
                reasons.push("High churn");
            }
            if f.recent_changes > 10 {
                reasons.push("Unstable file");
            }
            if f.developer_count > 5 {
                reasons.push("Too many contributors");
            }
            if f.lines_changed > 1000 {
                reasons.push("Large change volume");
            }
            if f.file_age < 30 {
                reasons.push("Newly added file");
            }

            Explanation {
                file: f.file.clone(),
                reasons,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_features(
        commit_frequency: u32,
        recent_changes: u32,
        developer_count: u32,
        lines_changed: u32,
        file_age: u64,
    ) -> FileFeatures {
        FileFeatures {
            file: "test.rs".to_owned(),
            file_age,
            commit_frequency,
            lines_changed,
            recent_changes,
            developer_count,
        }
    }

    #[test]
    fn high_churn() {
        let f = vec![make_features(60, 0, 1, 100, 365)];
        let explanations = explain(&f);
        assert!(explanations[0].reasons.contains(&"High churn"));
    }

    #[test]
    fn unstable_file() {
        let f = vec![make_features(5, 15, 1, 100, 365)];
        let explanations = explain(&f);
        assert!(explanations[0].reasons.contains(&"Unstable file"));
    }

    #[test]
    fn too_many_contributors() {
        let f = vec![make_features(5, 1, 8, 100, 365)];
        let explanations = explain(&f);
        assert!(explanations[0].reasons.contains(&"Too many contributors"));
    }

    #[test]
    fn large_change_volume() {
        let f = vec![make_features(5, 1, 2, 2000, 365)];
        let explanations = explain(&f);
        assert!(explanations[0].reasons.contains(&"Large change volume"));
    }

    #[test]
    fn newly_added_file() {
        let f = vec![make_features(5, 1, 2, 100, 10)];
        let explanations = explain(&f);
        assert!(explanations[0].reasons.contains(&"Newly added file"));
    }

    #[test]
    fn no_reasons_for_low_risk() {
        let f = vec![make_features(5, 1, 2, 100, 365)];
        let explanations = explain(&f);
        assert!(explanations[0].reasons.is_empty());
    }

    #[test]
    fn multiple_reasons() {
        let f = vec![make_features(60, 15, 8, 2000, 10)];
        let explanations = explain(&f);
        assert_eq!(explanations[0].reasons.len(), 5);
    }
}
