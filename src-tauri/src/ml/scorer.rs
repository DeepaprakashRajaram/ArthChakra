use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::graph::load_case_edges;
use crate::ml::eif::{score_eif_standardized, standardize};
use crate::ml::features::{extract_account_features, MuleFeatureVector};
use crate::ml::gnn_onnx::{score_edge_gatv2_onnx, score_lgbm_onnx_56};
use crate::models::{ArthError, Result, UtrLinkageEdge};
use crate::resources::resolve_resource;
use crate::storage::Storage;

#[derive(Deserialize)]
struct Calibrator {
    weights: [f64; 3],
    bias: f64,
}

#[derive(Deserialize)]
struct ConformalConfig {
    q_hat_90: f64,
    min_edges_for_confident: usize,
}

static CALIBRATOR: OnceLock<Calibrator> = OnceLock::new();
static CONFORMAL: OnceLock<ConformalConfig> = OnceLock::new();

const FEATURE_LABELS: [&str; 14] = [
    "rdr_5m",
    "rdr_15m",
    "rdr_60m",
    "tvb_1h",
    "account_age_days",
    "dormancy_gap_days",
    "pass_through_symmetry",
    "fan_in_entropy",
    "fan_out_entropy",
    "inter_arrival_cv",
    "round_amount_ratio",
    "night_activity_ratio",
    "coop_rrb_exit_ratio",
    "utr_velocity_hops",
];

fn get_conformal(resource_dir: Option<&Path>) -> Result<&'static ConformalConfig> {
    if let Some(c) = CONFORMAL.get() {
        return Ok(c);
    }
    let path = resolve_resource(resource_dir, "models/conformal.json")?;
    let cfg: ConformalConfig = serde_json::from_str(&fs::read_to_string(path)?)?;
    let _ = CONFORMAL.set(cfg);
    CONFORMAL
        .get()
        .ok_or_else(|| ArthError::Validation("failed to initialize conformal config".into()))
}

fn get_calibrator(resource_dir: Option<&Path>) -> Result<&'static Calibrator> {
    if let Some(c) = CALIBRATOR.get() {
        return Ok(c);
    }
    let path = resolve_resource(resource_dir, "models/calibrator.json")?;
    let cal: Calibrator = serde_json::from_str(&fs::read_to_string(path)?)?;
    let _ = CALIBRATOR.set(cal);
    CALIBRATOR
        .get()
        .ok_or_else(|| ArthError::Validation("failed to initialize calibrator".into()))
}

