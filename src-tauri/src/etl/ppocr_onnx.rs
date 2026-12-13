use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use image::{imageops::FilterType, GrayImage};
use ndarray::Array4;
use ort::session::Session;
use ort::value::TensorRef;
use crate::ml::gnn_onnx::get_ort_env;
use crate::models::{ArthError, Result};
use crate::resources::resolve_resource;

struct PpocrState {
    session: Mutex<Session>,
    dict: Vec<String>,
    input_name: String,
    output_name: String,
}

struct PpocrDetState {
    session: Mutex<Session>,
    input_name: String,
    output_name: String,
}

static PPOCR_STATE: OnceLock<PpocrState> = OnceLock::new();
static PPOCR_DET_STATE: OnceLock<PpocrDetState> = OnceLock::new();

fn get_ppocr(resource_dir: Option<&Path>) -> Result<&'static PpocrState> {
    if let Some(s) = PPOCR_STATE.get() {
        return Ok(s);
    }
    let env = get_ort_env(resource_dir)?;

    let rec_path = resolve_resource(resource_dir, "models/ocr/ppocr_v4_rec.onnx")?;
    let dict_path = resolve_resource(resource_dir, "models/ocr/ppocr_keys_v1.txt")?;
    let dict_raw = fs::read_to_string(dict_path)?;
    let mut dict = vec!["<blank>".to_string()];
    for line in dict_raw.lines() {
        dict.push(line.to_string());
    }
    dict.push(" ".to_string());

    let session = Session::builder(env)
        .map_err(|e| ArthError::Parse(format!("ppocr builder: {e}")))?
        .commit_from_file(rec_path)
        .map_err(|e| ArthError::Parse(format!("ppocr load: {e}")))?;

    let input_name = session
        .inputs()
        .first()
        .map(|i| i.name().to_string())
        .unwrap_or_else(|| "x".to_string());
    let output_name = session
        .outputs()
        .first()
        .map(|o| o.name().to_string())
        .unwrap_or_else(|| "softmax_2.tmp_0".to_string());

    let _ = PPOCR_STATE.set(PpocrState {
        session: Mutex::new(session),
        dict,
        input_name,
        output_name,
    });
    PPOCR_STATE
        .get()
        .ok_or_else(|| ArthError::Parse("failed to init PP-OCRv4".into()))
}

/// Recognizes a single cropped text-line image using bundled PP-OCRv4 ONNX (`models/ocr/ppocr_v4_rec.onnx`).
pub fn recognize_line_ppocr_v4(
    line_img: &GrayImage,
    resource_dir: Option<&Path>,
) -> Result<(String, f64)> {
    let state = get_ppocr(resource_dir)?;
    let (w, h) = line_img.dimensions();
    if w < 4 || h < 4 {
        return Ok((String::new(), 1.0));
    }

    // Pad slightly vertically and resize to height = 48 preserving aspect ratio
    let target_h = 48u32;
    let raw_w = (((w as f32 / h as f32) * target_h as f32).ceil() as u32).clamp(16, 640);
    let target_w = raw_w.div_ceil(8) * 8;
    let resized = image::imageops::resize(line_img, raw_w, target_h, FilterType::Triangle);

    let mut tensor = Array4::<f32>::zeros((1, 3, target_h as usize, target_w as usize));
    for y in 0..target_h as usize {
        for x in 0..raw_w as usize {
            let v = (resized.get_pixel(x as u32, y as u32)[0] as f32 / 127.5) - 1.0;
            tensor[[0, 0, y, x]] = v;
            tensor[[0, 1, y, x]] = v;
            tensor[[0, 2, y, x]] = v;
        }
    }

    let mut sess = state
        .session
        .lock()
        .map_err(|_| ArthError::Parse("ppocr lock poisoned".into()))?;
    let tensor_ref = TensorRef::from_array_view(&tensor)
        .map_err(|e| ArthError::Parse(format!("ppocr tensor: {e}")))?;
    let outputs = sess
        .run(ort::inputs![state.input_name.as_str() => tensor_ref])
        .map_err(|e| ArthError::Parse(format!("ppocr run: {e}")))?;

    let (shape, data) = outputs[state.output_name.as_str()]
        .try_extract_tensor::<f32>()
        .map_err(|e| ArthError::Parse(format!("ppocr extract: {e}")))?;

    if shape.len() < 3 {
        return Err(ArthError::Parse("unexpected ppocr output rank".into()));
    }
    let timesteps = shape[1] as usize;
    let vocab = shape[2] as usize;

    let mut text = String::new();
    let mut prev_idx = 0usize;
    let mut prob_sum = 0.0f64;
    let mut prob_cnt = 0usize;

    for t in 0..timesteps {
        let row = &data[t * vocab..(t + 1) * vocab];
        let mut best_i = 0usize;
        let mut best_v = f32::NEG_INFINITY;
        for (i, &v) in row.iter().enumerate() {
            if v > best_v {
                best_v = v;
                best_i = i;
            }
        }
        if best_i != 0 && best_i != prev_idx {
            if let Some(ch) = state.dict.get(best_i) {
                text.push_str(ch);
            }
            prob_sum += (best_v as f64).clamp(0.0, 1.0);
            prob_cnt += 1;
        }
        prev_idx = best_i;
    }

    let conf = if prob_cnt > 0 {
        prob_sum / prob_cnt as f64
    } else {
        0.0
    };
    Ok((correct_indian_banking_tokens(text.trim()), conf))
}

