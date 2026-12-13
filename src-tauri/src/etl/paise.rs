use crate::models::{ArthError, Result};

/// Parses an INR currency string (supporting Indian comma grouping like `1,97,640.00`
/// and optional `₹`/`INR` prefix) into exact 64-bit integer paise without floating-point math.
pub fn parse_paise(input: &str) -> Result<i64> {
    let trimmed = input.trim();
    let (neg, rest_after_sign) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest.trim())
    } else {
        (false, trimmed)
    };

    let unsigned = rest_after_sign
        .trim_start_matches('₹')
        .replace("INR", "")
        .replace(',', "")
        .trim()
        .to_string();

    if unsigned.is_empty() {
        return Err(ArthError::InvalidAmount(input.to_string()));
    }

    let (whole_str, frac_str) = match unsigned.split_once('.') {
        Some((w, f)) => (w, f),
        None => (unsigned.as_str(), ""),
    };

    if !whole_str.chars().all(|c| c.is_ascii_digit())
        || !frac_str.chars().all(|c| c.is_ascii_digit())
        || frac_str.len() > 2
        || (whole_str.is_empty() && frac_str.is_empty())
    {
        return Err(ArthError::InvalidAmount(input.to_string()));
    }

    let whole: i64 = if whole_str.is_empty() {
        0
    } else {
        whole_str
            .parse::<i64>()
            .map_err(|_| ArthError::InvalidAmount(input.to_string()))?
    };

    let frac: i64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<i64>().unwrap_or(0) * 10,
        2 => frac_str.parse::<i64>().unwrap_or(0),
        _ => return Err(ArthError::InvalidAmount(input.to_string())),
    };

    let abs_paise = whole
        .checked_mul(100)
        .and_then(|v| v.checked_add(frac))
        .ok_or_else(|| ArthError::InvalidAmount(input.to_string()))?;

    Ok(if neg { -abs_paise } else { abs_paise })
}

pub fn format_paise_inr(paise: i64) -> String {
    let sign = if paise < 0 { "-" } else { "" };
    let abs = paise.unsigned_abs();
    let rupees = abs / 100;
    let rem = abs % 100;
    format!("{sign}{rupees}.{rem:02}")
}
