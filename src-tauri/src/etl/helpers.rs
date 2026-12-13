use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeZone};
use rusqlite::params;
use uuid::Uuid;
use crate::models::{ArthError, Result};
use crate::storage::Storage;

pub fn ist_offset() -> FixedOffset {
    FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap()
}

/// Parses a date string against candidate formats into `(ts_min_us, ts_max_us, precision)`.
/// For `DATE_ONLY`, returns `[00:00:00.000000 IST, 23:59:59.999999 IST]` in UTC microseconds.
pub fn parse_timestamp_interval(raw: &str, formats: &[String]) -> Result<(i64, i64, String)> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        let us = dt.timestamp_micros();
        return Ok((us, us, "SECOND".to_string()));
    }
    let ist = ist_offset();
    for fmt in formats {
        if let Ok(dt) = DateTime::parse_from_str(trimmed, fmt) {
            let us = dt.timestamp_micros();
            return Ok((us, us, "SECOND".to_string()));
        }
        if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            if let Some(dt) = ist.from_local_datetime(&ndt).single() {
                let us = dt.timestamp_micros();
                return Ok((us, us, "SECOND".to_string()));
            }
        }
        if let Ok(nd) = NaiveDate::parse_from_str(trimmed, fmt) {
            let start = nd.and_hms_micro_opt(0, 0, 0, 0).unwrap();
            let end = nd.and_hms_micro_opt(23, 59, 59, 999_999).unwrap();
            let t_min = ist.from_local_datetime(&start).single().unwrap().timestamp_micros();
            let t_max = ist.from_local_datetime(&end).single().unwrap().timestamp_micros();
            return Ok((t_min, t_max, "DATE_ONLY".to_string()));
        }
    }
    Err(ArthError::Parse(format!("unrecognized date/timestamp: {trimmed}")))
}

#[allow(clippy::too_many_arguments)]
pub fn upsert_bank_account(
    storage: &Storage,
    case_id: &str,
    account_id: &str,
    account_number_norm: &str,
    ifsc_code: Option<&str>,
    bank_name: &str,
    bank_tier: &str,
    holder_name: Option<&str>,
    account_open_date: Option<&str>,
    role_tag: &str,
) -> Result<()> {
    storage.conn().execute(
        "INSERT INTO bank_accounts (
            account_id, case_id, account_number_norm, ifsc_code, bank_name, bank_tier,
            account_type, holder_name, account_open_date, role_tag
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'SAVINGS', ?7, ?8, ?9)
         ON CONFLICT(account_id) DO UPDATE SET
            ifsc_code = COALESCE(bank_accounts.ifsc_code, excluded.ifsc_code),
            holder_name = COALESCE(bank_accounts.holder_name, excluded.holder_name),
            account_open_date = COALESCE(bank_accounts.account_open_date, excluded.account_open_date),
            role_tag = CASE WHEN bank_accounts.role_tag = 'UNCLASSIFIED' THEN excluded.role_tag ELSE bank_accounts.role_tag END",
        params![
            account_id,
            case_id,
            account_number_norm,
            ifsc_code,
            bank_name,
            bank_tier,
            holder_name,
            account_open_date,
            role_tag
        ],
    )?;
    Ok(())
}

pub fn upsert_vpa_handle(
    storage: &Storage,
    case_id: &str,
    vpa: &str,
    linked_account_id: Option<&str>,
    mcc: Option<&str>,
) -> Result<()> {
    let psp = vpa
        .split_once('@')
        .map(|(_, d)| format!("@{d}"))
        .unwrap_or_else(|| "@unknown".to_string());
    let vpa_id = Uuid::now_v7().to_string();
    storage.conn().execute(
        "INSERT INTO vpa_handles (vpa_id, case_id, vpa_address, psp_handle, linked_account_id, mcc, confidence)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1.0)
         ON CONFLICT(case_id, vpa_address) DO UPDATE SET
            linked_account_id = COALESCE(excluded.linked_account_id, vpa_handles.linked_account_id),
            mcc = COALESCE(excluded.mcc, vpa_handles.mcc)",
        params![vpa_id, case_id, vpa.to_lowercase(), psp, linked_account_id, mcc],
    )?;
    Ok(())
}

pub fn infer_bank_tier(ifsc: Option<&str>) -> &'static str {
    let Some(code) = ifsc else { return "UNKNOWN" };
    let p = &code[..code.len().min(4)].to_ascii_uppercase();
    match p.as_str() {
        "SBIN" | "PUNB" | "BARB" | "CNRB" | "UBIN" | "BKID" | "CBIN" | "IOBA" | "MAHB" => "PSU",
        "HDFC" | "ICIC" | "UTIB" | "KKBK" | "INDB" | "YESB" | "IDFB" | "FEDL" => "PRIVATE",
        "GRBK" | "SHBK" | "APGB" | "KGBX" | "SRCB" | "SVCB" => "COOP_RRB",
        "PYTM" | "AIRP" | "JIOP" | "IPOS" => "PAYMENT_BANK",
        "RATN" | "CASH" => "PG_NODAL",
        _ => "UNKNOWN",
    }
}

pub fn canonical_account_id(ifsc: Option<&str>, acct_or_vpa: &str) -> String {
    let clean_acct = acct_or_vpa.trim();
    match ifsc.map(str::trim).filter(|s| !s.is_empty()) {
        Some(i) => format!("{i}:{clean_acct}"),
        None => format!("UNKNOWN:{clean_acct}"),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn insert_transaction(
    storage: &Storage,
    case_id: &str,
    evidence_file_id: &str,
    page_no: Option<i64>,
    row_index: i64,
    bbox_json: Option<&str>,
    account_id: &str,
    direction: &str,
    amount_paise: i64,
    balance_after_paise: Option<i64>,
    txn_ts_min_us: i64,
    txn_ts_max_us: i64,
    ts_precision: &str,
    channel: &str,
    utr_rrn: Option<&str>,
    counterparty_acct: Option<&str>,
    counterparty_ifsc: Option<&str>,
    counterparty_vpa: Option<&str>,
    raw_narration: &str,
    ocr_confidence: f64,
    balance_verified: i64,
) -> Result<String> {
    let txn_id = Uuid::now_v7().to_string();
    storage.conn().execute(
        "INSERT INTO transactions (
            txn_id, case_id, evidence_file_id, page_no, row_index, bbox_json,
            account_id, direction, amount_paise, balance_after_paise,
            txn_ts_min_us, txn_ts_max_us, ts_precision, channel, utr_rrn,
            counterparty_acct, counterparty_ifsc, counterparty_vpa, raw_narration,
            ocr_confidence, balance_verified, io_verified
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, 0)",
        params![
            txn_id,
            case_id,
            evidence_file_id,
            page_no,
            row_index,
            bbox_json,
            account_id,
            direction,
            amount_paise,
            balance_after_paise,
            txn_ts_min_us,
            txn_ts_max_us,
            ts_precision,
            channel,
            utr_rrn,
            counterparty_acct,
            counterparty_ifsc,
            counterparty_vpa,
            raw_narration,
            ocr_confidence,
            balance_verified,
        ],
    )?;
    Ok(txn_id)
}
