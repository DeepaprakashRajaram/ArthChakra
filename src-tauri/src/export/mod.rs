pub mod bnss;
pub mod bsa;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::etl::paise::format_paise_inr;
use crate::models::{ArthError, Result};
use crate::storage::vault::sha256_file_hex;
use crate::storage::Storage;

fn csv_safe(s: &str) -> String {
    if let Some(first) = s.chars().next() {
        if matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r') {
            return format!("'{s}");
        }
    }
    s.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportBundleSummary {
    pub export_dir: String,
    pub notice_count: usize,
    pub approved_accounts_count: usize,
    pub bsa_manifest_sha256: String,
    pub files_written: Vec<String>,
}

struct ApprovedTarget {
    account_id: String,
    account_number_norm: String,
    ifsc_code: String,
    bank_name: String,
    holder_name: String,
    fused_risk_score: f64,
    reason_codes_json: String,
}

pub fn export_bnss_bsa_bundle(
    storage: &Storage,
    case_id: &str,
    output_dir: &Path,
    officer_id: &str,
) -> Result<ExportBundleSummary> {
    fs::create_dir_all(output_dir)?;
    let case = storage.get_case(case_id)?;

    // Strictly enforce HITL gate: ONLY io_disposition = 'APPROVED_FREEZE'
    let mut stmt = storage.conn().prepare(
        "SELECT b.account_id, b.account_number_norm, COALESCE(b.ifsc_code, 'UNKNOWN'),
                b.bank_name, COALESCE(b.holder_name, 'Unknown'), m.fused_risk_score, m.reason_codes_json
         FROM mule_scores m
         JOIN bank_accounts b ON m.account_id = b.account_id
         WHERE m.case_id = ?1 AND m.io_disposition = 'APPROVED_FREEZE'
         ORDER BY b.bank_name, m.fused_risk_score DESC",
    )?;
    let targets: Vec<ApprovedTarget> = stmt
        .query_map(params![case_id], |r| {
            Ok(ApprovedTarget {
                account_id: r.get(0)?,
                account_number_norm: r.get(1)?,
                ifsc_code: r.get(2)?,
                bank_name: r.get(3)?,
                holder_name: r.get(4)?,
                fused_risk_score: r.get(5)?,
                reason_codes_json: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    if targets.is_empty() {
        return Err(ArthError::Validation(
            "no APPROVED_FREEZE accounts to export; IO disposition required".into(),
        ));
    }

    let mut by_bank: BTreeMap<String, Vec<&ApprovedTarget>> = BTreeMap::new();
    for t in &targets {
        by_bank.entry(t.bank_name.clone()).or_default().push(t);
    }

    let mut files_written = Vec::new();
    let mut notice_count = 0usize;
    let mut slug_counts: HashMap<String, usize> = HashMap::new();
    let now = Utc::now().to_rfc3339();

    for (bank_name, list) in &by_bank {
        let base_slug: String = bank_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
            .collect();
        let seen = slug_counts.entry(base_slug.clone()).or_insert(0);
        *seen += 1;
        let slug = if *seen == 1 {
            base_slug
        } else {
            format!("{base_slug}_{seen}")
        };
        let csv_path = output_dir.join(format!("bnss_94_106_freeze_{slug}.csv"));
        let docx_path = output_dir.join(format!("bnss_94_106_notice_{slug}.docx"));

        let mut wtr = csv::Writer::from_path(&csv_path)?;
        wtr.write_record([
            "Account_ID",
            "Account_Number",
            "IFSC",
            "Holder_Name",
            "Disputed_Inflow_INR",
            "Recommended_Action",
            "Risk_Score",
            "Reason_Codes",
        ])?;

        let mut notice_paras = vec![
            format!("To: The Nodal Officer, {bank_name}"),
            format!(
                "Subject: Notice under Section 94 & Section 106 BNSS, 2023 — FIR: {} / NCRP: {}",
                case.fir_number.as_deref().unwrap_or("PENDING"),
                case.ncrp_ack_no.as_deref().unwrap_or("PENDING")
            ),
            format!(
                "Police Station: {} | Investigating Officer: {}",
                case.police_station, case.investigating_officer
            ),
            "Pursuant to Sections 94 & 106 of the Bharatiya Nagarik Suraksha Sanhita (BNSS), 2023, you are hereby directed to freeze/place lien on the following suspected money-mule accounts and furnish certified KYC/AOF, IP/device logs, and complete transaction statements under Section 2A BBEA & Section 63 BSA, 2023:".to_string(),
        ];

        let mut acct_json_items = Vec::new();
        for t in list {
            let inflow_paise: i64 = storage.conn().query_row(
                "SELECT COALESCE(SUM(transfer_amount_paise), 0) FROM utr_linkages WHERE case_id = ?1 AND target_account_id = ?2",
                params![case_id, t.account_id],
                |r| r.get(0),
            )?;
            let inflow_inr = format_paise_inr(inflow_paise);
            let action = if t.fused_risk_score >= 0.80 {
                "DEBIT_FREEZE"
            } else {
                "LIEN_DISPUTED_AMOUNT"
            };
            wtr.write_record([
                &csv_safe(&t.account_id),
                &csv_safe(&t.account_number_norm),
                &csv_safe(&t.ifsc_code),
                &csv_safe(&t.holder_name),
                &csv_safe(&inflow_inr),
                &csv_safe(action),
                &csv_safe(&format!("{:.3}", t.fused_risk_score)),
                &csv_safe(&t.reason_codes_json),
            ])?;
            notice_paras.push(format!(
                "- Acct: {} (IFSC: {}) | Holder: {} | Disputed Inflow: INR {} | Action: {} | Score: {:.2}",
                t.account_number_norm, t.ifsc_code, t.holder_name, inflow_inr, action, t.fused_risk_score
            ));
            acct_json_items.push(serde_json::json!({
                "account_id": t.account_id,
                "account_number": t.account_number_norm,
                "ifsc": t.ifsc_code,
                "disputed_paise": inflow_paise,
                "action": action,
            }));
        }
        wtr.flush()?;

        bnss::write_docx_letter(
            &docx_path,
            "STATUTORY NOTICE U/S 94 & 106 BNSS, 2023",
            &notice_paras,
        )?;
        let (export_sha, _) = sha256_file_hex(&csv_path)?;

        let notice_id = Uuid::now_v7().to_string();
        storage.conn().execute(
            "INSERT INTO bnss_freeze_notices (
                notice_id, case_id, target_bank_name, target_accounts_json, statutory_basis,
                export_sha256, export_dir_path, generated_by, generated_at_utc
             ) VALUES (?1, ?2, ?3, ?4, 'SEC_94_AND_106_BNSS_2023', ?5, ?6, ?7, ?8)",
            params![
                notice_id,
                case_id,
                bank_name,
                serde_json::to_string(&acct_json_items)?,
                export_sha,
                output_dir.to_string_lossy(),
                officer_id,
                now,
            ],
        )?;

        files_written.push(csv_path.to_string_lossy().to_string());
        files_written.push(docx_path.to_string_lossy().to_string());
        notice_count += 1;
    }

    let bsa_path = output_dir.join("section_63_bsa_manifest.json");
    let bsa_sha = bsa::write_bsa_manifest(storage, case_id, &bsa_path)?;
    files_written.push(bsa_path.to_string_lossy().to_string());

    let audit_payload = serde_json::json!({
        "export_dir": output_dir.to_string_lossy(),
        "approved_accounts_count": targets.len(),
        "notice_count": notice_count,
        "bsa_manifest_sha256": bsa_sha,
    })
    .to_string();
    storage.append_audit_log(
        case_id,
        officer_id,
        "FREEZE_EXPORT",
        Some("bnss_freeze_notices"),
        None,
        &audit_payload,
    )?;

    Ok(ExportBundleSummary {
        export_dir: output_dir.to_string_lossy().to_string(),
        notice_count,
        approved_accounts_count: targets.len(),
        bsa_manifest_sha256: bsa_sha,
        files_written,
    })
}

#[cfg(test)]
mod tests;