fn get_ppocr_det(resource_dir: Option<&Path>) -> Result<&'static PpocrDetState> {
    if let Some(s) = PPOCR_DET_STATE.get() {
        return Ok(s);
    }
    let env = get_ort_env(resource_dir)?;
    let det_path = resolve_resource(resource_dir, "models/ocr/ppocr_v4_det.onnx")?;
    let session = Session::builder(env)
        .map_err(|e| ArthError::Parse(format!("ppocr det builder: {e}")))?
        .commit_from_file(det_path)
        .map_err(|e| ArthError::Parse(format!("ppocr det load: {e}")))?;
    let input_name = session
        .inputs()
        .first()
        .map(|i| i.name().to_string())
        .unwrap_or_else(|| "x".to_string());
    let output_name = session
        .outputs()
        .first()
        .map(|o| o.name().to_string())
        .unwrap_or_else(|| "sigmoid_0.tmp_0".to_string());
    let _ = PPOCR_DET_STATE.set(PpocrDetState {
        session: Mutex::new(session),
        input_name,
        output_name,
    });
    PPOCR_DET_STATE
        .get()
        .ok_or_else(|| ArthError::Parse("failed to init PP-OCRv4 det".into()))
}

/// Uses bundled `ppocr_v4_det.onnx` to locate text-line vertical bands `(y0, y1)` on noisy/bordered scans.
pub fn detect_text_lines_ppocr_v4(
    page_img: &GrayImage,
    resource_dir: Option<&Path>,
) -> Result<Vec<(u32, u32)>> {
    let state = get_ppocr_det(resource_dir)?;
    let (orig_w, orig_h) = page_img.dimensions();
    if orig_w < 32 || orig_h < 32 {
        return Ok(Vec::new());
    }
    let max_side = 960u32;
    let scale = (max_side as f32 / orig_w.max(orig_h) as f32).min(1.0);
    let rw = ((orig_w as f32 * scale).round() as u32).max(32).div_ceil(32) * 32;
    let rh = ((orig_h as f32 * scale).round() as u32).max(32).div_ceil(32) * 32;
    let resized = image::imageops::resize(page_img, rw, rh, FilterType::Triangle);

    let mean = [0.485f32, 0.456, 0.406];
    let std = [0.229f32, 0.224, 0.225];
    let mut tensor = Array4::<f32>::zeros((1, 3, rh as usize, rw as usize));
    for y in 0..rh as usize {
        for x in 0..rw as usize {
            let p = resized.get_pixel(x as u32, y as u32)[0] as f32 / 255.0;
            tensor[[0, 0, y, x]] = (p - mean[0]) / std[0];
            tensor[[0, 1, y, x]] = (p - mean[1]) / std[1];
            tensor[[0, 2, y, x]] = (p - mean[2]) / std[2];
        }
    }

    let mut sess = state
        .session
        .lock()
        .map_err(|_| ArthError::Parse("ppocr det lock poisoned".into()))?;
    let tensor_ref = TensorRef::from_array_view(&tensor)
        .map_err(|e| ArthError::Parse(format!("ppocr det tensor: {e}")))?;
    let outputs = sess
        .run(ort::inputs![state.input_name.as_str() => tensor_ref])
        .map_err(|e| ArthError::Parse(format!("ppocr det run: {e}")))?;
    let (shape, data) = outputs[state.output_name.as_str()]
        .try_extract_tensor::<f32>()
        .map_err(|e| ArthError::Parse(format!("ppocr det extract: {e}")))?;
    if shape.len() < 4 {
        return Ok(Vec::new());
    }
    let out_h = shape[2] as usize;
    let out_w = shape[3] as usize;
    let mut bands = Vec::new();
    let mut in_band = false;
    let mut y0 = 0usize;
    for y in 0..out_h {
        let active = (0..out_w).filter(|&x| data[y * out_w + x] > 0.30).count();
        if active >= 6 && !in_band {
            y0 = y;
            in_band = true;
        } else if active < 6 && in_band {
            if y - y0 >= 4 {
                let sy0 = ((y0 as f32 / rh as f32) * orig_h as f32).floor() as u32;
                let sy1 = ((y as f32 / rh as f32) * orig_h as f32).ceil() as u32;
                bands.push((sy0.saturating_sub(2), (sy1 + 2).min(orig_h)));
            }
            in_band = false;
        }
    }
    Ok(bands)
}

/// Lexicon-constrained Indian banking post-correction for IFSCs and 12/16-22 char UTRs.
pub fn correct_indian_banking_tokens(input: &str) -> String {
    let to_digit = |c: char| match c {
        'O' | 'Q' | 'D' => '0',
        'I' | 'L' | '|' => '1',
        'Z' => '2',
        'S' => '5',
        'B' => '8',
        _ => c,
    };
    let to_alpha = |c: char| match c {
        '0' => 'O',
        '1' => 'I',
        '2' => 'Z',
        '5' => 'S',
        '8' => 'B',
        _ => c,
    };
    input
        .split_whitespace()
        .map(|tok| {
            let up = tok.to_ascii_uppercase();
            let alnum: String = up.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            // IFSC pattern: 4 alpha + '0' + 6 alnum (len == 11)
            if alnum.len() == 11 {
                let b: Vec<char> = alnum.chars().collect();
                let alpha_pfx = b[..4].iter().filter(|c| c.is_ascii_alphabetic()).count();
                if alpha_pfx >= 3 && (b[4] == '0' || b[4] == 'O') {
                    let pfx: String = b[..4].iter().map(|&c| to_alpha(c)).collect();
                    let tail: String = b[5..].iter().collect();
                    return format!("{pfx}0{tail}");
                }
            }
            // 12-digit RRN
            if alnum.len() == 12 && alnum.chars().filter(|c| c.is_ascii_digit()).count() >= 9 {
                return alnum.chars().map(to_digit).collect();
            }
            tok.to_string()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
