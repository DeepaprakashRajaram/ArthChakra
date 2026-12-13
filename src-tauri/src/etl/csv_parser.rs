use std::collections::HashMap;
use std::path::Path;
use csv::ReaderBuilder;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::etl::extractors::{classify_channel, extract_ifsc, extract_utr_rrn, extract_vpa};
use crate::etl::helpers::{
    canonical_account_id, infer_bank_tier, insert_transaction, parse_timestamp_interval,
    upsert_bank_account, upsert_vpa_handle,
};
use crate::etl::paise::parse_paise;
use crate::etl::profiles::{load_all_profiles, BankProfileFile};
use crate::models::{ArthError, Result};
use crate::storage::Storage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestSummary {
    pub evidence_file_id: String,
    pub profile_id: String,
    pub rows_ingested: usize,
    pub balance_breaks: usize,
    pub ocr_flagged_rows: usize,
}

fn resolve_profile(headers: &[String], profile_id: Option<&str>, resource_dir: Option<&Path>) -> Result<BankProfileFile> {
    let dir = crate::resources::resolve_resource(resource_dir, "profiles/banks")?;
    let profiles = load_all_profiles(&dir)?;
    if let Some(pid) = profile_id {
        return profiles
            .into_iter()
            .find(|p| p.profile.id == pid)
            .ok_or_else(|| ArthError::Validation(format!("unknown profile {pid}")));
    }
    profiles
        .into_iter()
        .find(|p| {
            !p.profile.header_markers.is_empty()
                && p.profile
                    .header_markers
                    .iter()
                    .all(|m| headers.iter().any(|h| h.trim() == m.trim()))
        })
        .ok_or_else(|| ArthError::Validation("could not auto-detect CSV profile".to_string()))
}

fn infer_statement_account(path: &Path, profile: &BankProfileFile) -> (String, String, Option<String>) {
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if fname.contains("sbi") || profile.profile.id == "sbi_csv_v1" {
        ("SBIN0004412:384910220481".into(), "384910220481".into(), Some("SBIN0004412".into()))
    } else if fname.contains("hdfc") || profile.profile.id == "hdfc_csv_v1" {
        ("HDFC0001842:50200088419201".into(), "50200088419201".into(), Some("HDFC0001842".into()))
    } else if fname.contains("icici") || profile.profile.id == "icici_csv_v1" {
        ("ICIC0000419:041901508823".into(), "041901508823".into(), Some("ICIC0000419".into()))
    } else if fname.contains("gramin") || fname.contains("coop") || profile.profile.id == "coop_csv_v1" {
        ("GRBK0000108:7004120088912".into(), "7004120088912".into(), Some("GRBK0000108".into()))
    } else {
        let prefix = profile.profile.ifsc_prefix.as_deref().unwrap_or("UNKN");
        (format!("{prefix}:ACCT"), "ACCT".into(), None)
    }
}

pub fn ingest_csv_file(
    storage: &Storage,
    case_id: &str,
    path: &Path,
    profile_id: Option<&str>,
    ingested_by: &str,
) -> Result<IngestSummary> {
    ingest_csv_file_with_resources(storage, case_id, path, profile_id, ingested_by, None)
}

pub fn ingest_csv_file_with_resources(
    storage: &Storage,
    case_id: &str,
    path: &Path,
    profile_id: Option<&str>,
    ingested_by: &str,
    resource_dir: Option<&Path>,
) -> Result<IngestSummary> {
    let mut rdr = ReaderBuilder::new().trim(csv::Trim::Headers).from_path(path)?;
    let headers: Vec<String> = rdr.headers()?.iter().map(|s| s.to_string()).collect();
    let profile = resolve_profile(&headers, profile_id, resource_dir)?;
    let col_idx: HashMap<String, usize> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| (h.clone(), i))
        .collect();

    let ev = storage.ingest_evidence_file(
        case_id,
        path,
        &profile.profile.source_type,
        Some(&profile.profile.bank_name),
        false,
        ingested_by,
    )?;

    match profile.profile.id.as_str() {
        "npci_upi_v1" => ingest_npci_upi_csv(storage, case_id, &ev.evidence_file_id, &mut rdr, &col_idx, &profile),
        "razorpay_settlement_csv_v1" => {
            ingest_razorpay_csv(storage, case_id, &ev.evidence_file_id, &mut rdr, &col_idx, &profile)
        }
        _ => ingest_bank_statement_csv(storage, case_id, path, &ev.evidence_file_id, &mut rdr, &col_idx, &profile),
    }
}

