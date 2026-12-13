use super::*;
use tempfile::tempdir;

#[test]
fn test_schema_creates_all_11_canonical_tables() {
    let dir = tempdir().unwrap();
    let store = Storage::open(dir.path()).unwrap();
    let mut stmt = store
        .conn()
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap();
    let tables: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();

    for expected in [
        "audit_log",
        "bank_accounts",
        "bnss_freeze_notices",
        "cases",
        "evidence_files",
        "flow_analyses",
        "mule_scores",
        "pg_settlements",
        "transactions",
        "utr_linkages",
        "vpa_handles",
    ] {
        assert!(tables.contains(&expected.to_string()), "missing table {expected}");
    }
}

#[test]
fn test_evidence_vault_sha256_readonly_and_audit_chain() {
    let dir = tempdir().unwrap();
    let store = Storage::open(dir.path()).unwrap();
    let case = store
        .create_case(
            Some("NCRP-2026-KA-089412"),
            Some("FIR 0412/2026"),
            "Cyber Crime PS Bengaluru",
            "Insp. Kavita Rao",
            None,
        )
        .unwrap();

    let sbi_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/bank_statements/csv/sbi_victim_account.csv");
    let ev = store
        .ingest_evidence_file(
            &case.case_id,
            &sbi_path,
            "BANK_CSV",
            Some("SBI"),
            false,
            "Insp. Kavita Rao",
        )
        .unwrap();

    assert_eq!(
        ev.sha256_hex,
        "23a8db832331ae00ed713dfd4df0c59debad9b8d30fed298d58ed0b799f80320"
    );
    assert_eq!(ev.file_size_bytes, 1179);

    let vault_copy = dir.path().join(&ev.vault_rel_path);
    assert!(vault_copy.exists());
    let perms = std::fs::metadata(&vault_copy).unwrap().permissions();
    assert!(perms.readonly(), "vault copy must be read-only");

    // Append second audit entry and verify hash chain
    store
        .append_audit_log(
            &case.case_id,
            "Insp. Kavita Rao",
            "FLOW_RUN",
            Some("flow_analyses"),
            Some("run-1"),
            r#"{"mode":"CHRONO_MAX_FLOW"}"#,
        )
        .unwrap();

    let count = store.verify_audit_chain(&case.case_id).unwrap();
    assert_eq!(count, 2);

    // Tamper with actor_id and verify detection (covers all immutable metadata)
    store
        .conn()
        .execute(
            "UPDATE audit_log SET actor_id = 'Tampered Actor' WHERE audit_id = 1",
            [],
        )
        .unwrap();
    let err = store.verify_audit_chain(&case.case_id).unwrap_err();
    assert!(matches!(err, crate::models::ArthError::AuditChainBroken(_)));
}
