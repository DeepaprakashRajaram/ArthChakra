use std::collections::HashMap;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::models::Result;
use crate::storage::Storage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileSummary {
    pub upgraded_timestamps: usize,
    pub linked_edges: usize,
    pub pg_bridged_edges: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrCorrectionPatch {
    pub txn_id: String,
    pub direction: String,
    pub amount_paise: i64,
    pub balance_after_paise: Option<i64>,
    pub raw_narration: String,
    pub utr_rrn: Option<String>,
}

pub fn reconcile_case(storage: &Storage, case_id: &str) -> Result<ReconcileSummary> {
    // 1. Upgrade DATE_ONLY bank rows to SECOND precision using NPCI_UPI switch rows via utr_rrn
    let mut stmt = storage.conn().prepare(
        "SELECT utr_rrn, txn_ts_min_us FROM transactions
         WHERE case_id = ?1 AND ts_precision = 'SECOND' AND raw_narration LIKE 'NPCI_UPI|%' AND utr_rrn IS NOT NULL",
    )?;
    let npci_times: HashMap<String, i64> = stmt
        .query_map(params![case_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
        .filter_map(|r| r.ok())
        .collect();

    let mut upgraded_timestamps = 0usize;
    for (rrn, ts_us) in &npci_times {
        let changed = storage.conn().execute(
            "UPDATE transactions
             SET txn_ts_min_us = ?1, txn_ts_max_us = ?1, ts_precision = 'SECOND'
             WHERE case_id = ?2 AND utr_rrn = ?3 AND ts_precision = 'DATE_ONLY'",
            params![ts_us, case_id, rrn],
        )?;
        upgraded_timestamps += changed;
    }

    // Clear previous utr_linkages for idempotent re-reconciliation
    storage
        .conn()
        .execute("DELETE FROM utr_linkages WHERE case_id = ?1", params![case_id])?;

    // 2. Join DEBIT and CREDIT bank statement rows by exact (utr_rrn, amount_paise)
    let mut txn_stmt = storage.conn().prepare(
        "SELECT txn_id, account_id, direction, amount_paise, txn_ts_min_us, txn_ts_max_us, utr_rrn
         FROM transactions
         WHERE case_id = ?1 AND utr_rrn IS NOT NULL AND raw_narration NOT LIKE 'NPCI_UPI|%' AND raw_narration NOT LIKE 'NCRP DISPUTE %'",
    )?;
    struct TxnLite {
        txn_id: String,
        account_id: String,
        direction: String,
        amount_paise: i64,
        ts_min: i64,
        ts_max: i64,
        utr: String,
    }
    let txns: Vec<TxnLite> = txn_stmt
        .query_map(params![case_id], |r| {
            Ok(TxnLite {
                txn_id: r.get(0)?,
                account_id: r.get(1)?,
                direction: r.get(2)?,
                amount_paise: r.get(3)?,
                ts_min: r.get(4)?,
                ts_max: r.get(5)?,
                utr: r.get(6)?,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

    let mut debits_by_utr: HashMap<(String, i64), Vec<&TxnLite>> = HashMap::new();
    let mut credits_by_utr: HashMap<(String, i64), Vec<&TxnLite>> = HashMap::new();
    for t in &txns {
        let key = (t.utr.clone(), t.amount_paise);
        if t.direction == "DEBIT" {
            debits_by_utr.entry(key).or_default().push(t);
        } else {
            credits_by_utr.entry(key).or_default().push(t);
        }
    }

    let mut linked_edges = 0usize;
    let mut matched_debit_ids = std::collections::HashSet::new();
    for (key, d_list) in &mut debits_by_utr {
        if let Some(c_list) = credits_by_utr.get_mut(key) {
            d_list.sort_by_key(|t| t.ts_min);
            c_list.sort_by_key(|t| t.ts_min);
            for (d, c) in d_list.iter().zip(c_list.iter()) {
                if d.account_id != c.account_id {
                    let edge_id = Uuid::now_v7().to_string();
                    let ts_min = d.ts_min.max(c.ts_min);
                    let ts_max = d.ts_max.min(c.ts_max).max(ts_min);
                    storage.conn().execute(
                        "INSERT INTO utr_linkages (
                            edge_id, case_id, source_account_id, target_account_id,
                            debit_txn_id, credit_txn_id, utr_rrn, transfer_amount_paise,
                            effective_ts_min_us, effective_ts_max_us, linkage_confidence, linkage_method
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1.0, 'EXACT_UTR')",
                        params![
                            edge_id,
                            case_id,
                            d.account_id,
                            c.account_id,
                            d.txn_id,
                            c.txn_id,
                            key.0,
                            key.1,
                            ts_min,
                            ts_max,
                        ],
                    )?;
                    matched_debit_ids.insert(d.txn_id.clone());
                    linked_edges += 1;
                }
            }
        }
    }

    // Create SINGLE_SIDED_BANK_STATEMENT edges for unmatched DEBITs with a counterparty IFSC (e.g., exit/aggregator accounts)
    let mut unmatched_stmt = storage.conn().prepare(
        "SELECT txn_id, account_id, amount_paise, txn_ts_min_us, txn_ts_max_us, utr_rrn, counterparty_ifsc
         FROM transactions
         WHERE case_id = ?1 AND direction = 'DEBIT' AND counterparty_ifsc IS NOT NULL
           AND raw_narration NOT LIKE 'NPCI_UPI|%' AND raw_narration NOT LIKE 'NCRP DISPUTE %'",
    )?;
    type UnmatchedDebitRow = (String, String, i64, i64, i64, Option<String>, String);
    let unmatched_rows: Vec<UnmatchedDebitRow> = unmatched_stmt
        .query_map(params![case_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
        })?
        .filter_map(|r| r.ok())
        .collect();

    for (txn_id, src_acct, amt, ts_min, ts_max, utr, cp_ifsc) in unmatched_rows {
        if matched_debit_ids.contains(&txn_id) {
            continue;
        }
        // Skip if this debit is already bridged via PG
        let is_pg_acquirer = utr.as_ref().is_some_and(|u| {
            storage
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM pg_settlements WHERE case_id = ?1 AND acquirer_rrn = ?2",
                    params![case_id, u],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                > 0
        });
        if is_pg_acquirer {
            continue;
        }
        let target_acct: String = storage
            .conn()
            .query_row(
                "SELECT account_id FROM bank_accounts WHERE case_id = ?1 AND ifsc_code = ?2 LIMIT 1",
                params![case_id, cp_ifsc],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| {
                let ext_id = format!("{cp_ifsc}:EXTERNAL_EXIT");
                let _ = crate::etl::helpers::upsert_bank_account(
                    storage,
                    case_id,
                    &ext_id,
                    "EXTERNAL_EXIT",
                    Some(&cp_ifsc),
                    &cp_ifsc[..cp_ifsc.len().min(4)],
                    crate::etl::helpers::infer_bank_tier(Some(&cp_ifsc)),
                    None,
                    None,
                    "EXIT_NODE",
                );
                ext_id
            });
        if target_acct != src_acct {
            let edge_id = Uuid::now_v7().to_string();
            storage.conn().execute(
                "INSERT INTO utr_linkages (
                    edge_id, case_id, source_account_id, target_account_id,
                    debit_txn_id, utr_rrn, transfer_amount_paise,
                    effective_ts_min_us, effective_ts_max_us, linkage_confidence, linkage_method
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0.85, 'SINGLE_SIDED_BANK_STATEMENT')",
                params![edge_id, case_id, src_acct, target_acct, txn_id, utr, amt, ts_min, ts_max],
            )?;
            linked_edges += 1;
        }
    }

    // 3. Bridge PG Collection Settlements (Razorpay: acquirer_rrn -> PG_NODAL -> settlement_utr)
    let mut pg_stmt = storage.conn().prepare(
        "SELECT pg_record_id, acquirer_rrn, settlement_utr, gross_amount_paise, fee_paise, gst_tax_paise, net_amount_paise, event_ts_us, merchant_or_bene_id
         FROM pg_settlements
         WHERE case_id = ?1 AND record_kind = 'COLLECTION_SETTLEMENT' AND acquirer_rrn IS NOT NULL AND settlement_utr IS NOT NULL",
    )?;
    struct PgRow {
        pg_id: String,
        acq_rrn: String,
        setl_utr: String,
        gross: i64,
        fee: i64,
        gst: i64,
        net: i64,
        ts_us: i64,
        pg_acct: String,
    }
    let pg_rows: Vec<PgRow> = pg_stmt
        .query_map(params![case_id], |r| {
            Ok(PgRow {
                pg_id: r.get(0)?,
                acq_rrn: r.get(1)?,
                setl_utr: r.get(2)?,
                gross: r.get(3)?,
                fee: r.get(4)?,
                gst: r.get(5)?,
                net: r.get(6)?,
                ts_us: r.get(7)?,
                pg_acct: r.get::<_, Option<String>>(8)?.unwrap_or_else(|| "RATN0000100:RZPY_NODAL_NEXORA".into()),
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

    let mut pg_bridged_edges = 0usize;
    for pg in &pg_rows {
        if pg.gross - pg.fee - pg.gst != pg.net {
            continue;
        }
        if let Some(d_list) = debits_by_utr.get(&(pg.acq_rrn.clone(), pg.gross)) {
            for d in d_list {
                let edge_id = Uuid::now_v7().to_string();
                storage.conn().execute(
                    "INSERT INTO utr_linkages (
                        edge_id, case_id, source_account_id, target_account_id,
                        debit_txn_id, pg_record_id, utr_rrn, transfer_amount_paise,
                        effective_ts_min_us, effective_ts_max_us, linkage_confidence, linkage_method
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 0.95, 'PG_SETTLEMENT_BRIDGE')",
                    params![
                        edge_id,
                        case_id,
                        d.account_id,
                        pg.pg_acct,
                        d.txn_id,
                        pg.pg_id,
                        pg.acq_rrn,
                        pg.gross,
                        d.ts_min,
                    ],
                )?;
                pg_bridged_edges += 1;
            }
        }
        // Also link PG_NODAL -> merchant bank credit via settlement_utr
        for ((utr, amt), c_list) in &credits_by_utr {
            if utr == &pg.setl_utr {
                if let Some(c) = c_list.first() {
                    let exists: i64 = storage.conn().query_row(
                        "SELECT COUNT(*) FROM utr_linkages WHERE case_id = ?1 AND source_account_id = ?2 AND target_account_id = ?3 AND utr_rrn = ?4",
                        params![case_id, pg.pg_acct, c.account_id, utr],
                        |r| r.get(0),
                    )?;
                    if exists == 0 {
                        let edge_id = Uuid::now_v7().to_string();
                        storage.conn().execute(
                            "INSERT INTO utr_linkages (
                                edge_id, case_id, source_account_id, target_account_id,
                                credit_txn_id, pg_record_id, utr_rrn, transfer_amount_paise,
                                effective_ts_min_us, effective_ts_max_us, linkage_confidence, linkage_method
                             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 0.90, 'PG_SETTLEMENT_BRIDGE')",
                            params![
                                edge_id,
                                case_id,
                                pg.pg_acct,
                                c.account_id,
                                c.txn_id,
                                pg.pg_id,
                                utr,
                                *amt,
                                pg.ts_us,
                            ],
                        )?;
                        pg_bridged_edges += 1;
                    }
                }
            }
        }
    }

    Ok(ReconcileSummary {
        upgraded_timestamps,
        linked_edges,
        pg_bridged_edges,
    })
}

pub fn apply_ocr_correction(
    storage: &Storage,
    case_id: &str,
    officer_id: &str,
    patch: &OcrCorrectionPatch,
) -> Result<()> {
    let old_narration: String = storage.conn().query_row(
        "SELECT raw_narration FROM transactions WHERE txn_id = ?1 AND case_id = ?2",
        params![patch.txn_id, case_id],
        |r| r.get(0),
    )?;

    storage.conn().execute(
        "UPDATE transactions
         SET direction = ?1, amount_paise = ?2, balance_after_paise = ?3,
             raw_narration = ?4, utr_rrn = ?5, io_verified = 1, balance_verified = 1
         WHERE txn_id = ?6 AND case_id = ?7",
        params![
            patch.direction,
            patch.amount_paise,
            patch.balance_after_paise,
            patch.raw_narration,
            patch.utr_rrn,
            patch.txn_id,
            case_id,
        ],
    )?;

    let payload = serde_json::json!({
        "txn_id": patch.txn_id,
        "previous_narration": old_narration,
        "new_narration": patch.raw_narration,
        "amount_paise": patch.amount_paise,
        "utr_rrn": patch.utr_rrn,
    })
    .to_string();
    storage.append_audit_log(
        case_id,
        officer_id,
        "OCR_EDIT",
        Some("transactions"),
        Some(&patch.txn_id),
        &payload,
    )?;

    Ok(())
}
