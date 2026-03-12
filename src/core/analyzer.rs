use std::collections::HashMap;

use super::explanations;
use super::features::FileFeatures;
use super::predictor::{self, Prediction};

#[derive(Debug)]
pub struct RankedFile {
    pub file: String,
    pub risk_score: f64,
    pub reasons: Vec<&'static str>,
}

pub fn rank_by_risk(features: &[FileFeatures]) -> Vec<RankedFile> {
    let predictions = predictor::predict(features);
    let explanation_list = explanations::explain(features);
    let reason_map: HashMap<&str, &[&'static str]> = explanation_list
        .iter()
        .map(|e| (e.file.as_str(), e.reasons.as_slice()))
        .collect();
    sort_descending(predictions, &reason_map)
}

fn sort_descending(
    mut predictions: Vec<Prediction>,
    reason_map: &HashMap<&str, &[&'static str]>,
) -> Vec<RankedFile> {
    predictions.sort_by(|a, b| {
        b.risk_score
            .partial_cmp(&a.risk_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    predictions
        .into_iter()
        .map(|p| {
            let reasons = reason_map
                .get(p.file.as_str())
                .map(|r| r.to_vec())
                .unwrap_or_default();
            RankedFile {
                file: p.file,
                risk_score: p.risk_score,
                reasons,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_reason_map() -> HashMap<&'static str, &'static [&'static str]> {
        HashMap::new()
    }

    #[test]
    fn sort_descending_orders_by_risk() {
        let predictions = vec![
            Prediction {
                file: "low.rs".to_owned(),
                risk_score: 0.20,
            },
            Prediction {
                file: "high.rs".to_owned(),
                risk_score: 0.95,
            },
            Prediction {
                file: "mid.rs".to_owned(),
                risk_score: 0.55,
            },
        ];
        let ranked = sort_descending(predictions, &empty_reason_map());
        assert_eq!(ranked[0].file, "high.rs");
        assert_eq!(ranked[1].file, "mid.rs");
        assert_eq!(ranked[2].file, "low.rs");
    }

    #[test]
    fn sort_descending_empty() {
        let ranked = sort_descending(vec![], &empty_reason_map());
        assert!(ranked.is_empty());
    }

    #[test]
    fn sort_descending_preserves_scores() {
        let predictions = vec![
            Prediction {
                file: "a.rs".to_owned(),
                risk_score: 0.82,
            },
            Prediction {
                file: "b.rs".to_owned(),
                risk_score: 0.74,
            },
        ];
        let ranked = sort_descending(predictions, &empty_reason_map());
        assert!((ranked[0].risk_score - 0.82).abs() < f64::EPSILON);
        assert!((ranked[1].risk_score - 0.74).abs() < f64::EPSILON);
    }

    #[test]
    fn sort_descending_attaches_reasons() {
        static REASONS: &[&str] = &["High churn", "Unstable file"];
        let mut reason_map: HashMap<&str, &[&str]> = HashMap::new();
        reason_map.insert("a.rs", REASONS);

        let predictions = vec![Prediction {
            file: "a.rs".to_owned(),
            risk_score: 0.82,
        }];
        let ranked = sort_descending(predictions, &reason_map);
        assert_eq!(ranked[0].reasons, vec!["High churn", "Unstable file"]);
    }
}
