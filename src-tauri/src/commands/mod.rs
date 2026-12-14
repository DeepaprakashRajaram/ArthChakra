use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::etl::csv_parser::{ingest_csv_file_with_resources, IngestSummary};
use crate::etl::json_parser::ingest_json_file;
use crate::etl::pdf_ocr::ingest_scanned_pdf_with_resources;
use crate::etl::pdf_vector::{count_pdf_extractable_chars, ingest_vector_pdf};
use crate::etl::reconcile::{apply_ocr_correction, reconcile_case, OcrCorrectionPatch};
use crate::export::{export_bnss_bsa_bundle, ExportBundleSummary};
use crate::graph::{run_chronological_flow, FlowAnalysisResult};
use crate::ml::scorer::{score_case_accounts_with_resources, set_io_disposition, MuleScoreRecord};
use crate::models::{
    BankAccountRecord, CaseRecord, EvidenceFileRecord, PgSettlementRecord, TransactionRecord,
    UtrLinkageEdge,
};
use crate::storage::Storage;

const MAX_INGEST_BYTES: u64 = 256 * 1024 * 1024;

pub struct AppState {
    pub storage: Mutex<Storage>,
    pub resource_dir: Option<PathBuf>,
    pub session: crate::auth::SessionState,
}

fn canonicalize_target_dir(target: &Path) -> Result<PathBuf, String> {
    if target.exists() {
        return fs::canonicalize(target).map_err(|e| e.to_string());
    }
    let mut missing_parts = Vec::new();
    let mut cur = target;
    while !cur.exists() {
        let name = cur
            .file_name()
            .ok_or_else(|| "invalid export path".to_string())?;
        missing_parts.push(name.to_os_string());
        cur = cur
            .parent()
            .ok_or_else(|| "invalid export parent path".to_string())?;
    }
    let mut base = fs::canonicalize(cur).map_err(|e| e.to_string())?;
    for part in missing_parts.into_iter().rev() {
        base.push(part);
    }
    Ok(base)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrQaRow {
    pub transaction: TransactionRecord,
    pub crop_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedLedgerData {
    pub accounts: Vec<BankAccountRecord>,
    pub transactions: Vec<TransactionRecord>,
    pub utr_linkages: Vec<UtrLinkageEdge>,
    pub pg_settlements: Vec<PgSettlementRecord>,
}

/// Every data command calls this first. Returns the signed-in officer's username, which is the
/// only identity ever written to the audit chain (the UI cannot supply one).
fn require_session(state: &State<'_, AppState>) -> Result<String, String> {
    let who = state.session.touch().ok_or_else(|| crate::auth::SESSION_REQUIRED.to_string())?;
    if who.must_change_password {
        return Err("PASSWORD_CHANGE_REQUIRED".to_string());
    }
    Ok(who.username)
}

fn require_admin(state: &State<'_, AppState>) -> Result<crate::auth::SessionInfo, String> {
    let who = state.session.touch().ok_or_else(|| crate::auth::SESSION_REQUIRED.to_string())?;
    if who.must_change_password {
        return Err("PASSWORD_CHANGE_REQUIRED".to_string());
    }
    if who.role != crate::auth::ROLE_ADMIN {
        return Err("Administrator access is required.".to_string());
    }
    Ok(who)
}

#[tauri::command]
pub fn auth_status(state: State<'_, AppState>) -> Result<crate::auth::AuthStatus, String> {
    let store = lock_store(&state)?;
    let initialized = crate::auth::officer_count(store.conn()).map_err(|e| e.to_string())? > 0;
    Ok(crate::auth::AuthStatus {
        initialized,
        session: state.session.peek(),
        idle_timeout_secs: crate::auth::IDLE_TIMEOUT.as_secs(),
    })
}

#[tauri::command]
pub fn auth_setup(
    state: State<'_, AppState>,
    username: String,
    display_name: String,
    password: String,
) -> Result<crate::auth::SessionInfo, String> {
    let mut store = lock_store(&state)?;
    let info = crate::auth::create_first_officer(store.conn_mut(), &username, &display_name, &password)
        .map_err(|e| e.to_string())?;
    state.session.start(info.clone());
    Ok(info)
}

#[tauri::command]
pub fn auth_login(
    state: State<'_, AppState>,
    username: String,
    password: String,
) -> Result<crate::auth::SessionInfo, String> {
    let store = lock_store(&state)?;
    let info = crate::auth::verify_login(store.conn(), &username, &password, chrono::Utc::now().timestamp())
        .map_err(|e| e.to_string())?;
    state.session.start(info.clone());
    Ok(info)
}

#[tauri::command]
pub fn auth_list_officers(state: State<'_, AppState>) -> Result<Vec<crate::auth::OfficerRecord>, String> {
    require_admin(&state)?;
    let store = lock_store(&state)?;
    crate::auth::list_officers(store.conn(), chrono::Utc::now().timestamp()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn auth_create_officer(
    state: State<'_, AppState>,
    username: String,
    display_name: String,
    role: String,
    temp_password: String,
) -> Result<(), String> {
    let admin = require_admin(&state)?;
    let store = lock_store(&state)?;
    crate::auth::create_officer(store.conn(), &admin.username, &username, &display_name, &role, &temp_password)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn auth_set_officer_active(state: State<'_, AppState>, officer_id: String, active: bool) -> Result<(), String> {
    let admin = require_admin(&state)?;
    let store = lock_store(&state)?;
    crate::auth::set_active(store.conn(), &admin, &officer_id, active).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn auth_set_officer_role(state: State<'_, AppState>, officer_id: String, role: String) -> Result<(), String> {
    let admin = require_admin(&state)?;
    let store = lock_store(&state)?;
    crate::auth::set_role(store.conn(), &admin, &officer_id, &role).map_err(|e| e.to_string())?;
    // Keep the live session's role in step if an admin edited their own.
    if officer_id == admin.officer_id {
        state.session.replace(crate::auth::SessionInfo { role, ..admin });
    }
    Ok(())
}

#[tauri::command]
pub fn auth_reset_password(state: State<'_, AppState>, officer_id: String, temp_password: String) -> Result<(), String> {
    let admin = require_admin(&state)?;
    let store = lock_store(&state)?;
    crate::auth::reset_password(store.conn(), &admin, &officer_id, &temp_password).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn auth_unlock_officer(state: State<'_, AppState>, officer_id: String) -> Result<(), String> {
    let admin = require_admin(&state)?;
    let store = lock_store(&state)?;
    crate::auth::unlock_officer(store.conn(), &admin, &officer_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn auth_change_password(
    state: State<'_, AppState>,
    current_password: String,
    new_password: String,
) -> Result<crate::auth::SessionInfo, String> {
    // Allowed while a password change is pending; that is the point of this command.
    let who = state.session.touch().ok_or_else(|| crate::auth::SESSION_REQUIRED.to_string())?;
    let store = lock_store(&state)?;
    let updated = crate::auth::change_password(
        store.conn(),
        &who,
        &current_password,
        &new_password,
        chrono::Utc::now().timestamp(),
    )
    .map_err(|e| e.to_string())?;
    state.session.replace(updated.clone());
    Ok(updated)
}

#[tauri::command]
pub fn auth_logout(state: State<'_, AppState>) {
    state.session.end();
}

fn lock_store<'a>(state: &'a State<'_, AppState>) -> Result<std::sync::MutexGuard<'a, Storage>, String> {
    state.storage.lock().map_err(|_| "storage lock poisoned".to_string())
}

#[tauri::command]
pub fn create_case(
    state: State<'_, AppState>,
    ncrp_ack_no: Option<String>,
    fir_number: Option<String>,
    police_station: String,
    investigating_officer: String,
    notes: Option<String>,
) -> Result<CaseRecord, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;
    store
        .create_case(
            ncrp_ack_no.as_deref(),
            fir_number.as_deref(),
            &police_station,
            &investigating_officer,
            notes.as_deref(),
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_cases(state: State<'_, AppState>) -> Result<Vec<CaseRecord>, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;
    store.list_cases().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ingest_evidence_paths(
    state: State<'_, AppState>,
    case_id: String,
    file_paths: Vec<String>,
    password: Option<String>,
) -> Result<Vec<IngestSummary>, String> {
    let officer_id = require_session(&state)?;
    let store = lock_store(&state)?;
    let res_dir = state.resource_dir.as_deref();
    let mut summaries = Vec::with_capacity(file_paths.len());
    for fp in file_paths {
        let p = PathBuf::from(&fp);
        let meta = fs::metadata(&p).map_err(|e| format!("cannot stat {fp}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("not a regular file: {fp}"));
        }
        if meta.len() > MAX_INGEST_BYTES {
            return Err(format!("file exceeds 256 MiB limit: {fp}"));
        }
        let mut header_buf = [0u8; 64];
        let n = fs::File::open(&p)
            .and_then(|mut f| f.read(&mut header_buf))
            .map_err(|e| e.to_string())?;
        let magic = &header_buf[..n];

        let sum = if magic.starts_with(b"%PDF-") {
            let (chars, _) = count_pdf_extractable_chars(&p, password.as_deref())
                .map_err(|e| e.to_string())?;
            if chars >= 80 {
                ingest_vector_pdf(&store, &case_id, &p, password.as_deref(), &officer_id)
            } else {
                ingest_scanned_pdf_with_resources(
                    &store,
                    &case_id,
                    &p,
                    password.as_deref(),
                    &officer_id,
                    res_dir,
                )
            }
        } else {
            let trimmed = String::from_utf8_lossy(magic).trim_start().to_string();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                ingest_json_file(&store, &case_id, &p, None, &officer_id)
            } else {
                ingest_csv_file_with_resources(&store, &case_id, &p, None, &officer_id, res_dir)
            }
        }
        .map_err(|e| e.to_string())?;
        summaries.push(sum);
    }
    reconcile_case(&store, &case_id).map_err(|e| e.to_string())?;
    Ok(summaries)
}

#[tauri::command]
pub fn list_evidence_files(
    state: State<'_, AppState>,
    case_id: String,
) -> Result<Vec<EvidenceFileRecord>, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;
    store.list_evidence_files(&case_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_ocr_qa_queue(state: State<'_, AppState>, case_id: String) -> Result<Vec<OcrQaRow>, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;
    let mut stmt = store
        .conn()
        .prepare(
            "SELECT txn_id, case_id, evidence_file_id, page_no, row_index, bbox_json, account_id,
                    direction, amount_paise, balance_after_paise, txn_ts_min_us, txn_ts_max_us,
                    ts_precision, channel, utr_rrn, counterparty_acct, counterparty_ifsc,
                    counterparty_vpa, raw_narration, ocr_confidence, balance_verified, io_verified
             FROM transactions
             WHERE case_id = ?1 AND (ocr_confidence < 0.88 OR balance_verified = 0 OR bbox_json IS NOT NULL)
             ORDER BY row_index ASC",
        )
        .map_err(|e| e.to_string())?;

    let txns: Vec<TransactionRecord> = stmt
        .query_map(params![case_id], |r| {
            Ok(TransactionRecord {
                txn_id: r.get(0)?,
                case_id: r.get(1)?,
                evidence_file_id: r.get(2)?,
                page_no: r.get(3)?,
                row_index: r.get(4)?,
                bbox_json: r.get(5)?,
                account_id: r.get(6)?,
                direction: r.get(7)?,
                amount_paise: r.get(8)?,
                balance_after_paise: r.get(9)?,
                txn_ts_min_us: r.get(10)?,
                txn_ts_max_us: r.get(11)?,
                ts_precision: r.get(12)?,
                channel: r.get(13)?,
                utr_rrn: r.get(14)?,
                counterparty_acct: r.get(15)?,
                counterparty_ifsc: r.get(16)?,
                counterparty_vpa: r.get(17)?,
                raw_narration: r.get(18)?,
                ocr_confidence: r.get(19)?,
                balance_verified: r.get(20)?,
                io_verified: r.get(21)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    let canon_crops_dir = fs::canonicalize(store.ocr_crops_dir()).map_err(|e| e.to_string())?;
    let rows = txns
        .into_iter()
        .map(|t| {
            let crop_data_url = t
                .bbox_json
                .as_deref()
                .and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok())
                .and_then(|v| v.get("crop_path").and_then(|p| p.as_str()).map(str::to_string))
                .and_then(|cp| fs::canonicalize(cp).ok())
                .filter(|canon_cp| canon_cp.starts_with(&canon_crops_dir))
                .and_then(|canon_cp| fs::read(canon_cp).ok())
                .map(|bytes| format!("data:image/png;base64,{}", B64.encode(bytes)));
            OcrQaRow {
                transaction: t,
                crop_data_url,
            }
        })
        .collect();
    Ok(rows)
}

#[tauri::command]
pub fn submit_ocr_correction(
    state: State<'_, AppState>,
    case_id: String,
    patch: OcrCorrectionPatch,
) -> Result<(), String> {
    let officer_id = require_session(&state)?;
    let store = lock_store(&state)?;
    apply_ocr_correction(&store, &case_id, &officer_id, &patch).map_err(|e| e.to_string())?;
    reconcile_case(&store, &case_id).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_unified_ledger(
    state: State<'_, AppState>,
    case_id: String,
) -> Result<UnifiedLedgerData, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;
    let accounts = store
        .conn()
        .prepare(
            "SELECT account_id, case_id, account_number_norm, ifsc_code, bank_name, bank_tier, account_type, holder_name, account_open_date, COALESCE(role_tag, 'UNCLASSIFIED')
             FROM bank_accounts
             WHERE case_id = ?1
                OR account_id IN (SELECT DISTINCT account_id FROM transactions WHERE case_id = ?1)
                OR account_id IN (SELECT DISTINCT source_account_id FROM utr_linkages WHERE case_id = ?1)
                OR account_id IN (SELECT DISTINCT target_account_id FROM utr_linkages WHERE case_id = ?1)",
        )
        .map_err(|e| e.to_string())?
        .query_map(params![case_id], |r| {
            Ok(BankAccountRecord {
                account_id: r.get(0)?,
                case_id: r.get(1)?,
                account_number_norm: r.get(2)?,
                ifsc_code: r.get(3)?,
                bank_name: r.get(4)?,
                bank_tier: r.get(5)?,
                account_type: r.get(6)?,
                holder_name: r.get(7)?,
                account_open_date: r.get(8)?,
                role_tag: r.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    let transactions = store
        .conn()
        .prepare("SELECT txn_id, case_id, evidence_file_id, page_no, row_index, bbox_json, account_id, direction, amount_paise, balance_after_paise, txn_ts_min_us, txn_ts_max_us, ts_precision, channel, utr_rrn, counterparty_acct, counterparty_ifsc, counterparty_vpa, raw_narration, ocr_confidence, balance_verified, io_verified FROM transactions WHERE case_id = ?1 ORDER BY txn_ts_min_us ASC")
        .map_err(|e| e.to_string())?
        .query_map(params![case_id], |r| {
            Ok(TransactionRecord {
                txn_id: r.get(0)?,
                case_id: r.get(1)?,
                evidence_file_id: r.get(2)?,
                page_no: r.get(3)?,
                row_index: r.get(4)?,
                bbox_json: r.get(5)?,
                account_id: r.get(6)?,
                direction: r.get(7)?,
                amount_paise: r.get(8)?,
                balance_after_paise: r.get(9)?,
                txn_ts_min_us: r.get(10)?,
                txn_ts_max_us: r.get(11)?,
                ts_precision: r.get(12)?,
                channel: r.get(13)?,
                utr_rrn: r.get(14)?,
                counterparty_acct: r.get(15)?,
                counterparty_ifsc: r.get(16)?,
                counterparty_vpa: r.get(17)?,
                raw_narration: r.get(18)?,
                ocr_confidence: r.get(19)?,
                balance_verified: r.get(20)?,
                io_verified: r.get(21)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    let utr_linkages = crate::graph::load_case_edges(&store, &case_id).map_err(|e| e.to_string())?;

    let pg_settlements = store
        .conn()
        .prepare("SELECT pg_record_id, case_id, evidence_file_id, row_index, pg_provider, record_kind, payment_id, order_id, settlement_id, acquirer_rrn, settlement_utr, gross_amount_paise, fee_paise, gst_tax_paise, net_amount_paise, event_ts_us, merchant_or_bene_id FROM pg_settlements WHERE case_id = ?1")
        .map_err(|e| e.to_string())?
        .query_map(params![case_id], |r| {
            Ok(PgSettlementRecord {
                pg_record_id: r.get(0)?,
                case_id: r.get(1)?,
                evidence_file_id: r.get(2)?,
                row_index: r.get(3)?,
                pg_provider: r.get(4)?,
                record_kind: r.get(5)?,
                payment_id: r.get(6)?,
                order_id: r.get(7)?,
                settlement_id: r.get(8)?,
                acquirer_rrn: r.get(9)?,
                settlement_utr: r.get(10)?,
                gross_amount_paise: r.get(11)?,
                fee_paise: r.get(12)?,
                gst_tax_paise: r.get(13)?,
                net_amount_paise: r.get(14)?,
                event_ts_us: r.get(15)?,
                merchant_or_bene_id: r.get(16)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    Ok(UnifiedLedgerData {
        accounts,
        transactions,
        utr_linkages,
        pg_settlements,
    })
}

#[tauri::command]
pub fn run_flow_analysis(
    state: State<'_, AppState>,
    case_id: String,
    source_accounts: Vec<String>,
    target_accounts: Vec<String>,
    mode: String,
    max_hops: usize,
) -> Result<FlowAnalysisResult, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;
    run_chronological_flow(&store, &case_id, &source_accounts, &target_accounts, &mode, max_hops)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn run_mule_scoring(
    state: State<'_, AppState>,
    case_id: String,
    seed_accounts: Vec<String>,
) -> Result<Vec<MuleScoreRecord>, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;
    score_case_accounts_with_resources(
        &store,
        &case_id,
        &seed_accounts,
        state.resource_dir.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_mule_disposition(
    state: State<'_, AppState>,
    case_id: String,
    account_id: String,
    disposition: String,
) -> Result<(), String> {
    let officer_id = require_session(&state)?;
    let store = lock_store(&state)?;
    set_io_disposition(&store, &case_id, &account_id, &disposition, &officer_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_statutory_bundle(
    state: State<'_, AppState>,
    case_id: String,
    output_dir: String,
) -> Result<ExportBundleSummary, String> {
    let officer_id = require_session(&state)?;
    let store = lock_store(&state)?;
    let target = PathBuf::from(&output_dir);
    let canon_target = canonicalize_target_dir(&target)?;
    let canon_ws = fs::canonicalize(store.workspace_dir()).map_err(|e| e.to_string())?;
    if canon_target.starts_with(&canon_ws) {
        return Err("export directory cannot be inside the forensic case workspace".to_string());
    }
    export_bnss_bsa_bundle(&store, &case_id, &canon_target, &officer_id)
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct CaseAnalysisState {
    pub flow_result: Option<FlowAnalysisResult>,
    pub mule_scores: Vec<MuleScoreRecord>,
}

#[tauri::command]
pub fn get_case_analysis(
    state: State<'_, AppState>,
    case_id: String,
) -> Result<CaseAnalysisState, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;

    let flow_result = store
        .conn()
        .prepare(
            "SELECT analysis_id, attribution_mode, total_tainted_paise, attributed_flows_json, detected_cycles_json, rejected_decoys_json
             FROM flow_analyses WHERE case_id = ?1 ORDER BY executed_at_utc DESC LIMIT 1",
        )
        .map_err(|e| e.to_string())?
        .query_row(params![case_id], |r| {
            let flows_s: String = r.get(3)?;
            let cycles_s: String = r.get(4)?;
            let decoys_s: String = r.get(5)?;
            Ok(FlowAnalysisResult {
                analysis_id: r.get(0)?,
                attribution_mode: r.get(1)?,
                total_tainted_paise: r.get(2)?,
                edge_flows: serde_json::from_str(&flows_s).unwrap_or_default(),
                detected_cycles: serde_json::from_str(&cycles_s).unwrap_or_default(),
                rejected_decoys: serde_json::from_str(&decoys_s).unwrap_or_default(),
            })
        })
        .ok();

    let mule_scores = store
        .conn()
        .prepare(
            "SELECT score_id, account_id, model_version, eif_anomaly_score, gnn_structural_score, fused_risk_score, features_json, reason_codes_json, io_disposition
             FROM mule_scores WHERE case_id = ?1 ORDER BY fused_risk_score DESC",
        )
        .map_err(|e| e.to_string())?
        .query_map(params![case_id], |r| {
            let feat_s: String = r.get(6)?;
            let rc_s: String = r.get(7)?;
            let features: crate::ml::features::MuleFeatureVector =
                serde_json::from_str(&feat_s).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            let reason_codes: Vec<String> = serde_json::from_str(&rc_s).unwrap_or_default();
            Ok(MuleScoreRecord {
                score_id: r.get(0)?,
                account_id: r.get(1)?,
                model_version: r.get(2)?,
                eif_anomaly_score: r.get(3)?,
                gnn_structural_score: r.get(4)?,
                fused_risk_score: r.get(5)?,
                features,
                reason_codes,
                io_disposition: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    Ok(CaseAnalysisState {
        flow_result,
        mule_scores,
    })
}

#[tauri::command]
pub fn verify_case_audit_chain(state: State<'_, AppState>, case_id: String) -> Result<usize, String> {
    require_session(&state)?;
    let store = lock_store(&state)?;
    store.verify_audit_chain(&case_id).map_err(|e| e.to_string())
}
