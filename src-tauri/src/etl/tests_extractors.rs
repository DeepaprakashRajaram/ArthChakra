use std::path::Path;
use super::extractors::{classify_channel, extract_ifsc, extract_utr_rrn, extract_vpa};
use super::paise::{format_paise_inr, parse_paise};
use super::profiles::load_all_profiles;

#[test]
fn test_parse_paise_indian_comma_grouping_and_formatting() {
    assert_eq!(parse_paise("1,97,640.00").unwrap(), 19_764_000);
    assert_eq!(parse_paise("₹ 3,50,000.00").unwrap(), 35_000_000);
    assert_eq!(parse_paise("-₹100.00").unwrap(), -10_000);
    assert_eq!(parse_paise("450.5").unwrap(), 45_050);
    assert_eq!(parse_paise("0.01").unwrap(), 1);
    assert!(parse_paise("12.345").is_err());
    assert!(parse_paise("").is_err());
    assert_eq!(format_paise_inr(32_000_000), "320000.00");
}

#[test]
fn test_extract_utr_rrn_stan_and_neft() {
    // Legacy YDDDSSSSSSSS
    assert_eq!(
        extract_utr_rrn("TO TRANSFER-UPI/DR/629510151201/ARVIND", None).as_deref(),
        Some("629510151201")
    );
    // Expanded 12-digit STAN (non-Julian day 999)
    assert_eq!(
        extract_utr_rrn("UPI/CR/999912345678/MERCHANT", None).as_deref(),
        Some("999912345678")
    );
    // 16-22 char NEFT/RTGS UTR
    assert_eq!(
        extract_utr_rrn("NEFT CR-HDFC0000240-RAZORPAY-HDFCR520261022004812", None).as_deref(),
        Some("HDFCR520261022004812")
    );
    // IMPS 16-char ref
    assert_eq!(
        extract_utr_rrn("IMPS-POOJA-ICIC0000419-HDFC629510211001", None).as_deref(),
        Some("HDFC629510211001")
    );
    assert_eq!(
        extract_vpa("UPI-ROHAN VERMA-rohan.verma92@oksbi-SBIN0004412").as_deref(),
        Some("rohan.verma92@oksbi")
    );
    assert_eq!(
        extract_ifsc("NEFT CR-HDFC0000240-RAZORPAY").as_deref(),
        Some("HDFC0000240")
    );
    assert_eq!(classify_channel("TO TRANSFER-UPI/DR/629510151201"), "UPI");
    assert_eq!(classify_channel("NEFT CR-HDFC0000240"), "NEFT");
    assert_eq!(classify_channel("IMPS/DR/DEEPAK"), "IMPS");
}

#[test]
fn test_load_all_10_toml_profiles() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../profiles/banks");
    let profiles = load_all_profiles(&dir).unwrap();
    assert_eq!(profiles.len(), 10);
    let ids: Vec<&str> = profiles.iter().map(|p| p.profile.id.as_str()).collect();
    for expected in [
        "sbi_csv_v1",
        "hdfc_csv_v1",
        "icici_csv_v1",
        "coop_csv_v1",
        "axis_vector_pdf_v1",
        "coop_scanned_ocr_pdf_v1",
        "npci_upi_v1",
        "ncrp_1930_json_v1",
        "razorpay_settlement_csv_v1",
        "cashfree_payout_json_v1",
    ] {
        assert!(ids.contains(&expected), "missing profile {expected}");
    }
}
