use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use ndarray::{Array2, Array3};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::TensorRef;
use crate::models::{ArthError, Result};
use crate::resources::resolve_resource;

static ORT_ENV: OnceLock<Environment> = OnceLock::new();
static ORT_GNN_SESSION: OnceLock<Mutex<Session>> = OnceLock::new();
static ORT_GATV2_SESSION: OnceLock<Mutex<Session>> = OnceLock::new();
static ORT_LGBM_SESSION: OnceLock<Mutex<Session>> = OnceLock::new();

pub fn get_ort_env(resource_dir: Option<&Path>) -> Result<&'static Environment> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env);
    }
    let env = if let Some(dylib) = find_onnxruntime_dylib(resource_dir) {
        ort::init_from(dylib)
            .map_err(|e| ArthError::Parse(format!("ort init_from: {e}")))?
            .with_name("arthchakra")
            .with_telemetry(false)
            .build()
            .map_err(|e| ArthError::Parse(format!("ort env build: {e}")))?
    } else {
        ort::init()
            .with_name("arthchakra")
            .with_telemetry(false)
            .build()
            .map_err(|e| ArthError::Parse(format!("ort env build: {e}")))?
    };
    let _ = ORT_ENV.set(env);
    ORT_ENV
        .get()
        .ok_or_else(|| ArthError::Parse("failed to initialize ORT environment".into()))
}

pub fn find_onnxruntime_dylib(resource_dir: Option<&Path>) -> Option<PathBuf> {
    if let Ok(env_p) = std::env::var("ORT_DYLIB_PATH") {
        let p = PathBuf::from(env_p);
        if p.exists() {
            return Some(p);
        }
    }
    let lib_names = [
        "libonnxruntime.so",
        "libonnxruntime.so.1.23",
        "onnxruntime.dll",
        "libonnxruntime.dylib",
    ];
    if let Some(res) = resource_dir {
        for name in lib_names {
            let cand = res.join(name);
            if cand.exists() {
                return Some(cand);
            }
            let cand_m = res.join("models").join(name);
            if cand_m.exists() {
                return Some(cand_m);
            }
        }
    }
    for sys in [
        "/usr/lib/x86_64-linux-gnu/libonnxruntime.so.1.23",
        "/usr/lib/x86_64-linux-gnu/libonnxruntime.so",
        "/usr/lib/libonnxruntime.so",
    ] {
        let p = Path::new(sys);
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    None
}

fn get_gnn_session(resource_dir: Option<&Path>) -> Result<&'static Mutex<Session>> {
    if let Some(s) = ORT_GNN_SESSION.get() {
        return Ok(s);
    }
    let env = get_ort_env(resource_dir)?;
    let model_path = resolve_resource(resource_dir, "models/graphsage_gat_v2.onnx")?;
    let session = Session::builder(env)
        .map_err(|e| ArthError::Parse(format!("ort builder: {e}")))?
        .commit_from_file(model_path)
        .map_err(|e| ArthError::Parse(format!("ort load gnn onnx: {e}")))?;
    let _ = ORT_GNN_SESSION.set(Mutex::new(session));
    ORT_GNN_SESSION
        .get()
        .ok_or_else(|| ArthError::Parse("failed to initialize ORT GNN session".into()))
}

fn get_lgbm_session(resource_dir: Option<&Path>) -> Result<&'static Mutex<Session>> {
    if let Some(s) = ORT_LGBM_SESSION.get() {
        return Ok(s);
    }
    let env = get_ort_env(resource_dir)?;
    let model_path = resolve_resource(resource_dir, "models/lgbm_mule_v1.onnx")?;
    let session = Session::builder(env)
        .map_err(|e| ArthError::Parse(format!("ort builder: {e}")))?
        .commit_from_file(model_path)
        .map_err(|e| ArthError::Parse(format!("ort load lgbm onnx: {e}")))?;
    let _ = ORT_LGBM_SESSION.set(Mutex::new(session));
    ORT_LGBM_SESSION
        .get()
        .ok_or_else(|| ArthError::Parse("failed to initialize ORT LGBM session".into()))
}

pub fn score_gnn_onnx_56(input_56: &[f32; 56], resource_dir: Option<&Path>) -> Result<f64> {
    let sess_mtx = get_gnn_session(resource_dir)?;
    let mut sess = sess_mtx
        .lock()
        .map_err(|_| ArthError::Parse("ort gnn lock poisoned".into()))?;
    let arr = Array2::from_shape_vec((1, 56), input_56.to_vec())
        .map_err(|e| ArthError::Parse(format!("ndarray shape: {e}")))?;
    let tensor_ref = TensorRef::from_array_view(&arr)
        .map_err(|e| ArthError::Parse(format!("ort tensor ref: {e}")))?;
    let outputs = sess
        .run(ort::inputs!["input" => tensor_ref])
        .map_err(|e| ArthError::Parse(format!("ort gnn run: {e}")))?;
    let (_shape, data) = outputs["score"]
        .try_extract_tensor::<f32>()
        .map_err(|e| ArthError::Parse(format!("ort gnn extract: {e}")))?;
    let raw = data
        .first()
        .copied()
        .filter(|v| v.is_finite())
        .ok_or_else(|| ArthError::Parse("GNN ONNX returned empty or non-finite score".into()))?;
    Ok((raw as f64).clamp(0.0, 1.0))
}

