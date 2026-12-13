use rusqlite::params;
use tempfile::tempdir;
use super::*;
use crate::etl::helpers::upsert_bank_account;
use crate::storage::Storage;

#[test]
fn test_hitl_freeze_gate_excludes_unreviewed_and_dismissed() {
    let dir = tempdir().unwrap();
    let store = Storage::open(dir.path()).unwrap();
    let case = store
        .create_case(Some("NCRP-2026-KA-089412"), Some("FIR 0412/2026"), "Cyber PS", "IO Rao", None)
        .unwrap();

    upsert_bank_account(&store, &case.case_id, "HDFC0001842:50200088419201", "50200088419201", Some("HDFC0001842"), "HDFC Bank", "PRIVATE", Some("=cmd|'/C calc'!A0"), None, "MULE_SUSPECT").unwrap();
    upsert_bank_account(&store, &case.case_id, "ICIC0000419:041901508823", "041901508823", Some("ICIC0000419"), "ICICI Bank", "PRIVATE", Some("Pooja"), None, "MULE_SUSPECT").unwrap();
    upsert_bank_account(&store, &case.case_id, "SBIN0001100:TECHCORP", "TECHCORP", Some("SBIN0001100"), "SBI", "PSU", Some("TechCorp"), None, "LEGITIMATE").unwrap();

    for (acct, disp, score) in [
        ("HDFC0001842:50200088419201", "APPROVED_FREEZE", 0.94),
        ("ICIC0000419:041901508823", "UNREVIEWED", 0.91),
        ("SBIN0001100:TECHCORP", "DISMISSED_LEGITIMATE", 0.85),
    ] {
        store.conn().execute(
            "INSERT INTO mule_scores (score_id, case_id, account_id, model_version, eif_anomaly_score, gnn_structural_score, fused_risk_score, features_json, reason_codes_json, io_disposition, scored_at_utc)
             VALUES (?1, ?2, ?3, 'v1', ?4, ?4, ?4, '{}', '[\"Rapid Drawdown\"]', ?5, '2026-10-25T10:00:00Z')",
            params![uuid::Uuid::now_v7().to_string(), case.case_id, acct, score, disp],
        ).unwrap();
    }

    let out_dir = dir.path().join("exports");
    let sum = export_bnss_bsa_bundle(&store, &case.case_id, &out_dir, "IO Rao").unwrap();
    assert_eq!(sum.approved_accounts_count, 1);
    assert_eq!(sum.notice_count, 1);

    let csv_files: Vec<_> = sum.files_written.iter().filter(|f| f.ends_with(".csv")).collect();
    assert_eq!(csv_files.len(), 1);
    let csv_body = std::fs::read_to_string(csv_files[0]).unwrap();
    assert!(csv_body.contains("50200088419201"));
    assert!(csv_body.contains("'=cmd|'/C calc'!A0"));
    assert!(!csv_body.contains("041901508823"));
    assert!(!csv_body.contains("TECHCORP"));
}

#[test]
fn test_empty_approved_freeze_rejects_export() {
    let dir = tempdir().unwrap();
    let store = Storage::open(dir.path()).unwrap();
    let case = store
        .create_case(Some("NCRP-2"), None, "Cyber PS", "IO Rao", None)
        .unwrap();
    let out_dir = dir.path().join("exports");
    let err = export_bnss_bsa_bundle(&store, &case.case_id, &out_dir, "IO Rao").unwrap_err();
    assert!(matches!(err, crate::models::ArthError::Validation(_)));
}
