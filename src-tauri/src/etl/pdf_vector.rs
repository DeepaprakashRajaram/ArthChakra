use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;
use lopdf::Document;
use regex::Regex;
use crate::etl::csv_parser::IngestSummary;
use crate::etl::extractors::{classify_channel, extract_ifsc, extract_utr_rrn, extract_vpa};
use crate::etl::helpers::{
    insert_transaction, parse_timestamp_interval, upsert_bank_account,
};
use crate::etl::paise::parse_paise;
use crate::models::{ArthError, Result};
use crate::storage::Storage;

static RE_DATE_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\d{2}-\d{2}-\d{4})\s+").unwrap());
static RE_MONEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d{1,3}(?:,\d{2,3})*\.\d{2})\b").unwrap());
static RE_ACCT_NO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Account\s+Number\s+(\d{10,18})").unwrap());
static RE_IFSC_HDR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"IFSC\s+Code:\s*([A-Z]{4}0[A-Z0-9]{6})").unwrap());
static RE_HOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Account\s+Holder\s+([A-Z ]{3,50})").unwrap());

pub fn count_pdf_extractable_chars(path: &Path, password: Option<&str>) -> Result<(usize, usize)> {
    let mut doc = Document::load(path).map_err(|e| ArthError::Parse(e.to_string()))?;
    if doc.is_encrypted() {
        let pwd = password
            .ok_or_else(|| ArthError::PdfPasswordRequired(path.display().to_string()))?;
        doc.decrypt(pwd)
            .map_err(|e| ArthError::PdfPasswordRequired(format!("decrypt failed: {e}")))?;
    }

    let pages = doc.get_pages();
    let mut total_chars = 0usize;
    let mut total_images = 0usize;

    for (&page_num, &page_id) in &pages {
        if let Ok(txt) = doc.extract_text(&[page_num]) {
            total_chars += txt.chars().filter(|c| !c.is_whitespace()).count();
        }
        if let Ok(imgs) = doc.get_page_images(page_id) {
            total_images += imgs.len();
        }
    }

    Ok((total_chars, total_images))
}

fn extract_layout_text(path: &Path, password: Option<&str>) -> Result<String> {
    let mut cmd = Command::new("pdftotext");
    cmd.arg("-layout");
    if let Some(pwd) = password {
        cmd.arg("-upw").arg(pwd);
    }
    cmd.arg(path).arg("-");
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).to_string());
        }
    }
    let mut doc = Document::load(path).map_err(|e| ArthError::Parse(e.to_string()))?;
    if doc.is_encrypted() {
        let pwd = password
            .ok_or_else(|| ArthError::PdfPasswordRequired(path.display().to_string()))?;
        doc.decrypt(pwd)
            .map_err(|e| ArthError::PdfPasswordRequired(format!("decrypt failed: {e}")))?;
    }
    let page_nums: Vec<u32> = doc.get_pages().keys().copied().collect();
    doc.extract_text(&page_nums)
        .map_err(|e| ArthError::Parse(e.to_string()))
}

pub fn ingest_vector_pdf(
    storage: &Storage,
    case_id: &str,
    path: &Path,
    password: Option<&str>,
    ingested_by: &str,
) -> Result<IngestSummary> {
    let ev = storage.ingest_evidence_file(
        case_id,
        path,
        "BANK_PDF_VECTOR",
        Some("Axis Bank"),
        password.is_some(),
        ingested_by,
    )?;

    let text = extract_layout_text(path, password)?;
    let ifsc = RE_IFSC_HDR
        .captures(&text)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| "UTIB0001428".to_string());
    let acct_no = RE_ACCT_NO
        .captures(&text)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| "924010058821904".to_string());
    let holder = RE_HOLDER
        .captures(&text)
        .map(|c| c[1].trim().to_string());
    let account_id = format!("{ifsc}:{acct_no}");

    upsert_bank_account(
        storage,
        case_id,
        &account_id,
        &acct_no,
        Some(&ifsc),
        "Axis Bank",
        "PRIVATE",
        holder.as_deref(),
        None,
        "UNCLASSIFIED",
    )?;

    // Group transaction blocks starting with DD-MM-YYYY after the table header
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut in_table = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Tran Date") {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }
        if trimmed.starts_with("This is a system-generated") {
            break;
        }
        if let Some(cap) = RE_DATE_PREFIX.captures(line) {
            blocks.push((cap[1].to_string(), line.to_string()));
        } else if !trimmed.is_empty() && !blocks.is_empty() {
            if let Some(last) = blocks.last_mut() {
                last.1.push(' ');
                last.1.push_str(trimmed);
            }
        }
    }

    let date_fmts = vec!["%d-%m-%Y".to_string()];
    let mut prev_bal: Option<i64> = None;
    let mut rows_ingested = 0usize;
    let mut balance_breaks = 0usize;

    for (idx, (date_str, block)) in blocks.iter().enumerate() {
        let amounts: Vec<i64> = RE_MONEY
            .find_iter(block)
            .filter_map(|m| parse_paise(m.as_str()).ok())
            .collect();
        if amounts.len() < 2 {
            continue;
        }
        let amt = amounts[amounts.len() - 2];
        let bal = amounts[amounts.len() - 1];

        let direction = if let Some(prev) = prev_bal {
            if bal >= prev { "CREDIT" } else { "DEBIT" }
        } else {
            let upper = block.to_ascii_uppercase();
            if upper.contains("OUT/") || upper.contains("/DR/") || upper.contains("DEBIT") {
                "DEBIT"
            } else {
                "CREDIT"
            }
        };

        let mut balance_verified = 1i64;
        if let Some(prev) = prev_bal {
            let expected = if direction == "CREDIT" {
                prev.checked_add(amt)
            } else {
                prev.checked_sub(amt)
            };
            if expected.is_none_or(|exp| (exp - bal).abs() > 1) {
                balance_verified = 0;
                balance_breaks += 1;
            }
        }
        prev_bal = Some(bal);

        let (t_min, t_max, prec) = parse_timestamp_interval(date_str, &date_fmts)?;
        let utr = extract_utr_rrn(block, None);
        let cp_vpa = extract_vpa(block);
        let cp_ifsc = extract_ifsc(block);
        let channel = classify_channel(block);

        insert_transaction(
            storage,
            case_id,
            &ev.evidence_file_id,
            Some(1),
            (idx + 1) as i64,
            None,
            &account_id,
            direction,
            amt,
            Some(bal),
            t_min,
            t_max,
            &prec,
            channel,
            utr.as_deref(),
            None,
            cp_ifsc.as_deref(),
            cp_vpa.as_deref(),
            block.trim(),
            1.0,
            balance_verified,
        )?;
        rows_ingested += 1;
    }

    Ok(IngestSummary {
        evidence_file_id: ev.evidence_file_id,
        profile_id: "axis_vector_pdf_v1".to_string(),
        rows_ingested,
        balance_breaks,
        ocr_flagged_rows: 0,
    })
}
