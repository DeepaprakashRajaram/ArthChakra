pub mod attribution;
pub mod cycles;
pub mod dinic;
pub mod teg;

use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::models::{Result, UtrLinkageEdge};
use crate::storage::Storage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChronoCycle {
    pub cycle_id: String,
    pub node_sequence: Vec<String>,
    pub edge_ids: Vec<String>,
    pub bottleneck_paise: i64,
    pub duration_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectedDecoy {
    pub decoy_id: String,
    pub node_sequence: Vec<String>,
    pub edge_ids: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeFlowAttribution {
    pub edge_id: String,
    pub source_account_id: String,
    pub target_account_id: String,
    pub attributed_paise: i64,
    pub effective_ts_min_us: i64,
    pub ambiguous_same_day: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowAnalysisResult {
    pub analysis_id: String,
    pub attribution_mode: String,
    pub total_tainted_paise: i64,
    pub edge_flows: Vec<EdgeFlowAttribution>,
    pub detected_cycles: Vec<ChronoCycle>,
    pub rejected_decoys: Vec<RejectedDecoy>,
}

pub fn analyze_edges_in_memory(
    edges: &[UtrLinkageEdge],
    source_accounts: &[String],
    target_accounts: &[String],
    mode: &str,
    max_hops: usize,
) -> FlowAnalysisResult {
    let (total_tainted_paise, edge_flows) = match mode {
        "FIFO" | "PRO_RATA" => {
            attribution::simulate_fifo_or_prorata(edges, source_accounts, target_accounts, mode)
        }
        _ => teg::solve_teg_max_flow(edges, source_accounts, target_accounts),
    };
    let min_window_ts = edges
        .iter()
        .filter(|e| source_accounts.contains(&e.source_account_id))
        .map(|e| e.effective_ts_min_us)
        .min();
    let (detected_cycles, rejected_decoys) =
        cycles::detect_temporal_cycles_and_decoys(edges, max_hops, min_window_ts);

    FlowAnalysisResult {
        analysis_id: Uuid::now_v7().to_string(),
        attribution_mode: mode.to_string(),
        total_tainted_paise,
        edge_flows,
        detected_cycles,
        rejected_decoys,
    }
}

pub fn load_case_edges(storage: &Storage, case_id: &str) -> Result<Vec<UtrLinkageEdge>> {
    let mut stmt = storage.conn().prepare(
        "SELECT edge_id, case_id, source_account_id, target_account_id, debit_txn_id, credit_txn_id,
                pg_record_id, utr_rrn, transfer_amount_paise, effective_ts_min_us, effective_ts_max_us,
                linkage_confidence, linkage_method
         FROM utr_linkages WHERE case_id = ?1 ORDER BY effective_ts_min_us ASC",
    )?;
    let edges = stmt
        .query_map(params![case_id], |r| {
            Ok(UtrLinkageEdge {
                edge_id: r.get(0)?,
                case_id: r.get(1)?,
                source_account_id: r.get(2)?,
                target_account_id: r.get(3)?,
                debit_txn_id: r.get(4)?,
                credit_txn_id: r.get(5)?,
                pg_record_id: r.get(6)?,
                utr_rrn: r.get(7)?,
                transfer_amount_paise: r.get(8)?,
                effective_ts_min_us: r.get(9)?,
                effective_ts_max_us: r.get(10)?,
                linkage_confidence: r.get(11)?,
                linkage_method: r.get(12)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(edges)
}

pub fn run_chronological_flow(
    storage: &Storage,
    case_id: &str,
    source_accounts: &[String],
    target_accounts: &[String],
    mode: &str,
    max_hops: usize,
) -> Result<FlowAnalysisResult> {
    let edges = load_case_edges(storage, case_id)?;
    let res = analyze_edges_in_memory(&edges, source_accounts, target_accounts, mode, max_hops);

    let executed_at = Utc::now().to_rfc3339();
    storage.conn().execute(
        "INSERT INTO flow_analyses (
            analysis_id, case_id, source_account_ids, attribution_mode, max_hops,
            total_tainted_paise, attributed_flows_json, detected_cycles_json, rejected_decoys_json, executed_at_utc
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            res.analysis_id,
            case_id,
            serde_json::to_string(source_accounts)?,
            res.attribution_mode,
            max_hops as i64,
            res.total_tainted_paise,
            serde_json::to_string(&res.edge_flows)?,
            serde_json::to_string(&res.detected_cycles)?,
            serde_json::to_string(&res.rejected_decoys)?,
            executed_at,
        ],
    )?;

    Ok(res)
}

#[cfg(test)]
mod tests;
