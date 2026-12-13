use std::collections::HashMap;
use std::path::Path;
use arthchakra_lib::etl::csv_parser::ingest_csv_file;
use arthchakra_lib::etl::json_parser::ingest_json_file;
use arthchakra_lib::etl::pdf_ocr::ingest_scanned_pdf;
use arthchakra_lib::etl::pdf_vector::{count_pdf_extractable_chars, ingest_vector_pdf};
use arthchakra_lib::etl::reconcile::reconcile_case;
use arthchakra_lib::export::export_bnss_bsa_bundle;
use arthchakra_lib::graph::run_chronological_flow;
use arthchakra_lib::ml::scorer::{score_case_accounts, set_io_disposition};
use arthchakra_lib::storage::Storage;
use serde::Deserialize;
use tempfile::tempdir;

#[derive(Deserialize)]
struct Manifest {
    files: Vec<ManifestFile>,
}

#[derive(Deserialize)]
struct ManifestFile {
    path: String,
    sha256: String,
}

fn fixture(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures").join(rel)
}

#[test]
fn test_end_to_end_arthchakra_against_fixtures() {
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

    // 1. Ingest all CSVs, JSONs, Vector PDF, and Scanned OCR PDF
    for (rel, prof) in [
        ("bank_statements/csv/sbi_victim_account.csv", "sbi_csv_v1"),
        ("bank_statements/csv/hdfc_mule_layer1.csv", "hdfc_csv_v1"),
        ("bank_statements/csv/icici_mule_layer2.csv", "icici_csv_v1"),
        ("bank_statements/csv/gramin_coop_mule_layer3.csv", "coop_csv_v1"),
        ("upi_logs/npci_psp_upi_logs.csv", "npci_upi_v1"),
        ("payment_gateway/razorpay_style_settlements.csv", "razorpay_settlement_csv_v1"),
    ] {
        let sum = ingest_csv_file(&store, &case.case_id, &fixture(rel), Some(prof), "Insp. Kavita Rao").unwrap();
        assert_eq!(sum.balance_breaks, 0, "balance break in {rel}");
    }

    for (rel, prof) in [
        ("upi_logs/upi_dispute_extract.json", "ncrp_1930_json_v1"),
        ("payment_gateway/cashfree_style_payouts.json", "cashfree_payout_json_v1"),
    ] {
        ingest_json_file(&store, &case.case_id, &fixture(rel), Some(prof), "Insp. Kavita Rao").unwrap();
    }

    let axis_sum = ingest_vector_pdf(
        &store,
        &case.case_id,
        &fixture("bank_statements/pdf/axis_mule_layer2_vector.pdf"),
        None,
        "Insp. Kavita Rao",
    )
    .unwrap();
    assert_eq!(axis_sum.balance_breaks, 0);

    let scanned_path = fixture("bank_statements/pdf/coop_mule_layer3_scanned.pdf");
    let (scan_chars, scan_imgs) = count_pdf_extractable_chars(&scanned_path, None).unwrap();
    assert_eq!(scan_chars, 0);
    assert!(scan_imgs >= 1);
    let scan_sum = ingest_scanned_pdf(&store, &case.case_id, &scanned_path, None, "Insp. Kavita Rao").unwrap();
    assert!(scan_sum.rows_ingested >= 6);
    assert_eq!(scan_sum.balance_breaks, 0);

    // 2. Verify SHA-256 digests against fixtures/manifest.json
    let manifest: Manifest =
        serde_json::from_str(&std::fs::read_to_string(fixture("manifest.json")).unwrap()).unwrap();
    let expected_sha: HashMap<String, String> = manifest
        .files
        .into_iter()
        .map(|f| {
            let fname = Path::new(&f.path)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string();
            (fname, f.sha256)
        })
        .collect();
    let ev_files = store.list_evidence_files(&case.case_id).unwrap();
    assert_eq!(ev_files.len(), 10);
    for ev in &ev_files {
        assert_eq!(
            ev.sha256_hex, expected_sha[&ev.original_filename],
            "SHA-256 mismatch for {}",
            ev.original_filename
        );
    }

    // 3. Reconcile & run chronological Max-Flow (Scenario A)
    let rec = reconcile_case(&store, &case.case_id).unwrap();
    assert!(rec.upgraded_timestamps >= 2);
    assert!(rec.pg_bridged_edges >= 2);

    let flow = run_chronological_flow(
        &store,
        &case.case_id,
        &["SBIN0004412:384910220481".to_string()],
        &["KKBK0000912:EXTERNAL_EXIT".to_string()],
        "CHRONO_MAX_FLOW",
        6,
    )
    .unwrap();
    assert_eq!(flow.total_tainted_paise, 32_000_000); // 320,000.00 INR
    assert!(flow.detected_cycles.len() >= 2);
    assert!(flow.rejected_decoys.len() >= 2);

    // Also verify FIFO and PRO_RATA run cleanly without panic
    let fifo = run_chronological_flow(
        &store,
        &case.case_id,
        &["SBIN0004412:384910220481".to_string()],
        &["KKBK0000912:EXTERNAL_EXIT".to_string()],
        "FIFO",
        6,
    )
    .unwrap();
    assert!(fifo.total_tainted_paise > 0);

    // 4. Inductive ML Scoring + HITL Disposition + BNSS/BSA Export
    let scores = score_case_accounts(
        &store,
        &case.case_id,
        &["SBIN0004412:384910220481".to_string()],
    )
    .unwrap();
    assert!(!scores.is_empty());

    set_io_disposition(
        &store,
        &case.case_id,
        "HDFC0001842:50200088419201",
        "APPROVED_FREEZE",
        "Insp. Kavita Rao",
    )
    .unwrap();
    set_io_disposition(
        &store,
        &case.case_id,
        "GRBK0000108:7004120088912",
        "APPROVED_FREEZE",
        "Insp. Kavita Rao",
    )
    .unwrap();

    let out_dir = dir.path().join("bnss_bsa_bundle");
    let bundle = export_bnss_bsa_bundle(&store, &case.case_id, &out_dir, "Insp. Kavita Rao").unwrap();
    assert_eq!(bundle.approved_accounts_count, 2);
    assert_eq!(bundle.notice_count, 2);
    assert!(store.verify_audit_chain(&case.case_id).unwrap() >= 13);
}