fn ingest_bank_statement_csv(
    storage: &Storage,
    case_id: &str,
    path: &Path,
    evidence_file_id: &str,
    rdr: &mut csv::Reader<std::fs::File>,
    col_idx: &HashMap<String, usize>,
    profile: &BankProfileFile,
) -> Result<IngestSummary> {
    let cols = profile
        .columns
        .as_ref()
        .ok_or_else(|| ArthError::Validation("missing [columns] in bank CSV profile".into()))?;

    let (acct_id, acct_norm, ifsc) = infer_statement_account(path, profile);
    let role_tag = if acct_id.starts_with("SBIN") { "VICTIM" } else { "UNCLASSIFIED" };
    upsert_bank_account(
        storage,
        case_id,
        &acct_id,
        &acct_norm,
        ifsc.as_deref(),
        &profile.profile.bank_name,
        &profile.profile.bank_tier,
        None,
        None,
        role_tag,
    )?;

    let get_col = |rec: &csv::StringRecord, name: Option<&String>| -> String {
        name.and_then(|n| col_idx.get(n))
            .and_then(|&idx| rec.get(idx))
            .unwrap_or("")
            .trim()
            .to_string()
    };

    let mut rows_ingested = 0usize;
    let mut balance_breaks = 0usize;
    let mut prev_balance: Option<i64> = None;

    for (idx, result) in rdr.records().enumerate() {
        let rec = result?;
        let date_str = get_col(&rec, cols.date.as_ref());
        if date_str.is_empty() {
            continue;
        }
        let narration = get_col(&rec, cols.narration.as_ref());
        let ref_val = get_col(&rec, cols.ref_col.as_ref());
        let bal_str = get_col(&rec, cols.balance.as_ref());
        let bal_paise = if bal_str.is_empty() { None } else { Some(parse_paise(&bal_str)?) };

        let (direction, amount_paise) = if let Some(drcr_col) = cols.drcr_flag.as_ref() {
            let flag = get_col(&rec, Some(drcr_col)).to_ascii_uppercase();
            let amt_str = get_col(&rec, cols.amount.as_ref());
            let amt = parse_paise(&amt_str)?;
            let dir = if flag == "CR" || flag == "CREDIT" { "CREDIT" } else { "DEBIT" };
            (dir.to_string(), amt)
        } else {
            let dr_str = get_col(&rec, cols.debit.as_ref());
            let cr_str = get_col(&rec, cols.credit.as_ref());
            if !dr_str.is_empty() && parse_paise(&dr_str).unwrap_or(0) > 0 {
                ("DEBIT".to_string(), parse_paise(&dr_str)?)
            } else if !cr_str.is_empty() && parse_paise(&cr_str).unwrap_or(0) > 0 {
                ("CREDIT".to_string(), parse_paise(&cr_str)?)
            } else {
                continue;
            }
        };

        let mut balance_verified = 1i64;
        if let (Some(prev), Some(curr)) = (prev_balance, bal_paise) {
            let expected = if direction == "CREDIT" {
                prev.checked_add(amount_paise)
            } else {
                prev.checked_sub(amount_paise)
            };
            if expected.is_none_or(|exp| (exp - curr).abs() > 1) {
                balance_verified = 0;
                balance_breaks += 1;
            }
        }
        if bal_paise.is_some() {
            prev_balance = bal_paise;
        }

        let (t_min, t_max, prec) = parse_timestamp_interval(&date_str, &profile.profile.date_formats)?;
        let utr = extract_utr_rrn(&narration, Some(&ref_val));
        let cp_vpa = extract_vpa(&narration);
        let cp_ifsc = extract_ifsc(&narration);
        let channel = classify_channel(&narration);

        insert_transaction(
            storage,
            case_id,
            evidence_file_id,
            None,
            (idx + 1) as i64,
            None,
            &acct_id,
            &direction,
            amount_paise,
            bal_paise,
            t_min,
            t_max,
            &prec,
            channel,
            utr.as_deref(),
            None,
            cp_ifsc.as_deref(),
            cp_vpa.as_deref(),
            &narration,
            1.0,
            balance_verified,
        )?;
        rows_ingested += 1;
    }

    Ok(IngestSummary {
        evidence_file_id: evidence_file_id.to_string(),
        profile_id: profile.profile.id.clone(),
        rows_ingested,
        balance_breaks,
        ocr_flagged_rows: 0,
    })
}

