use std::sync::LazyLock;
use regex::Regex;

static RE_TAGGED_RRN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:UPI|IMPS|RRN|UTR|REF)[^\d]{0,12}(\d{12})\b").unwrap());
static RE_ANY_12_RRN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{12})\b").unwrap());
static RE_NEFT_UTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([A-Z]{4}[A-Z0-9]{12,18})\b").unwrap());
static RE_IMPS_CFP_UTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b((?:CFP|IMPS)[0-9]{12,16})\b").unwrap());
static RE_VPA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z0-9._]{2,64}@[a-zA-Z0-9]{2,32})\b").unwrap());
static RE_IFSC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([A-Z]{4}0[A-Z0-9]{6})\b").unwrap());

/// Extracts a 12-digit UPI/IMPS RRN (supporting both `YDDDSSSSSSSS` and expanded 12-digit STAN)
/// or a 16-22 char NEFT/RTGS/IMPS UTR. Checks `ref_col` first, then `narration`.
pub fn extract_utr_rrn(narration: &str, ref_col: Option<&str>) -> Option<String> {
    if let Some(r) = ref_col.map(str::trim).filter(|s| !s.is_empty() && *s != "-") {
        if let Some(m) = match_utr_token(r) {
            return Some(m);
        }
        // Also accept Cashfree/bank-specific 15-char CFP... or IMPS... or 16-22 char alphanumeric refs
        if r.len() >= 12 && r.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Some(r.to_string());
        }
    }
    match_utr_token(narration)
}

fn match_utr_token(text: &str) -> Option<String> {
    if let Some(cap) = RE_NEFT_UTR.captures(text) {
        return Some(cap[1].to_string());
    }
    if let Some(cap) = RE_IMPS_CFP_UTR.captures(text) {
        return Some(cap[1].to_string());
    }
    if let Some(cap) = RE_TAGGED_RRN.captures(text) {
        return Some(cap[1].to_string());
    }
    if let Some(cap) = RE_ANY_12_RRN.captures(text) {
        return Some(cap[1].to_string());
    }
    None
}

pub fn extract_vpa(text: &str) -> Option<String> {
    RE_VPA.captures(text).map(|c| c[1].to_lowercase())
}

pub fn extract_ifsc(text: &str) -> Option<String> {
    RE_IFSC.captures(text).map(|c| c[1].to_string())
}

pub fn classify_channel(narration: &str) -> &'static str {
    let upper = narration.to_ascii_uppercase();
    if upper.contains("UPI") {
        "UPI"
    } else if upper.contains("IMPS") {
        "IMPS"
    } else if upper.contains("NEFT") {
        "NEFT"
    } else if upper.contains("RTGS") {
        "RTGS"
    } else if upper.contains("AEPS") {
        "AEPS"
    } else if upper.contains("ATM") || upper.contains("CASH") {
        "ATM"
    } else if upper.contains("RAZORPAY") || upper.contains("CASHFREE") || upper.contains("SETTLEMENT") {
        "PG_SETTLEMENT"
    } else {
        "OTHER"
    }
}