pub fn calibrate_scores(eif: f64, lgbm: f64, gnn: f64, resource_dir: Option<&Path>) -> Result<f64> {
    let cal = get_calibrator(resource_dir)?;
    let logit = cal.bias + cal.weights[0] * eif + cal.weights[1] * lgbm + cal.weights[2] * gnn;
    Ok((1.0 / (1.0 + (-logit).exp())).clamp(0.0, 1.0))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuleScoreRecord {
    pub score_id: String,
    pub account_id: String,
    pub model_version: String,
    pub eif_anomaly_score: f64,
    pub gnn_structural_score: f64,
    pub fused_risk_score: f64,
    pub features: MuleFeatureVector,
    pub reason_codes: Vec<String>,
    pub io_disposition: String,
}

fn build_reason_codes(f: &MuleFeatureVector) -> Vec<String> {
    let mut reasons = Vec::new();
    if f.rdr_5m >= 0.70 {
        reasons.push(format!("Rapid Drawdown: {:.1}% outflow within 5 min", f.rdr_5m * 100.0));
    } else if f.rdr_15m >= 0.70 {
        reasons.push(format!("Rapid Drawdown: {:.1}% outflow within 15 min", f.rdr_15m * 100.0));
    }
    if f.account_age_days <= 30.0 {
        reasons.push(format!("New Account Burst (age {:.0} days)", f.account_age_days));
    }
    if f.pass_through_symmetry >= 0.85 {
        reasons.push(format!("High Pass-Through Conduit Symmetry ({:.2})", f.pass_through_symmetry));
    }
    if f.fan_in_entropy >= 0.70 {
        reasons.push(format!("High Fan-In Victim Concentration (H_in={:.2})", f.fan_in_entropy));
    }
    if f.coop_rrb_exit_ratio >= 0.25 {
        reasons.push(format!("Co-op/RRB Tier-3 Exit Routing ({:.0}%)", f.coop_rrb_exit_ratio * 100.0));
    }
    if f.utr_velocity_hops <= 2.0 && f.utr_velocity_hops > 0.0 {
        reasons.push(format!("{:.0}-hop link to confirmed victim outflow", f.utr_velocity_hops));
    }
    if reasons.is_empty() {
        reasons.push("Baseline behavioral profile".to_string());
    }
    reasons
}

fn append_model_attribution_and_uncertainty(
    reasons: &mut Vec<String>,
    input_56: &[f32; 56],
    base_lgbm: f64,
    fused: f64,
    incident_edges: usize,
    resource_dir: Option<&Path>,
) -> Result<()> {
    // 1. Leave-One-Feature-Out (LOFO) LightGBM model attribution over 14 self-features
    let mut contribs: Vec<(&str, f64)> = Vec::with_capacity(14);
    for (i, &name) in FEATURE_LABELS.iter().enumerate() {
        let mut pert = *input_56;
        pert[i] = 0.0;
        if let Ok(p_pert) = score_lgbm_onnx_56(&pert, resource_dir) {
            contribs.push((name, base_lgbm - p_pert));
        }
    }
    if let Some((top_pos, dv)) = contribs
        .iter()
        .filter(|(_, d)| *d >= 0.05)
        .max_by(|a, b| a.1.total_cmp(&b.1))
    {
        reasons.push(format!("Model Driver (+{:.2}): {top_pos}", dv));
    }
    if let Some((top_neg, dv)) = contribs
        .iter()
        .filter(|(_, d)| *d <= -0.05)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        reasons.push(format!("Protective Factor ({:.2}): {top_neg}", dv));
    }

    // 2. Split-Conformal 90% uncertainty interval + OOD/Low-Evidence flag
    if let Ok(conf) = get_conformal(resource_dir) {
        let lo = (fused - conf.q_hat_90).max(0.0);
        let hi = (fused + conf.q_hat_90).min(1.0);
        reasons.push(format!("90% Conformal Band: [{:.2}, {:.2}]", lo, hi));
        let clipped_cnt = input_56[..14].iter().filter(|&&v| v.abs() >= 4.99).count();
        if incident_edges < conf.min_edges_for_confident || clipped_cnt >= 4 {
            reasons.push(format!(
                "OOD/Low-Evidence Flag (edges={incident_edges}, clipped={clipped_cnt}/14)"
            ));
        }
    }
    Ok(())
}

pub fn score_features_56(
    self_feat: &MuleFeatureVector,
    input_56: &[f32; 56],
    resource_dir: Option<&Path>,
) -> Result<(f64, f64, f64, Vec<String>)> {
    let mut z_self = [0.0f32; 14];
    z_self.copy_from_slice(&input_56[..14]);
    let mut nbr_feats = [[0.0f32; 14]; 32];
    let edge_feats = [[0.0f32; 4]; 32];
    let mut nbr_mask = [0.0f32; 32];
    nbr_feats[0].copy_from_slice(&input_56[14..28]);
    nbr_mask[0] = 1.0;
    score_features_full(self_feat, input_56, &z_self, &nbr_feats, &edge_feats, &nbr_mask, 2, resource_dir)
}

