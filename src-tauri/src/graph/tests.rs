use std::path::Path;
use chrono::DateTime;
use serde::Deserialize;
use super::*;
use crate::models::UtrLinkageEdge;

#[derive(Deserialize)]
struct GtRoot {
    scenarios: GtScenarios,
}

#[derive(Deserialize)]
struct GtScenarios {
    scenario_a: GtScenarioA,
}

#[derive(Deserialize)]
struct GtScenarioA {
    victim_node: String,
    aggregator_node: String,
    expected_net_chronological_max_flow_inr: f64,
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

fn load_scenario_a_edges() -> (String, String, i64, Vec<UtrLinkageEdge>) {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/ground_truth_scenarios.json");
    let raw = std::fs::read_to_string(p).unwrap();
    let root: GtRoot = serde_json::from_str(&raw).unwrap();
    let sa = root.scenarios.scenario_a;
    let expected_paise = (sa.expected_net_chronological_max_flow_inr * 100.0).round() as i64;
    let edges = sa
        .edges
        .into_iter()
        .map(|e| {
            let ts = DateTime::parse_from_rfc3339(&e.timestamp)
                .unwrap()
                .timestamp_micros();
            UtrLinkageEdge {
                edge_id: e.edge_id,
                case_id: "test".into(),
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
    (sa.victim_node, sa.aggregator_node, expected_paise, edges)
}

#[test]
fn test_worked_counterexample_rejects_backward_in_time_flow() {
    // 09:00 M1->M2 100k, 10:00 V->M1 100k, 11:00 M2->V 100k => Flow V->M2 must be 0, cycle rejected!
    let t0 = 1_700_000_000_000_000i64;
    let h = 3_600_000_000i64;
    let edges = vec![
        UtrLinkageEdge {
            edge_id: "E1".into(),
            case_id: "c".into(),
            source_account_id: "M1".into(),
            target_account_id: "M2".into(),
            debit_txn_id: None,
            credit_txn_id: None,
            pg_record_id: None,
            utr_rrn: None,
            transfer_amount_paise: 10_000_000,
            effective_ts_min_us: t0,
            effective_ts_max_us: t0,
            linkage_confidence: 1.0,
            linkage_method: "EXACT_UTR".into(),
        },
        UtrLinkageEdge {
            edge_id: "E2".into(),
            case_id: "c".into(),
            source_account_id: "V".into(),
            target_account_id: "M1".into(),
            debit_txn_id: None,
            credit_txn_id: None,
            pg_record_id: None,
            utr_rrn: None,
            transfer_amount_paise: 10_000_000,
            effective_ts_min_us: t0 + h,
            effective_ts_max_us: t0 + h,
            linkage_confidence: 1.0,
            linkage_method: "EXACT_UTR".into(),
        },
        UtrLinkageEdge {
            edge_id: "E3".into(),
            case_id: "c".into(),
            source_account_id: "M2".into(),
            target_account_id: "V".into(),
            debit_txn_id: None,
            credit_txn_id: None,
            pg_record_id: None,
            utr_rrn: None,
            transfer_amount_paise: 10_000_000,
            effective_ts_min_us: t0 + 2 * h,
            effective_ts_max_us: t0 + 2 * h,
            linkage_confidence: 1.0,
            linkage_method: "EXACT_UTR".into(),
        },
    ];
    let res = analyze_edges_in_memory(&edges, &["V".into()], &["M2".into()], "CHRONO_MAX_FLOW", 6);
    assert_eq!(res.total_tainted_paise, 0);
    assert!(res.detected_cycles.is_empty());
    assert!(!res.rejected_decoys.is_empty());
}

#[test]
fn test_scenario_a_max_flow_cycles_and_decoys() {
    let (victim, agg, expected_paise, edges) = load_scenario_a_edges();
    let res = analyze_edges_in_memory(&edges, &[victim], &[agg], "CHRONO_MAX_FLOW", 6);
    assert_eq!(res.total_tainted_paise, expected_paise); // 32,000,000 paise = 320,000.00 INR
    assert!(res.detected_cycles.len() >= 2);
    assert!(res.detected_cycles.iter().any(|c| c.edge_ids.contains(&"A_E07".to_string()) && c.edge_ids.contains(&"A_E13".to_string()) && c.edge_ids.contains(&"A_E16".to_string())));
    assert!(res.detected_cycles.iter().any(|c| c.edge_ids.contains(&"A_E06".to_string()) && c.edge_ids.contains(&"A_E10".to_string()) && c.edge_ids.contains(&"A_E12".to_string()) && c.edge_ids.contains(&"A_E17".to_string())));
    assert!(res.rejected_decoys.len() >= 2);
    assert!(res.rejected_decoys.iter().any(|d| d.edge_ids.contains(&"A_DECOY_1".to_string())));
    assert!(res.rejected_decoys.iter().any(|d| d.edge_ids.contains(&"A_DECOY_2".to_string())));
    assert!(!res.detected_cycles.iter().any(|c| c.edge_ids.contains(&"A_DECOY_1".to_string())));
    assert!(!res.detected_cycles.iter().any(|c| c.edge_ids.contains(&"A_DECOY_2".to_string())));
}
