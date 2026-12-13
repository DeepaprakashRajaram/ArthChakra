use std::collections::{HashMap, HashSet, VecDeque};
use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use crate::models::UtrLinkageEdge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuleFeatureVector {
    pub rdr_5m: f64,
    pub rdr_15m: f64,
    pub rdr_60m: f64,
    pub tvb_1h: f64,
    pub account_age_days: f64,
    pub dormancy_gap_days: f64,
    pub pass_through_symmetry: f64,
    pub fan_in_entropy: f64,
    pub fan_out_entropy: f64,
    pub inter_arrival_cv: f64,
    pub round_amount_ratio: f64,
    pub night_activity_ratio: f64,
    pub coop_rrb_exit_ratio: f64,
    pub utr_velocity_hops: f64,
}

impl MuleFeatureVector {
    pub fn as_array(&self) -> [f32; 14] {
        [
            self.rdr_5m as f32,
            self.rdr_15m as f32,
            self.rdr_60m as f32,
            self.tvb_1h as f32,
            self.account_age_days as f32,
            self.dormancy_gap_days as f32,
            self.pass_through_symmetry as f32,
            self.fan_in_entropy as f32,
            self.fan_out_entropy as f32,
            self.inter_arrival_cv as f32,
            self.round_amount_ratio as f32,
            self.night_activity_ratio as f32,
            self.coop_rrb_exit_ratio as f32,
            self.utr_velocity_hops as f32,
        ]
    }
}

fn normalized_shannon_entropy(counts: &HashMap<&str, i64>) -> f64 {
    let total: i64 = counts.values().sum();
    if total <= 0 || counts.len() <= 1 {
        return 0.0;
    }
    let k = counts.len() as f64;
    let mut h = 0.0f64;
    for &v in counts.values() {
        if v > 0 {
            let p = v as f64 / total as f64;
            h -= p * p.ln();
        }
    }
    (h / k.ln()).clamp(0.0, 1.0)
}

fn bfs_hop_distance(target: &str, edges: &[UtrLinkageEdge], seeds: &[String]) -> f64 {
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in edges {
        adj.entry(e.source_account_id.as_str())
            .or_default()
            .push(e.target_account_id.as_str());
    }
    let mut dist: HashMap<&str, usize> = HashMap::new();
    let mut q = VecDeque::new();
    for s in seeds {
        dist.insert(s.as_str(), 0);
        q.push_back(s.as_str());
    }
    while let Some(u) = q.pop_front() {
        let d = dist[u];
        if u == target {
            return d as f64;
        }
        if let Some(nbrs) = adj.get(u) {
            for &v in nbrs {
                if !dist.contains_key(v) {
                    dist.insert(v, d + 1);
                    q.push_back(v);
                }
            }
        }
    }
    6.0
}