#[allow(clippy::too_many_arguments)]
pub fn score_features_full(
    self_feat: &MuleFeatureVector,
    input_56: &[f32; 56],
    node_feats: &[f32; 14],
    nbr_feats: &[[f32; 14]; 32],
    edge_feats: &[[f32; 4]; 32],
    nbr_mask: &[f32; 32],
    incident_edges: usize,
    resource_dir: Option<&Path>,
) -> Result<(f64, f64, f64, Vec<String>)> {
    let eif = score_eif_standardized(node_feats, resource_dir)?;
    let lgbm = score_lgbm_onnx_56(input_56, resource_dir)?;
    let gatv2 = score_edge_gatv2_onnx(node_feats, nbr_feats, edge_feats, nbr_mask, resource_dir)?;
    let fused = calibrate_scores(eif, lgbm, gatv2, resource_dir)?;
    let structural = (0.5 * lgbm + 0.5 * gatv2).clamp(0.0, 1.0);
    let mut reasons = build_reason_codes(self_feat);
    append_model_attribution_and_uncertainty(&mut reasons, input_56, lgbm, fused, incident_edges, resource_dir)?;
    Ok((eif, structural, fused, reasons))
}

pub fn score_features_pair(
    self_feat: &MuleFeatureVector,
    neigh_feat: &MuleFeatureVector,
    resource_dir: Option<&Path>,
) -> Result<(f64, f64, f64, Vec<String>)> {
    let z_self = standardize(&self_feat.as_array(), resource_dir)?;
    let z_neigh = standardize(&neigh_feat.as_array(), resource_dir)?;
    let mut input_56 = [0.0f32; 56];
    input_56[..14].copy_from_slice(&z_self);
    input_56[14..28].copy_from_slice(&z_neigh);
    input_56[28..42].copy_from_slice(&z_neigh);
    input_56[42..56].copy_from_slice(&z_neigh);
    score_features_56(self_feat, &input_56, resource_dir)
}

pub fn score_edges_in_memory(
    edges: &[UtrLinkageEdge],
    account_open_dates: &HashMap<String, String>,
    seed_accounts: &[String],
) -> Result<Vec<MuleScoreRecord>> {
    score_edges_in_memory_with_resources(edges, account_open_dates, seed_accounts, None)
}

