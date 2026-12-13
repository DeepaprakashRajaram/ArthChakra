use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use serde::Deserialize;
use crate::models::{ArthError, Result};
use crate::resources::resolve_resource;

#[derive(Deserialize)]
pub struct FeatureScaler {
    pub means: [f32; 14],
    pub stds: [f32; 14],
}

#[derive(Deserialize)]
struct EifModel {
    sample_size: usize,
    trees: Vec<EifNode>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum EifNode {
    Leaf {
        leaf_size: usize,
    },
    Split {
        n: [f32; 14],
        p: [f32; 14],
        left: Box<EifNode>,
        right: Box<EifNode>,
    },
}

struct LoadedEif {
    scaler: FeatureScaler,
    model: EifModel,
}

static EIF_STATE: OnceLock<LoadedEif> = OnceLock::new();

fn get_eif(resource_dir: Option<&Path>) -> Result<&'static LoadedEif> {
    if let Some(loaded) = EIF_STATE.get() {
        return Ok(loaded);
    }
    let scaler_path = resolve_resource(resource_dir, "models/feature_scaler.json")?;
    let model_path = resolve_resource(resource_dir, "models/eif_model.json")?;
    let scaler: FeatureScaler = serde_json::from_str(&fs::read_to_string(scaler_path)?)?;
    let model: EifModel = serde_json::from_str(&fs::read_to_string(model_path)?)?;
    if model.trees.is_empty() {
        return Err(ArthError::Validation("eif_model.json contains 0 trees".into()));
    }
    let _ = EIF_STATE.set(LoadedEif { scaler, model });
    EIF_STATE
        .get()
        .ok_or_else(|| ArthError::Validation("failed to initialize EIF model".into()))
}

pub fn standardize(raw: &[f32; 14], resource_dir: Option<&Path>) -> Result<[f32; 14]> {
    let loaded = get_eif(resource_dir)?;
    let mut out = [0.0f32; 14];
    for i in 0..14 {
        out[i] = ((raw[i] - loaded.scaler.means[i]) / loaded.scaler.stds[i].max(1e-3)).clamp(-5.0, 5.0);
    }
    Ok(out)
}

fn c_factor(n: usize) -> f64 {
    if n <= 1 {
        0.0
    } else if n == 2 {
        1.0
    } else {
        let nf = n as f64;
        2.0 * ((nf - 1.0).ln() + std::f64::consts::EULER_GAMMA) - (2.0 * (nf - 1.0) / nf)
    }
}

fn path_length(node: &EifNode, x: &[f32; 14], depth: usize) -> f64 {
    match node {
        EifNode::Leaf { leaf_size } => depth as f64 + c_factor(*leaf_size),
        EifNode::Split { n, p, left, right } => {
            let dot: f32 = (0..14).map(|i| (x[i] - p[i]) * n[i]).sum();
            if dot <= 0.0 {
                path_length(left, x, depth + 1)
            } else {
                path_length(right, x, depth + 1)
            }
        }
    }
}

pub fn score_eif_standardized(z: &[f32; 14], resource_dir: Option<&Path>) -> Result<f64> {
    let loaded = get_eif(resource_dir)?;
    let avg_h = loaded
        .model
        .trees
        .iter()
        .map(|t| path_length(t, z, 0))
        .sum::<f64>()
        / loaded.model.trees.len().max(1) as f64;
    let c = c_factor(loaded.model.sample_size).max(1e-6);
    let score = 2.0f64.powf(-avg_h / c).clamp(0.0, 1.0);
    Ok(score)
}
