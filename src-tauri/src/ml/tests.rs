use std::collections::HashMap;
use std::path::Path;
use chrono::DateTime;
use serde::Deserialize;
use crate::ml::features::MuleFeatureVector;
use crate::ml::scorer::{score_edges_in_memory, score_features_pair};
use crate::models::UtrLinkageEdge;

#[derive(Deserialize)]
struct GtRoot {
    scenarios: GtScenarios,
}

#[derive(Deserialize)]
struct GtScenarios {
    scenario_b: GtScenarioB,
}

#[derive(Deserialize)]
struct GtScenarioB {
    target_mule_node: String,
    account_opened_date: String,
    edges: Vec<GtEdge>,
}

#[derive(Deserialize)]
struct GtEdge {
    edge_id: String,
    source: String,
    target: String,
    amount_inr: f64,
    timestamp: String,
    utr_rrn: String,
}

#[test]
fn test_inductive_scoring_and_monotonicity_invariant() {
    let slow = MuleFeatureVector {
        rdr_5m: 0.05,
        rdr_15m: 0.10,
        rdr_60m: 0.15,
        tvb_1h: 1.0,
        account_age_days: 365.0,
        dormancy_gap_days: 1.0,
        pass_through_symmetry: 0.30,
        fan_in_entropy: 0.2,
        fan_out_entropy: 0.5,
        inter_arrival_cv: 1.5,
        round_amount_ratio: 0.1,
        night_activity_ratio: 0.0,
        coop_rrb_exit_ratio: 0.0,
        utr_velocity_hops: 4.0,
    };
    let fast_mule = MuleFeatureVector {
        rdr_5m: 0.96,
        rdr_15m: 0.97,
        rdr_60m: 0.98,
        tvb_1h: 6.0,
        account_age_days: 10.0,
        dormancy_gap_days: 0.0,
        pass_through_symmetry: 0.98,
        fan_in_entropy: 0.95,
        fan_out_entropy: 0.45,
        inter_arrival_cv: 0.2,
        round_amount_ratio: 0.8,
        night_activity_ratio: 0.1,
        coop_rrb_exit_ratio: 0.5,
        utr_velocity_hops: 1.0,
    };
    let (eif1, gnn1, fused1, _) = score_features_pair(&slow, &slow, None).unwrap();
    let (eif2, gnn2, fused2, reasons) = score_features_pair(&fast_mule, &slow, None).unwrap();

    assert!(eif1.is_finite() && gnn1.is_finite() && fused1.is_finite());
    assert!(eif2.is_finite() && gnn2.is_finite() && fused2.is_finite());
    assert!(
        fused2 >= fused1,
        "monotonicity violated: fast_mule {fused2} < slow {fused1}"
    );
    assert!(!reasons.is_empty());
}

#[test]
fn test_scenario_b_burst_triggers_high_risk_mule_score() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/ground_truth_scenarios.json");
    let root: GtRoot = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let sb = root.scenarios.scenario_b;
    let edges: Vec<UtrLinkageEdge> = sb
        .edges
        .into_iter()
        .map(|e| {
            let ts = DateTime::parse_from_rfc3339(&e.timestamp)
                .unwrap()
                .timestamp_micros();
            UtrLinkageEdge {
                edge_id: e.edge_id,
                case_id: "sb".into(),
                source_account_id: e.source,
                target_account_id: e.target,
                debit_txn_id: None,
                credit_txn_id: None,
                pg_record_id: None,
                utr_rrn: Some(e.utr_rrn),
                transfer_amount_paise: (e.amount_inr * 100.0).round() as i64,
                effective_ts_min_us: ts,
                effective_ts_max_us: ts,
                linkage_confidence: 1.0,
                linkage_method: "EXACT_UTR".into(),
            }
        })
        .collect();

    let mut open_dates = HashMap::new();
    open_dates.insert(sb.target_mule_node.clone(), sb.account_opened_date);
    let seeds = vec!["VICTIM_B1_ANITA".to_string()];
    let scores = score_edges_in_memory(&edges, &open_dates, &seeds).unwrap();
    let target = scores
        .iter()
        .find(|s| s.account_id == sb.target_mule_node)
        .unwrap();

    assert!(target.features.rdr_5m > 0.90, "expected rdr_5m > 0.90, got {}", target.features.rdr_5m);
    assert!((target.features.account_age_days - 10.0).abs() <= 1.0);
    assert!(target.fused_risk_score >= 0.70, "expected high risk score >= 0.70, got {}", target.fused_risk_score);
}

#[derive(Deserialize)]
struct GoldenVector {
    x56: Vec<f32>,
    node_feats: Vec<f32>,
    nbr_feats: Vec<Vec<f32>>,
    edge_feats: Vec<Vec<f32>>,
    nbr_mask: Vec<f32>,
    eif_score: f64,
    lgbm_prob: f64,
    gatv2_prob: f64,
    calibrated_prob: f64,
}

#[test]
fn test_python_to_rust_100_golden_parity() {
    use crate::ml::eif::score_eif_standardized;
    use crate::ml::gnn_onnx::{score_edge_gatv2_onnx, score_lgbm_onnx_56};
    use crate::ml::scorer::calibrate_scores;

    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../models/golden_parity_vectors.json");
    let vectors: Vec<GoldenVector> =
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    assert_eq!(vectors.len(), 100, "expected 100 golden parity vectors");

    for (idx, v) in vectors.iter().enumerate() {
        let arr56: [f32; 56] = v.x56.clone().try_into().expect("x56 len 56");
        let nf: [f32; 14] = v.node_feats.clone().try_into().expect("nf len 14");
        let mut nbf = [[0.0f32; 14]; 32];
        for (i, row) in v.nbr_feats.iter().enumerate().take(32) {
            nbf[i] = row.clone().try_into().expect("nbr row len 14");
        }
        let mut ef = [[0.0f32; 4]; 32];
        for (i, row) in v.edge_feats.iter().enumerate().take(32) {
            ef[i] = row.clone().try_into().expect("edge row len 4");
        }
        let nm: [f32; 32] = v.nbr_mask.clone().try_into().expect("nm len 32");

        let r_eif = score_eif_standardized(&nf, None).unwrap();
        let r_lgbm = score_lgbm_onnx_56(&arr56, None).unwrap();
        let r_gat = score_edge_gatv2_onnx(&nf, &nbf, &ef, &nm, None).unwrap();
        let r_cal = calibrate_scores(r_eif, r_lgbm, r_gat, None).unwrap();

        assert!(
            (r_eif - v.eif_score).abs() <= 1e-5,
            "vector {idx} EIF parity mismatch: rust={r_eif} py={}",
            v.eif_score
        );
        assert!(
            (r_lgbm - v.lgbm_prob).abs() <= 1e-5,
            "vector {idx} LGBM parity mismatch: rust={r_lgbm} py={}",
            v.lgbm_prob
        );
        assert!(
            (r_gat - v.gatv2_prob).abs() <= 1e-5,
            "vector {idx} GATv2 parity mismatch: rust={r_gat} py={}",
            v.gatv2_prob
        );
        assert!(
            (r_cal - v.calibrated_prob).abs() <= 1e-5,
            "vector {idx} Calibrator parity mismatch: rust={r_cal} py={}",
            v.calibrated_prob
        );
    }
}