fn get_gatv2_session(resource_dir: Option<&Path>) -> Result<&'static Mutex<Session>> {
    if let Some(s) = ORT_GATV2_SESSION.get() {
        return Ok(s);
    }
    let env = get_ort_env(resource_dir)?;
    let model_path = resolve_resource(resource_dir, "models/edge_gatv2_v1.onnx")?;
    let session = Session::builder(env)
        .map_err(|e| ArthError::Parse(format!("ort builder: {e}")))?
        .commit_from_file(model_path)
        .map_err(|e| ArthError::Parse(format!("ort load gatv2 onnx: {e}")))?;
    let _ = ORT_GATV2_SESSION.set(Mutex::new(session));
    ORT_GATV2_SESSION
        .get()
        .ok_or_else(|| ArthError::Parse("failed to initialize ORT GATv2 session".into()))
}

pub fn score_edge_gatv2_onnx(
    node_feats: &[f32; 14],
    nbr_feats: &[[f32; 14]; 32],
    edge_feats: &[[f32; 4]; 32],
    nbr_mask: &[f32; 32],
    resource_dir: Option<&Path>,
) -> Result<f64> {
    let sess_mtx = get_gatv2_session(resource_dir)?;
    let mut sess = sess_mtx
        .lock()
        .map_err(|_| ArthError::Parse("ort gatv2 lock poisoned".into()))?;
    let nf = Array2::from_shape_vec((1, 14), node_feats.to_vec())
        .map_err(|e| ArthError::Parse(format!("nf shape: {e}")))?;
    let nbf_flat: Vec<f32> = nbr_feats.iter().flat_map(|r| r.iter().copied()).collect();
    let nbf = Array3::from_shape_vec((1, 32, 14), nbf_flat)
        .map_err(|e| ArthError::Parse(format!("nbf shape: {e}")))?;
    let ef_flat: Vec<f32> = edge_feats.iter().flat_map(|r| r.iter().copied()).collect();
    let ef = Array3::from_shape_vec((1, 32, 4), ef_flat)
        .map_err(|e| ArthError::Parse(format!("ef shape: {e}")))?;
    let nm = Array2::from_shape_vec((1, 32), nbr_mask.to_vec())
        .map_err(|e| ArthError::Parse(format!("nm shape: {e}")))?;

    let t_nf = TensorRef::from_array_view(&nf).map_err(|e| ArthError::Parse(format!("nf ref: {e}")))?;
    let t_nbf = TensorRef::from_array_view(&nbf).map_err(|e| ArthError::Parse(format!("nbf ref: {e}")))?;
    let t_ef = TensorRef::from_array_view(&ef).map_err(|e| ArthError::Parse(format!("ef ref: {e}")))?;
    let t_nm = TensorRef::from_array_view(&nm).map_err(|e| ArthError::Parse(format!("nm ref: {e}")))?;

    let outputs = sess
        .run(ort::inputs![
            "node_feats" => t_nf,
            "nbr_feats" => t_nbf,
            "edge_feats" => t_ef,
            "nbr_mask" => t_nm
        ])
        .map_err(|e| ArthError::Parse(format!("ort gatv2 run: {e}")))?;
    let (_shape, data) = outputs["score"]
        .try_extract_tensor::<f32>()
        .map_err(|e| ArthError::Parse(format!("ort gatv2 extract: {e}")))?;
    let raw = data
        .first()
        .copied()
        .filter(|v| v.is_finite())
        .ok_or_else(|| ArthError::Parse("GATv2 ONNX returned empty or non-finite score".into()))?;
    Ok((raw as f64).clamp(0.0, 1.0))
}

pub fn score_lgbm_onnx_56(input_56: &[f32; 56], resource_dir: Option<&Path>) -> Result<f64> {
    let sess_mtx = get_lgbm_session(resource_dir)?;
    let mut sess = sess_mtx
        .lock()
        .map_err(|_| ArthError::Parse("ort lgbm lock poisoned".into()))?;
    let arr = Array2::from_shape_vec((1, 56), input_56.to_vec())
        .map_err(|e| ArthError::Parse(format!("ndarray shape: {e}")))?;
    let tensor_ref = TensorRef::from_array_view(&arr)
        .map_err(|e| ArthError::Parse(format!("ort tensor ref: {e}")))?;
    let outputs = sess
        .run(ort::inputs!["input" => tensor_ref])
        .map_err(|e| ArthError::Parse(format!("ort lgbm run: {e}")))?;
    let (_shape, data) = outputs["probabilities"]
        .try_extract_tensor::<f32>()
        .map_err(|e| ArthError::Parse(format!("ort lgbm extract: {e}")))?;
    let raw = data
        .get(1)
        .copied()
        .filter(|v| v.is_finite())
        .ok_or_else(|| ArthError::Parse("LGBM ONNX returned empty or non-finite prob".into()))?;
    Ok((raw as f64).clamp(0.0, 1.0))
}
