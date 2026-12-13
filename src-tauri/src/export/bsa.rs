use std::fs;
use std::path::Path;
use crate::models::Result;
use crate::storage::vault::sha256_file_hex;
use crate::storage::Storage;

pub fn write_bsa_manifest(storage: &Storage, case_id: &str, out_path: &Path) -> Result<String> {
    let case = storage.get_case(case_id)?;
    let files = storage.list_evidence_files(case_id)?;
    let audit_count = storage.verify_audit_chain(case_id)?;

    let manifest = serde_json::json!({
        "statutory_basis": "Section 63 Bharatiya Sakshya Adhiniyam (BSA), 2023 (Part A & Part B Hash Certificate)",
        "case": case,
        "audit_log_verified_entries": audit_count,
        "evidence_files": files,
    });
    fs::write(out_path, serde_json::to_string_pretty(&manifest)?)?;
    let (sha, _) = sha256_file_hex(out_path)?;
    Ok(sha)
}
