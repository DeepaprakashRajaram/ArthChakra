use std::path::Path;
use tempfile::tempdir;
use crate::etl::csv_parser::ingest_csv_file;
use crate::etl::json_parser::ingest_json_file;
use crate::etl::pdf_ocr::ingest_scanned_pdf;
use crate::etl::pdf_vector::{count_pdf_extractable_chars, ingest_vector_pdf};
use crate::etl::reconcile::reconcile_case;
use crate::storage::Storage;

fn fixture_path(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures").join(rel)
}

#[test]
fn test_ingest_all_bank_csvs_and_balance_continuity() {
    let dir = tempdir().unwrap();
    let store = Storage::open(dir.path()).unwrap();
    let case = store
        .create_case(Some("NCRP-1"), None, "Cyber PS", "IO", None)
        .unwrap();

    for (rel, profile) in [
        ("bank_statements/csv/sbi_victim_account.csv", "sbi_csv_v1"),
        ("bank_statements/csv/hdfc_mule_layer1.csv", "hdfc_csv_v1"),
        ("bank_statements/csv/icici_mule_layer2.csv", "icici_csv_v1"),
        ("bank_statements/csv/gramin_coop_mule_layer3.csv", "coop_csv_v1"),
    ] {
        let sum = ingest_csv_file(&store, &case.case_id, &fixture_path(rel), Some(profile), "IO")
            .unwrap();
        assert!(sum.rows_ingested > 0, "{rel} had 0 rows");
        assert_eq!(sum.balance_breaks, 0, "{rel} had balance breaks");
    }
}

#[test]
fn test_vector_vs_scanned_pdf_classification_and_ingestion() {
    let dir = tempdir().unwrap();
    let store = Storage::open(dir.path()).unwrap();
    let case = store
        .create_case(Some("NCRP-1"), None, "Cyber PS", "IO", None)
        .unwrap();

    let axis_pdf = fixture_path("bank_statements/pdf/axis_mule_layer2_vector.pdf");
    let (axis_chars, _) = count_pdf_extractable_chars(&axis_pdf, None).unwrap();
    assert!(axis_chars >= 80, "expected vector PDF chars >= 80, got {axis_chars}");
    let axis_sum = ingest_vector_pdf(&store, &case.case_id, &axis_pdf, None, "IO").unwrap();
    assert_eq!(axis_sum.rows_ingested, 6);
    assert_eq!(axis_sum.balance_breaks, 0);

    let scanned_pdf = fixture_path("bank_statements/pdf/coop_mule_layer3_scanned.pdf");
    let (scan_chars, scan_imgs) = count_pdf_extractable_chars(&scanned_pdf, None).unwrap();
    assert_eq!(scan_chars, 0, "scanned PDF must have 0 extractable text chars");
    assert!(scan_imgs >= 1, "scanned PDF must have >= 1 embedded image");
    let scan_sum = ingest_scanned_pdf(&store, &case.case_id, &scanned_pdf, None, "IO").unwrap();
    assert!(scan_sum.rows_ingested >= 6);
    assert_eq!(scan_sum.balance_breaks, 0);
}

#[test]
fn test_cross_source_upi_upgrade_and_pg_fee_bridge() {
    let dir = tempdir().unwrap();
    let store = Storage::open(dir.path()).unwrap();
    let case = store
        .create_case(Some("NCRP-2026-KA-089412"), None, "Cyber PS", "IO", None)
        .unwrap();

    ingest_csv_file(
        &store,
        &case.case_id,
        &fixture_path("bank_statements/csv/sbi_victim_account.csv"),
        Some("sbi_csv_v1"),
        "IO",
    )
    .unwrap();
    ingest_csv_file(
        &store,
        &case.case_id,
        &fixture_path("bank_statements/csv/hdfc_mule_layer1.csv"),
        Some("hdfc_csv_v1"),
        "IO",
    )
    .unwrap();
    ingest_csv_file(
        &store,
        &case.case_id,
        &fixture_path("upi_logs/npci_psp_upi_logs.csv"),
        Some("npci_upi_v1"),
        "IO",
    )
    .unwrap();
    ingest_csv_file(
        &store,
        &case.case_id,
        &fixture_path("payment_gateway/razorpay_style_settlements.csv"),
        Some("razorpay_settlement_csv_v1"),
        "IO",
    )
    .unwrap();
    ingest_json_file(
        &store,
        &case.case_id,
        &fixture_path("payment_gateway/cashfree_style_payouts.json"),
        Some("cashfree_payout_json_v1"),
        "IO",
    )
    .unwrap();

    let rec = reconcile_case(&store, &case.case_id).unwrap();
    assert!(rec.upgraded_timestamps >= 2);
    assert!(rec.pg_bridged_edges >= 2);
    assert!(rec.linked_edges >= 2);
}