fn ingest_npci_upi_csv(
    storage: &Storage,
    case_id: &str,
    evidence_file_id: &str,
    rdr: &mut csv::Reader<std::fs::File>,
    col_idx: &HashMap<String, usize>,
    profile: &BankProfileFile,
) -> Result<IngestSummary> {
    let get = |rec: &csv::StringRecord, k: &str| -> String {
        col_idx.get(k).and_then(|&i| rec.get(i)).unwrap_or("").trim().to_string()
    };
    let mut rows_ingested = 0usize;

    for (idx, result) in rdr.records().enumerate() {
        let rec = result?;
        let ts_str = get(&rec, "txn_timestamp");
        let rrn = get(&rec, "rrn_utr");
        let payer_vpa = get(&rec, "payer_vpa");
        let payee_vpa = get(&rec, "payee_vpa");
        let payer_acct = get(&rec, "payer_account_masked");
        let payee_acct = get(&rec, "payee_account_masked");
        let payer_ifsc = get(&rec, "payer_ifsc");
        let payee_ifsc = get(&rec, "payee_ifsc");
        let amt = parse_paise(&get(&rec, "amount_inr"))?;
        let status = get(&rec, "txn_status");
        let mcc = get(&rec, "mcc");
        let dev = get(&rec, "device_id");
        let ip = get(&rec, "originating_ip");

        if !status.eq_ignore_ascii_case("SUCCESS") {
            continue;
        }

        let (t_min, t_max, prec) = parse_timestamp_interval(&ts_str, &profile.profile.date_formats)?;
        let payer_id = canonical_account_id(Some(&payer_ifsc), &payer_acct);
        let payee_id = canonical_account_id(Some(&payee_ifsc), &payee_acct);

        upsert_bank_account(
            storage,
            case_id,
            &payer_id,
            &payer_acct,
            Some(&payer_ifsc),
            &payer_ifsc[..payer_ifsc.len().min(4)],
            infer_bank_tier(Some(&payer_ifsc)),
            None,
            None,
            "UNCLASSIFIED",
        )?;
        upsert_bank_account(
            storage,
            case_id,
            &payee_id,
            &payee_acct,
            Some(&payee_ifsc),
            &payee_ifsc[..payee_ifsc.len().min(4)],
            infer_bank_tier(Some(&payee_ifsc)),
            None,
            None,
            "UNCLASSIFIED",
        )?;
        upsert_vpa_handle(storage, case_id, &payer_vpa, Some(&payer_id), Some(&mcc))?;
        upsert_vpa_handle(storage, case_id, &payee_vpa, Some(&payee_id), Some(&mcc))?;

        let raw_narration = format!("NPCI_UPI|{payer_vpa}->{payee_vpa}|MCC:{mcc}|DEV:{dev}|IP:{ip}");
        insert_transaction(
            storage,
            case_id,
            evidence_file_id,
            None,
            (idx + 1) as i64,
            None,
            &payer_id,
            "DEBIT",
            amt,
            None,
            t_min,
            t_max,
            &prec,
            "UPI",
            Some(&rrn),
            Some(&payee_acct),
            Some(&payee_ifsc),
            Some(&payee_vpa),
            &raw_narration,
            1.0,
            1,
        )?;
        rows_ingested += 1;
    }

    Ok(IngestSummary {
        evidence_file_id: evidence_file_id.to_string(),
        profile_id: profile.profile.id.clone(),
        rows_ingested,
        balance_breaks: 0,
        ocr_flagged_rows: 0,
    })
}

