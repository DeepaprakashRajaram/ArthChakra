use std::fs;
use std::path::Path;
use rusqlite::params;
use serde::Deserialize;
use uuid::Uuid;
use crate::etl::csv_parser::IngestSummary;
use crate::etl::helpers::{
    canonical_account_id, infer_bank_tier, insert_transaction, parse_timestamp_interval,
    upsert_bank_account, upsert_vpa_handle,
};
use crate::etl::paise::parse_paise;
use crate::models::{ArthError, Result};
use crate::storage::Storage;

#[derive(Debug, Deserialize)]
struct CashfreeRoot {
    merchant_account: String,
    funding_source: CashfreeFunding,
    payouts: Vec<CashfreePayout>,
}

#[derive(Debug, Deserialize)]
struct CashfreeFunding {
    funding_utr: String,
    source_account: String,
    source_ifsc: String,
    funded_amount_inr: serde_json::Value,
    funded_at: String,
}

#[derive(Debug, Deserialize)]
struct CashfreePayout {
    transfer_id: String,
    utr: String,
    bene_account: String,
    bene_ifsc: String,
    bene_name: String,
    amount_inr: serde_json::Value,
    processed_on: String,
}

#[derive(Debug, Deserialize)]
struct NcrpRoot {
    complaints: Vec<NcrpComplaint>,
}

#[derive(Debug, Deserialize)]
struct NcrpComplaint {
    victim_ifsc: String,
    victim_account_masked: String,
    victim_vpa: Option<String>,
    disputed_transactions: Vec<NcrpTxn>,
}

#[derive(Debug, Deserialize)]
struct NcrpTxn {
    rrn_utr: String,
    timestamp: String,
    amount_inr: serde_json::Value,
    payee_ifsc: String,
    payee_vpa: Option<String>,
}

fn json_inr_to_paise(val: &serde_json::Value) -> Result<i64> {
    match val {
        serde_json::Value::String(s) => parse_paise(s),
        serde_json::Value::Number(n) => parse_paise(&n.to_string()),
        _ => Err(ArthError::InvalidAmount(val.to_string())),
    }
}

fn ifsc_bank_prefix(ifsc: &str) -> String {
    ifsc.chars().take(4).collect()
}