pub fn extract_account_features(
    account_id: &str,
    account_open_date: Option<&str>,
    edges: &[UtrLinkageEdge],
    seed_accounts: &[String],
) -> MuleFeatureVector {
    let mut inflows: Vec<&UtrLinkageEdge> = edges
        .iter()
        .filter(|e| e.target_account_id == account_id)
        .collect();
    let mut outflows: Vec<&UtrLinkageEdge> = edges
        .iter()
        .filter(|e| e.source_account_id == account_id)
        .collect();

    inflows.sort_by_key(|e| e.effective_ts_min_us);
    outflows.sort_by_key(|e| e.effective_ts_min_us);

    let sum_in: i128 = inflows.iter().map(|e| e.transfer_amount_paise as i128).sum();
    let sum_out: i128 = outflows.iter().map(|e| e.transfer_amount_paise as i128).sum();

    let compute_rdr = |window_sec: i64| -> f64 {
        if inflows.is_empty() || sum_in == 0 {
            return 0.0;
        }
        let w_us = window_sec * 1_000_000;
        let last_in_ts = inflows.last().map(|e| e.effective_ts_min_us).unwrap_or(0);
        let first_in_ts = inflows.first().map(|e| e.effective_ts_min_us).unwrap_or(0);
        let burst_out: i128 = outflows
            .iter()
            .filter(|o| o.effective_ts_min_us >= first_in_ts && o.effective_ts_min_us <= last_in_ts + w_us)
            .map(|o| o.transfer_amount_paise as i128)
            .sum();
        let case_rdr = (burst_out as f64 / sum_in as f64).clamp(0.0, 1.0);

        // Sliding-window peak RDR prevents multi-day clean history from diluting a sudden mule burst
        let mut peak_rdr = case_rdr;
        for (idx, inf) in inflows.iter().enumerate() {
            let t0 = inf.effective_ts_min_us;
            let win_in: i128 = inflows[idx..]
                .iter()
                .take_while(|e| e.effective_ts_min_us <= t0 + w_us)
                .map(|e| e.transfer_amount_paise as i128)
                .sum();
            if win_in > 0 {
                let win_out: i128 = outflows
                    .iter()
                    .filter(|o| o.effective_ts_min_us >= t0 && o.effective_ts_min_us <= t0 + w_us)
                    .map(|o| o.transfer_amount_paise as i128)
                    .sum();
                let r = (win_out as f64 / win_in as f64).clamp(0.0, 1.0);
                if r > peak_rdr {
                    peak_rdr = r;
                }
            }
        }
        peak_rdr
    };

    let rdr_5m = compute_rdr(300);
    let rdr_15m = compute_rdr(900);
    let rdr_60m = compute_rdr(3600);

    let mut all_ts: Vec<i64> = inflows
        .iter()
        .chain(outflows.iter())
        .map(|e| e.effective_ts_min_us)
        .collect();
    all_ts.sort_unstable();

    let mut peak_1h = 0usize;
    for (i, &t0) in all_ts.iter().enumerate() {
        let cnt = all_ts[i..]
            .iter()
            .take_while(|&&t| t <= t0 + 3_600_000_000)
            .count();
        peak_1h = peak_1h.max(cnt);
    }
    let tvb_1h = peak_1h as f64;

    let peak_ts_us = all_ts.last().copied().unwrap_or(0);
    let account_age_days = if let Some(open_str) = account_open_date {
        if let Ok(nd) = NaiveDate::parse_from_str(open_str.trim(), "%Y-%m-%d") {
            let ist = FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
            let open_us = ist
                .from_local_datetime(&nd.and_hms_opt(0, 0, 0).unwrap())
                .single()
                .unwrap()
                .timestamp_micros();
            ((peak_ts_us - open_us).max(0) as f64) / 86_400_000_000.0
        } else {
            180.0
        }
    } else {
        180.0
    };

    let dormancy_gap_days = all_ts
        .windows(2)
        .map(|w| (w[1] - w[0]) as f64 / 86_400_000_000.0)
        .fold(0.0f64, f64::max);

    let pass_through_symmetry = if sum_in + sum_out > 0 {
        1.0 - ((sum_in - sum_out).abs() as f64 / (sum_in + sum_out) as f64)
    } else {
        0.0
    };

    let mut in_counts: HashMap<&str, i64> = HashMap::new();
    for e in &inflows {
        *in_counts.entry(e.source_account_id.as_str()).or_default() += e.transfer_amount_paise;
    }
    let mut out_counts: HashMap<&str, i64> = HashMap::new();
    for e in &outflows {
        *out_counts.entry(e.target_account_id.as_str()).or_default() += e.transfer_amount_paise;
    }
    let fan_in_entropy = normalized_shannon_entropy(&in_counts);
    let fan_out_entropy = normalized_shannon_entropy(&out_counts);

    let out_deltas: Vec<f64> = outflows
        .windows(2)
        .map(|w| (w[1].effective_ts_min_us - w[0].effective_ts_min_us) as f64 / 1_000_000.0)
        .collect();
    let inter_arrival_cv = if out_deltas.len() >= 2 {
        let mean = out_deltas.iter().sum::<f64>() / out_deltas.len() as f64;
        if mean > 1e-6 {
            let var = out_deltas.iter().map(|d| (d - mean).powi(2)).sum::<f64>()
                / out_deltas.len() as f64;
            var.sqrt() / mean
        } else {
            0.0
        }
    } else {
        0.5
    };

    let total_edges = inflows.len() + outflows.len();
    let round_count = inflows
        .iter()
        .chain(outflows.iter())
        .filter(|e| {
            let p = e.transfer_amount_paise;
            // Round INR 500 multiples OR structuring just below PAN (50k INR) / UPI (100k INR) caps
            p % 50_000 == 0
                || (4_500_000..=4_999_900).contains(&p)
                || (9_000_000..=9_999_900).contains(&p)
        })
        .count();
    let round_amount_ratio = if total_edges > 0 {
        round_count as f64 / total_edges as f64
    } else {
        0.0
    };

    let ist = FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
    let night_count = inflows
        .iter()
        .chain(outflows.iter())
        .filter(|e| {
            DateTime::from_timestamp_micros(e.effective_ts_min_us)
                .map(|dt| {
                    let h = dt.with_timezone(&ist).hour();
                    !(5..23).contains(&h)
                })
                .unwrap_or(false)
        })
        .count();
    let night_activity_ratio = if total_edges > 0 {
        night_count as f64 / total_edges as f64
    } else {
        0.0
    };

    let coop_out: i128 = outflows
        .iter()
        .filter(|e| {
            let t = e.target_account_id.to_ascii_uppercase();
            t.contains("GRBK") || t.contains("SHBK") || t.contains("COOP")
        })
        .map(|e| e.transfer_amount_paise as i128)
        .sum();
    let coop_rrb_exit_ratio = if sum_out > 0 {
        coop_out as f64 / sum_out as f64
    } else {
        0.0
    };

    let utr_velocity_hops = if seed_accounts.iter().any(|s| s == account_id) {
        0.0
    } else {
        let mut seen = HashSet::new();
        seen.insert(account_id);
        bfs_hop_distance(account_id, edges, seed_accounts)
    };

    MuleFeatureVector {
        rdr_5m,
        rdr_15m,
        rdr_60m,
        tvb_1h,
        account_age_days,
        dormancy_gap_days,
        pass_through_symmetry,
        fan_in_entropy,
        fan_out_entropy,
        inter_arrival_cv,
        round_amount_ratio,
        night_activity_ratio,
        coop_rrb_exit_ratio,
        utr_velocity_hops,
    }
}