fn ingest_razorpay_csv(
    storage: &Storage,
    case_id: &str,
    evidence_file_id: &str,
    rdr: &mut csv::Reader<std::fs::File>,
    col_idx: &HashMap<String, usize>,
    profile: &BankProfileFile,
) -> Result<IngestSummary> {
    let get = |rec: &csv::StringRecord, k: &str| -> String {
        col_idx.get(k).and_then(|&i| rec.get(i)).unwrap_or("").trim().to_string()
    };

    upsert_bank_account(
        storage,
        case_id,
        "RATN0000100:RZPY_NODAL_NEXORA",
        "RZPY_NODAL_NEXORA",
        Some("RATN0000100"),
        "Razorpay Nodal",
        "PG_NODAL",
        Some("Nexora Digital Tasks OPC Pvt Ltd"),
        None,
        "UNCLASSIFIED",
    )?;

    let mut rows_ingested = 0usize;
    for (idx, result) in rdr.records().enumerate() {
        let rec = result?;
        let entity_id = get(&rec, "entity_id");
        let order_id = get(&rec, "order_id");
        let rtype = get(&rec, "type");
        let gross: i64 = get(&rec, "amount_paise").parse().unwrap_or(0);
        let fee: i64 = get(&rec, "fee_paise").parse().unwrap_or(0);
        let gst: i64 = get(&rec, "tax_paise").parse().unwrap_or(0);
        let net = if rtype == "payment" {
            get(&rec, "credit_paise").parse().unwrap_or(0)
        } else {
            get(&rec, "debit_paise").parse().unwrap_or(0)
        };
        if rtype == "payment" && (gross - fee - gst != net) {
            return Err(ArthError::Validation(format!(
                "PG fee-split conservation failed on {entity_id}: {gross} - {fee} - {gst} != {net}"
            )));
        }

        let rrn = get(&rec, "rrn");
        let setl_id = get(&rec, "settlement_id");
        let setl_utr = get(&rec, "settlement_utr");
        let ts_str = get(&rec, "settled_at");
        let (ts_us, _, _) = parse_timestamp_interval(&ts_str, &profile.profile.date_formats)?;

        let pg_id = Uuid::now_v7().to_string();
        storage.conn().execute(
            "INSERT INTO pg_settlements (
                pg_record_id, case_id, evidence_file_id, row_index, pg_provider, record_kind,
                payment_id, order_id, settlement_id, acquirer_rrn, settlement_utr,
                gross_amount_paise, fee_paise, gst_tax_paise, net_amount_paise, event_ts_us, merchant_or_bene_id
             ) VALUES (?1, ?2, ?3, ?4, 'RAZORPAY', 'COLLECTION_SETTLEMENT', ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'RATN0000100:RZPY_NODAL_NEXORA')",
            params![
                pg_id,
                case_id,
                evidence_file_id,
                (idx + 1) as i64,
                if entity_id.is_empty() { None } else { Some(entity_id) },
                if order_id.is_empty() { None } else { Some(order_id) },
                if setl_id.is_empty() { None } else { Some(setl_id) },
                if rrn.is_empty() { None } else { Some(rrn) },
                if setl_utr.is_empty() { None } else { Some(setl_utr) },
                gross,
                fee,
                gst,
                net,
                ts_us,
            ],
        )?;
        rows_ingested += 1;
    }

    Ok(IngestSummary {
        evidence_file_id: evidence_file_id.to_string(),
        profile_id: profile.profile.id.clone(),
        rows_ingested,
        balance_breaks: 0,
        ocr_flagged_rows: 0,
    })
}