pub fn score_edges_in_memory_with_resources(
    edges: &[UtrLinkageEdge],
    account_open_dates: &HashMap<String, String>,
    seed_accounts: &[String],
    resource_dir: Option<&std::path::Path>,
) -> Result<Vec<MuleScoreRecord>> {
    let mut accounts: Vec<String> = edges
        .iter()
        .flat_map(|e| [e.source_account_id.clone(), e.target_account_id.clone()])
        .collect();
    accounts.sort();
    accounts.dedup();

    let mut feat_map: HashMap<String, MuleFeatureVector> = HashMap::new();
    let mut z_map: HashMap<String, [f32; 14]> = HashMap::new();
    for acct in &accounts {
        let open_d = account_open_dates.get(acct).map(String::as_str);
        let fv = extract_account_features(acct, open_d, edges, seed_accounts);
        let z = standardize(&fv.as_array(), resource_dir)?;
        feat_map.insert(acct.clone(), fv);
        z_map.insert(acct.clone(), z);
    }

    let mut in_adj: HashMap<&str, Vec<(&str, f64, i64)>> = HashMap::new();
    let mut out_adj: HashMap<&str, Vec<(&str, f64, i64)>> = HashMap::new();
    for e in edges {
        let w = ((e.transfer_amount_paise.max(0) as f64) / 100.0).ln_1p().max(0.1);
        out_adj
            .entry(e.source_account_id.as_str())
            .or_default()
            .push((e.target_account_id.as_str(), w, e.effective_ts_min_us));
        in_adj
            .entry(e.target_account_id.as_str())
            .or_default()
            .push((e.source_account_id.as_str(), w, e.effective_ts_min_us));
    }

    let weighted_mean = |nbrs: Option<&Vec<(&str, f64, i64)>>, fallback: &[f32; 14]| -> [f32; 14] {
        let Some(list) = nbrs.filter(|v| !v.is_empty()) else {
            return *fallback;
        };
        let mut acc = [0.0f64; 14];
        let mut w_sum = 0.0f64;
        for &(nid, w, _) in list {
            if let Some(zn) = z_map.get(nid) {
                for i in 0..14 {
                    acc[i] += w * (zn[i] as f64);
                }
                w_sum += w;
            }
        }
        if w_sum <= 0.0 {
            return *fallback;
        }
        let mut out = [0.0f32; 14];
        for i in 0..14 {
            out[i] = (acc[i] / w_sum) as f32;
        }
        out
    };

    let mut results = Vec::new();
    for acct in &accounts {
        let self_f = &feat_map[acct];
        let z_self = &z_map[acct];
        let z_in = weighted_mean(in_adj.get(acct.as_str()), z_self);
        let z_out = weighted_mean(out_adj.get(acct.as_str()), z_self);

        let mut z_2hop = [f32::NEG_INFINITY; 14];
        let mut has_2hop = false;
        if let Some(ins) = in_adj.get(acct.as_str()) {
            for &(src, _, t1) in ins {
                if let Some(ins2) = in_adj.get(src) {
                    for &(src2, _, t0) in ins2 {
                        if t0 <= t1 && src2 != acct.as_str() {
                            if let Some(zn) = z_map.get(src2) {
                                has_2hop = true;
                                for i in 0..14 {
                                    z_2hop[i] = z_2hop[i].max(zn[i]);
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(outs) = out_adj.get(acct.as_str()) {
            for &(dst, _, t1) in outs {
                if let Some(outs2) = out_adj.get(dst) {
                    for &(dst2, _, t2) in outs2 {
                        if t2 >= t1 && dst2 != acct.as_str() {
                            if let Some(zn) = z_map.get(dst2) {
                                has_2hop = true;
                                for i in 0..14 {
                                    z_2hop[i] = z_2hop[i].max(zn[i]);
                                }
                            }
                        }
                    }
                }
            }
        }
        if !has_2hop {
            z_2hop = *z_self;
        }

        let mut input_56 = [0.0f32; 56];
        input_56[..14].copy_from_slice(z_self);
        input_56[14..28].copy_from_slice(&z_in);
        input_56[28..42].copy_from_slice(&z_out);
        input_56[42..56].copy_from_slice(&z_2hop);

        let mut nbr_feats = [[0.0f32; 14]; 32];
        let mut edge_feats = [[0.0f32; 4]; 32];
        let mut nbr_mask = [0.0f32; 32];

        let mut inc: Vec<(f64, f32, &str, i64, f32)> = Vec::new();
        let mut t_ref = 0i64;
        if let Some(ins) = in_adj.get(acct.as_str()) {
            for &(src, w, t) in ins {
                t_ref = t_ref.max(t);
                let up = src.to_ascii_uppercase();
                let is_coop = if up.contains("COOP") || up.contains("GRBK") || up.contains("SHBK") { 1.0 } else { 0.0 };
                inc.push((w, 1.0, src, t, is_coop));
            }
        }
        if let Some(outs) = out_adj.get(acct.as_str()) {
            for &(dst, w, t) in outs {
                t_ref = t_ref.max(t);
                let up = dst.to_ascii_uppercase();
                let is_coop = if up.contains("COOP") || up.contains("GRBK") || up.contains("SHBK") { 1.0 } else { 0.0 };
                inc.push((w, -1.0, dst, t, is_coop));
            }
        }
        let incident_edges = inc.len();
        inc.sort_by(|a, b| b.0.total_cmp(&a.0));
        inc.truncate(32);
        if inc.is_empty() {
            nbr_feats[0] = *z_self;
            nbr_mask[0] = 1.0;
        } else {
            for (k, &(w, d_sign, nid, t, is_coop)) in inc.iter().enumerate() {
                if let Some(zn) = z_map.get(nid) {
                    nbr_feats[k] = *zn;
                }
                let dt_sec = ((t_ref - t).abs() as f64) / 1_000_000.0;
                let dt_norm = (dt_sec.ln_1p() / 15.0) as f32;
                edge_feats[k] = [d_sign, ((w / 15.0) as f32).min(1.5), dt_norm, is_coop];
                nbr_mask[k] = 1.0;
            }
        }

        let (eif, gnn, fused, reasons) = score_features_full(
            self_f,
            &input_56,
            z_self,
            &nbr_feats,
            &edge_feats,
            &nbr_mask,
            incident_edges,
            resource_dir,
        )?;
        results.push(MuleScoreRecord {
            score_id: Uuid::now_v7().to_string(),
            account_id: acct.clone(),
            model_version: "eif_v2+lgbm_v1+edge_gatv2_v1_onnx".to_string(),
            eif_anomaly_score: eif,
            gnn_structural_score: gnn,
            fused_risk_score: fused,
            features: self_f.clone(),
            reason_codes: reasons,
            io_disposition: "UNREVIEWED".to_string(),
        });
    }

    results.sort_by(|a, b| b.fused_risk_score.total_cmp(&a.fused_risk_score));
    Ok(results)
}

pub fn score_case_accounts(
    storage: &Storage,
    case_id: &str,
    seed_accounts: &[String],
) -> Result<Vec<MuleScoreRecord>> {
    score_case_accounts_with_resources(storage, case_id, seed_accounts, None)
}

pub fn score_case_accounts_with_resources(
    storage: &Storage,
    case_id: &str,
    seed_accounts: &[String],
    resource_dir: Option<&std::path::Path>,
) -> Result<Vec<MuleScoreRecord>> {
    let edges = load_case_edges(storage, case_id)?;
    let mut stmt = storage
        .conn()
        .prepare("SELECT account_id, account_open_date FROM bank_accounts WHERE case_id = ?1")?;
    let open_dates: HashMap<String, String> = stmt
        .query_map(params![case_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?
        .filter_map(|r| r.ok())
        .filter_map(|(k, v)| v.map(|d| (k, d)))
        .collect();

    let records = score_edges_in_memory_with_resources(&edges, &open_dates, seed_accounts, resource_dir)?;
    storage
        .conn()
        .execute("DELETE FROM mule_scores WHERE case_id = ?1", params![case_id])?;
    let now = Utc::now().to_rfc3339();
    for r in &records {
        storage.conn().execute(
            "INSERT INTO mule_scores (
                score_id, case_id, account_id, model_version, eif_anomaly_score, gnn_structural_score,
                fused_risk_score, features_json, reason_codes_json, io_disposition, scored_at_utc
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                r.score_id,
                case_id,
                r.account_id,
                r.model_version,
                r.eif_anomaly_score,
                r.gnn_structural_score,
                r.fused_risk_score,
                serde_json::to_string(&r.features)?,
                serde_json::to_string(&r.reason_codes)?,
                r.io_disposition,
                now,
            ],
        )?;
    }
    Ok(records)
}

pub fn set_io_disposition(
    storage: &Storage,
    case_id: &str,
    account_id: &str,
    disposition: &str,
    officer_id: &str,
) -> Result<()> {
    if !matches!(
        disposition,
        "UNREVIEWED" | "APPROVED_FREEZE" | "HOLD_WATCH" | "DISMISSED_LEGITIMATE"
    ) {
        return Err(ArthError::Validation(format!("invalid io_disposition: {disposition}")));
    }
    storage.conn().execute(
        "UPDATE mule_scores SET io_disposition = ?1 WHERE case_id = ?2 AND account_id = ?3",
        params![disposition, case_id, account_id],
    )?;
    let payload = serde_json::json!({
        "account_id": account_id,
        "io_disposition": disposition,
    })
    .to_string();
    storage.append_audit_log(
        case_id,
        officer_id,
        "IO_DISPOSITION",
        Some("mule_scores"),
        Some(account_id),
        &payload,
    )?;
    Ok(())
}