pub fn ingest_json_file(
    storage: &Storage,
    case_id: &str,
    path: &Path,
    profile_id: Option<&str>,
    ingested_by: &str,
) -> Result<IngestSummary> {
    let raw = fs::read_to_string(path)?;
    let val: serde_json::Value = serde_json::from_str(&raw)?;

    let detected_profile = if let Some(pid) = profile_id {
        pid
    } else if val.get("payouts").is_some() {
        "cashfree_payout_json_v1"
    } else if val.get("complaints").is_some() {
        "ncrp_1930_json_v1"
    } else {
        return Err(ArthError::Validation("unknown JSON evidence format".into()));
    };

    let source_type = if detected_profile == "cashfree_payout_json_v1" {
        "PG_CASHFREE_JSON"
    } else {
        "UPI_DISPUTE_JSON"
    };

    let ev = storage.ingest_evidence_file(
        case_id,
        path,
        source_type,
        Some(detected_profile),
        false,
        ingested_by,
    )?;

    if detected_profile == "cashfree_payout_json_v1" {
        let root: CashfreeRoot = serde_json::from_value(val)?;
        let pg_acct_id = format!("CASHFREE_NODAL:{}", root.merchant_account);
        upsert_bank_account(
            storage,
            case_id,
            &pg_acct_id,
            &root.merchant_account,
            Some("CASHFREE_NODAL"),
            "Cashfree Payouts Nodal",
            "PG_NODAL",
            Some("Cashfree Payouts Nodal"),
            None,
            "UNCLASSIFIED",
        )?;

        let fund_ts = parse_timestamp_interval(&root.funding_source.funded_at, &[])?.0;
        let fund_paise = json_inr_to_paise(&root.funding_source.funded_amount_inr)?;
        let src_acct_id = canonical_account_id(
            Some(&root.funding_source.source_ifsc),
            &root.funding_source.source_account,
        );
        upsert_bank_account(
            storage,
            case_id,
            &src_acct_id,
            &root.funding_source.source_account,
            Some(&root.funding_source.source_ifsc),
            &ifsc_bank_prefix(&root.funding_source.source_ifsc),
            infer_bank_tier(Some(&root.funding_source.source_ifsc)),
            None,
            None,
            "UNCLASSIFIED",
        )?;
        insert_transaction(
            storage,
            case_id,
            &ev.evidence_file_id,
            None,
            0,
            None,
            &pg_acct_id,
            "CREDIT",
            fund_paise,
            None,
            fund_ts,
            fund_ts,
            "SECOND",
            "IMPS",
            Some(&root.funding_source.funding_utr),
            Some(&root.funding_source.source_account),
            Some(&root.funding_source.source_ifsc),
            None,
            &format!("CASHFREE FUNDING {}", root.funding_source.funding_utr),
            1.0,
            1,
        )?;

        let mut rows = 1usize;
        for (idx, p) in root.payouts.iter().enumerate() {
            let amt = json_inr_to_paise(&p.amount_inr)?;
            let ts = parse_timestamp_interval(&p.processed_on, &[])?.0;
            let bene_id = canonical_account_id(Some(&p.bene_ifsc), &p.bene_account);
            upsert_bank_account(
                storage,
                case_id,
                &bene_id,
                &p.bene_account,
                Some(&p.bene_ifsc),
                &ifsc_bank_prefix(&p.bene_ifsc),
                infer_bank_tier(Some(&p.bene_ifsc)),
                Some(&p.bene_name),
                None,
                "UNCLASSIFIED",
            )?;

            let pg_id = Uuid::now_v7().to_string();
            storage.conn().execute(
                "INSERT INTO pg_settlements (
                    pg_record_id, case_id, evidence_file_id, row_index, pg_provider, record_kind,
                    payment_id, acquirer_rrn, settlement_utr, gross_amount_paise, fee_paise, gst_tax_paise,
                    net_amount_paise, event_ts_us, merchant_or_bene_id
                 ) VALUES (?1, ?2, ?3, ?4, 'CASHFREE', 'PAYOUT_DISBURSAL', ?5, ?6, ?7, ?8, 0, 0, ?8, ?9, ?10)",
                params![
                    pg_id,
                    case_id,
                    ev.evidence_file_id,
                    (idx + 1) as i64,
                    p.transfer_id,
                    root.funding_source.funding_utr,
                    p.utr,
                    amt,
                    ts,
                    bene_id,
                ],
            )?;
            insert_transaction(
                storage,
                case_id,
                &ev.evidence_file_id,
                None,
                (idx + 1) as i64,
                None,
                &pg_acct_id,
                "DEBIT",
                amt,
                None,
                ts,
                ts,
                "SECOND",
                "IMPS",
                Some(&p.utr),
                Some(&p.bene_account),
                Some(&p.bene_ifsc),
                None,
                &format!("CASHFREE PAYOUT {} {}", p.transfer_id, p.utr),
                1.0,
                1,
            )?;
            rows += 1;
        }
        Ok(IngestSummary {
            evidence_file_id: ev.evidence_file_id,
            profile_id: detected_profile.to_string(),
            rows_ingested: rows,
            balance_breaks: 0,
            ocr_flagged_rows: 0,
        })
    } else {
        let root: NcrpRoot = serde_json::from_value(val)?;
        let mut rows = 0usize;
        for c in &root.complaints {
            let vic_id = canonical_account_id(Some(&c.victim_ifsc), &c.victim_account_masked);
            upsert_bank_account(
                storage,
                case_id,
                &vic_id,
                &c.victim_account_masked,
                Some(&c.victim_ifsc),
                &ifsc_bank_prefix(&c.victim_ifsc),
                infer_bank_tier(Some(&c.victim_ifsc)),
                None,
                None,
                "VICTIM",
            )?;
            if let Some(vpa) = &c.victim_vpa {
                upsert_vpa_handle(storage, case_id, vpa, Some(&vic_id), None)?;
            }
            for (idx, t) in c.disputed_transactions.iter().enumerate() {
                let ts = parse_timestamp_interval(&t.timestamp, &[])?.0;
                let amt = json_inr_to_paise(&t.amount_inr)?;
                insert_transaction(
                    storage,
                    case_id,
                    &ev.evidence_file_id,
                    None,
                    (idx + 1) as i64,
                    None,
                    &vic_id,
                    "DEBIT",
                    amt,
                    None,
                    ts,
                    ts,
                    "SECOND",
                    "UPI",
                    Some(&t.rrn_utr),
                    None,
                    Some(&t.payee_ifsc),
                    t.payee_vpa.as_deref(),
                    &format!("NCRP DISPUTE {}", t.rrn_utr),
                    1.0,
                    1,
                )?;
                rows += 1;
            }
        }
        Ok(IngestSummary {
            evidence_file_id: ev.evidence_file_id,
            profile_id: detected_profile.to_string(),
            rows_ingested: rows,
            balance_breaks: 0,
            ocr_flagged_rows: 0,
        })
    }
}
