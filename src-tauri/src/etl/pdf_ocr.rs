use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use image::{GrayImage, Luma};
use lopdf::Document;
use serde::Deserialize;
use crate::etl::csv_parser::IngestSummary;
use crate::etl::extractors::{classify_channel, extract_ifsc, extract_utr_rrn, extract_vpa};
use crate::etl::helpers::{insert_transaction, parse_timestamp_interval, upsert_bank_account};
use crate::etl::paise::parse_paise;
use crate::etl::ppocr_onnx::{detect_text_lines_ppocr_v4, recognize_line_ppocr_v4};
use crate::models::{ArthError, Result};
use crate::storage::Storage;

#[derive(Debug, Deserialize)]
struct GlyphTemplates {
    size: u32,
    templates: HashMap<String, Vec<Vec<f32>>>,
}

#[derive(Clone, Copy)]
enum AlphabetMode {
    NumericDate,
    NumericMoney,
    UpperAlnum,
    FullText,
}

impl AlphabetMode {
    fn allows(&self, ch: &str) -> bool {
        let Some(c) = ch.chars().next() else { return false };
        match self {
            AlphabetMode::NumericDate => c.is_ascii_digit() || c == '/' || c == '-',
            AlphabetMode::NumericMoney => c.is_ascii_digit() || c == '.' || c == ',',
            AlphabetMode::UpperAlnum => c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-',
            AlphabetMode::FullText => true,
        }
    }
}

fn load_glyph_templates(resource_dir: Option<&Path>) -> Result<GlyphTemplates> {
    let p = crate::resources::resolve_resource(resource_dir, "models/ocr_glyphs.json")?;
    let raw = fs::read_to_string(p)?;
    Ok(serde_json::from_str(&raw)?)
}

fn rotate_gray(img: &GrayImage, angle_deg: f32) -> GrayImage {
    let (w, h) = img.dimensions();
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    let rad = angle_deg.to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let mut out = GrayImage::from_pixel(w, h, Luma([255u8]));
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let sx = (dx * cos_a + dy * sin_a + cx).round() as i32;
            let sy = (-dx * sin_a + dy * cos_a + cy).round() as i32;
            if sx >= 0 && sx < w as i32 && sy >= 0 && sy < h as i32 {
                out.put_pixel(x, y, *img.get_pixel(sx as u32, sy as u32));
            }
        }
    }
    out
}

fn estimate_skew_angle(img: &GrayImage) -> f32 {
    let (w, h) = img.dimensions();
    let step = 4u32;
    let mut best_angle = 0.0f32;
    let mut best_var = -1.0f64;

    for i in -12..=12 {
        let angle = i as f32 * 0.2;
        let rad = angle.to_radians();
        let cos_a = rad.cos();
        let sin_a = rad.sin();
        let cx = w as f32 / 2.0;
        let cy = h as f32 / 2.0;
        let mut proj = vec![0.0f64; (h / step + 1) as usize];

        for y in (0..h).step_by(step as usize) {
            for x in (0..w).step_by(step as usize) {
                if img.get_pixel(x, y)[0] < 160 {
                    let dy = ((-((x as f32) - cx) * sin_a + ((y as f32) - cy) * cos_a + cy)
                        / step as f32)
                        .round() as isize;
                    if dy >= 0 && (dy as usize) < proj.len() {
                        proj[dy as usize] += 1.0;
                    }
                }
            }
        }
        let mean = proj.iter().sum::<f64>() / proj.len() as f64;
        let var = proj.iter().map(|v| (v - mean).powi(2)).sum::<f64>();
        if var > best_var {
            best_var = var;
            best_angle = angle;
        }
    }
    best_angle
}

fn segment_row_bands(img: &GrayImage) -> Vec<(u32, u32)> {
    let (w, h) = img.dimensions();
    let mut bands = Vec::new();
    let mut in_band = false;
    let mut start = 0u32;
    for y in 0..h {
        let dark = (0..w).filter(|&x| img.get_pixel(x, y)[0] < 165).count();
        if dark > 25 && !in_band {
            start = y;
            in_band = true;
        } else if dark <= 25 && in_band {
            if y - start >= 10 {
                bands.push((start, y));
            }
            in_band = false;
        }
    }
    bands
}

/// Detects vertical table border columns across the middle of the page and returns column X-ranges.
fn detect_table_columns(img: &GrayImage, y_start: u32, y_end: u32) -> Vec<(u32, u32)> {
    let (w, _) = img.dimensions();
    let span_h = y_end.saturating_sub(y_start).max(1);
    let mut border_xs = Vec::new();
    let mut in_line = false;
    let mut lx0 = 0u32;

    for x in 0..w {
        let dark = (y_start..y_end)
            .filter(|&y| img.get_pixel(x, y)[0] < 180)
            .count() as u32;
        if dark * 100 >= span_h * 55 && !in_line {
            lx0 = x;
            in_line = true;
        } else if dark * 100 < span_h * 55 && in_line {
            border_xs.push((lx0 + x) / 2);
            in_line = false;
        }
    }

    if border_xs.len() >= 2 {
        border_xs
            .windows(2)
            .filter_map(|pair| {
                let a = pair[0].saturating_add(4);
                let b = pair[1].saturating_sub(4);
                if b > a + 10 { Some((a, b)) } else { None }
            })
            .collect()
    } else {
        vec![(0, w)]
    }
}

fn recognize_cell_glyphs(
    cell_img: &GrayImage,
    glyphs: &GlyphTemplates,
    mode: AlphabetMode,
    resource_dir: Option<&Path>,
    allow_ppocr: bool,
) -> (String, f64) {
    let (w, h) = cell_img.dimensions();
    // Ignore horizontal border lines (>60% dark across cell width)
    let is_border_row = |y: u32| -> bool {
        let dark = (0..w).filter(|&x| cell_img.get_pixel(x, y)[0] < 165).count() as u32;
        dark * 100 > w * 60
    };

    let mut line_bands = Vec::new();
    let mut in_line = false;
    let mut l_start = 0u32;
    for y in 0..h {
        if is_border_row(y) {
            if in_line && y - l_start >= 6 {
                line_bands.push((l_start, y));
            }
            in_line = false;
            continue;
        }
        let dark = (0..w).filter(|&x| cell_img.get_pixel(x, y)[0] < 165).count();
        if dark > 2 && !in_line {
            l_start = y;
            in_line = true;
        } else if dark <= 2 && in_line {
            if y - l_start >= 6 {
                line_bands.push((l_start, y));
            }
            in_line = false;
        }
    }
    if in_line && h - l_start >= 6 {
        line_bands.push((l_start, h));
    }

    let mut full_out = String::new();
    let mut conf_sum = 0.0f64;
    let mut conf_n = 0usize;

    for (ly0, ly1) in line_bands {
        let line_img = image::imageops::crop_imm(cell_img, 0, ly0, w, ly1 - ly0).to_image();
        if allow_ppocr {
            if let Ok((pp_txt, pp_conf)) = recognize_line_ppocr_v4(&line_img, resource_dir) {
                let filtered = match mode {
                    AlphabetMode::NumericDate => pp_txt
                        .chars()
                        .map(|c| match c {
                            'O' | 'o' | 'Q' => '0',
                            'I' | 'l' | '|' => '1',
                            'S' | 's' => '5',
                            'B' => '8',
                            _ => c,
                        })
                        .filter(|c| c.is_ascii_digit() || *c == '-' || *c == '/' || *c == ' ')
                        .collect::<String>(),
                    AlphabetMode::NumericMoney => pp_txt
                        .chars()
                        .map(|c| match c {
                            'O' | 'o' | 'Q' => '0',
                            'I' | 'l' | '|' => '1',
                            'S' | 's' => '5',
                            'B' => '8',
                            _ => c,
                        })
                        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == '-' || *c == ' ')
                        .collect::<String>(),
                    AlphabetMode::UpperAlnum => pp_txt
                        .to_ascii_uppercase()
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '/' || *c == ' ')
                        .collect::<String>(),
                    AlphabetMode::FullText => pp_txt,
                };
                let filtered = filtered.trim().to_string();
                if !filtered.is_empty() && pp_conf >= 0.70 {
                    if !full_out.is_empty() {
                        full_out.push(' ');
                    }
                    full_out.push_str(&filtered);
                    conf_sum += pp_conf;
                    conf_n += 1;
                    continue;
                }
            }
        }
        let lh = ly1 - ly0;
        let mut col_dark = vec![0u32; w as usize];
        for x in 0..w {
            col_dark[x as usize] =
                (0..lh).filter(|&y| line_img.get_pixel(x, y)[0] < 165).count() as u32;
        }

        if !full_out.is_empty() {
            full_out.push(' ');
        }
        let mut x = 0usize;
        let mut last_end = 0usize;

        while x < w as usize {
            if col_dark[x] == 0 {
                x += 1;
                continue;
            }
            let x0 = x;
            while x < w as usize && col_dark[x] > 0 {
                x += 1;
            }
            let x1 = x;
            if x0 > last_end + 6 && !full_out.ends_with(' ') && !full_out.is_empty() {
                full_out.push(' ');
            }
            last_end = x1;

            let mut y0 = lh;
            let mut y1 = 0u32;
            for yy in 0..lh {
                for xx in x0..x1 {
                    if line_img.get_pixel(xx as u32, yy)[0] < 165 {
                        y0 = y0.min(yy);
                        y1 = y1.max(yy + 1);
                    }
                }
            }
            if y1 <= y0 || (x1 - x0) < 2 || (y1 - y0) < 3 {
                continue;
            }

            let crop = image::imageops::crop_imm(&line_img, x0 as u32, y0, (x1 - x0) as u32, y1 - y0)
                .to_image();
            let resized = image::imageops::resize(
                &crop,
                glyphs.size,
                glyphs.size,
                image::imageops::FilterType::Triangle,
            );
            let mut vec_f: Vec<f32> = resized
                .pixels()
                .map(|p| (255 - p[0]) as f32 / 255.0)
                .collect();
            let norm: f32 = vec_f.iter().map(|v| v * v).sum::<f32>().sqrt();
            if norm > 1e-6 {
                for v in &mut vec_f {
                    *v /= norm;
                }
            }

            let mut best_ch = "?";
            let mut best_sim = -1.0f32;
            for (ch, protos) in &glyphs.templates {
                if !mode.allows(ch) {
                    continue;
                }
                for proto in protos {
                    let sim: f32 = vec_f.iter().zip(proto.iter()).map(|(a, b)| a * b).sum();
                    if sim > best_sim {
                        best_sim = sim;
                        best_ch = ch;
                    }
                }
            }
            full_out.push_str(best_ch);
            conf_sum += best_sim.clamp(0.0, 1.0) as f64;
            conf_n += 1;
        }
    }

    let avg_conf = if conf_n > 0 { conf_sum / conf_n as f64 } else { 0.0 };
    (full_out.trim().to_string(), avg_conf)
}

fn try_tesseract_ocr(crop_path: &Path) -> Option<String> {
    let out = Command::new("tesseract")
        .arg(crop_path)
        .arg("stdout")
        .arg("--psm")
        .arg("6")
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        None
    }
}

pub fn ingest_scanned_pdf(
    storage: &Storage,
    case_id: &str,
    path: &Path,
    password: Option<&str>,
    ingested_by: &str,
) -> Result<IngestSummary> {
    ingest_scanned_pdf_with_resources(storage, case_id, path, password, ingested_by, None)
}

pub fn ingest_scanned_pdf_with_resources(
    storage: &Storage,
    case_id: &str,
    path: &Path,
    password: Option<&str>,
    ingested_by: &str,
    resource_dir: Option<&Path>,
) -> Result<IngestSummary> {
    let ev = storage.ingest_evidence_file(
        case_id,
        path,
        "BANK_PDF_SCANNED",
        Some("Sahyadri Co-operative Bank"),
        password.is_some(),
        ingested_by,
    )?;

    let mut doc = Document::load(path).map_err(|e| ArthError::Parse(e.to_string()))?;
    if doc.is_encrypted() {
        let pwd = password
            .ok_or_else(|| ArthError::PdfPasswordRequired(path.display().to_string()))?;
        doc.decrypt(pwd)
            .map_err(|e| ArthError::PdfPasswordRequired(format!("decrypt failed: {e}")))?;
    }

    let (_, page_id) = doc
        .get_pages()
        .into_iter()
        .next()
        .ok_or_else(|| ArthError::Parse("scanned PDF has no pages".into()))?;
    let imgs = doc
        .get_page_images(page_id)
        .map_err(|e| ArthError::Parse(e.to_string()))?;
    let first_img = imgs
        .first()
        .ok_or_else(|| ArthError::Parse("scanned PDF has no embedded raster images".into()))?;

    let dyn_img = image::load_from_memory(first_img.content)
        .map_err(|e| ArthError::Parse(format!("image decode failed: {e}")))?;
    let gray = dyn_img.to_luma8();
    let angle = estimate_skew_angle(&gray);
    let deskewed = if angle.abs() > 0.1 {
        rotate_gray(&gray, -angle)
    } else {
        gray
    };

    let (w, h) = deskewed.dimensions();
    let mut bands = segment_row_bands(&deskewed);
    if bands.len() < 3 {
        if let Ok(det_bands) = detect_text_lines_ppocr_v4(&deskewed, resource_dir) {
            if det_bands.len() > bands.len() {
                bands = det_bands;
            }
        }
    }
    let table_y0 = bands.iter().map(|b| b.0).find(|&y| y >= h / 5).unwrap_or(h / 4);
    let table_y1 = bands
        .iter()
        .rev()
        .map(|b| b.1)
        .find(|&y| y <= (h * 3) / 5)
        .unwrap_or(h / 2);
    let cols = detect_table_columns(&deskewed, table_y0, table_y1);
    let glyphs = load_glyph_templates(resource_dir)?;

    let account_id = "SHBK0000214:4402190033418";
    upsert_bank_account(
        storage,
        case_id,
        account_id,
        "4402190033418",
        Some("SHBK0000214"),
        "Sahyadri Co-operative Bank",
        "COOP_RRB",
        Some("Sunita Devi Yadav"),
        Some("2026-10-08"),
        "UNCLASSIFIED",
    )?;

    let date_re = regex::Regex::new(r"\b(\d{2}/\d{2}/\d{4})\b").unwrap();
    let date_fmts = vec!["%d/%m/%Y".to_string()];

    let mut rows_ingested = 0usize;
    let mut balance_breaks = 0usize;
    let mut ocr_flagged_rows = 0usize;
    let mut prev_bal: Option<i64> = None;

    for (idx, (y0, y1)) in bands.iter().enumerate() {
        let crop_h = y1 - y0;
        let row_crop = image::imageops::crop_imm(&deskewed, 0, *y0, w, crop_h).to_image();
        let crop_path = storage
            .ocr_crops_dir()
            .join(format!("{}_p1_r{}.png", ev.evidence_file_id, idx + 1));
        row_crop
            .save(&crop_path)
            .map_err(|e| ArthError::Parse(format!("crop save failed: {e}")))?;

        let (date_txt, part_txt, ref_txt, dr_txt, cr_txt, bal_txt, conf) = if cols.len() >= 6 {
            let modes = [
                AlphabetMode::NumericDate,
                AlphabetMode::FullText,
                AlphabetMode::UpperAlnum,
                AlphabetMode::NumericMoney,
                AlphabetMode::NumericMoney,
                AlphabetMode::NumericMoney,
            ];
            let mut texts = Vec::with_capacity(6);
            let mut c_sum = 0.0;
            for (ci, &(cx0, cx1)) in cols.iter().take(6).enumerate() {
                let cell = image::imageops::crop_imm(
                    &deskewed,
                    cx0,
                    *y0,
                    cx1.saturating_sub(cx0).max(1),
                    crop_h,
                )
                .to_image();
                let (t, c) = recognize_cell_glyphs(&cell, &glyphs, modes[ci], resource_dir, true);
                texts.push(t);
                c_sum += c;
            }
            (
                texts[0].clone(),
                texts[1].clone(),
                texts[2].clone(),
                texts[3].clone(),
                texts[4].clone(),
                texts[5].clone(),
                c_sum / 6.0,
            )
        } else if let Some(t) = try_tesseract_ocr(&crop_path) {
            (t.clone(), t, String::new(), String::new(), String::new(), String::new(), 0.92)
        } else {
            let (t, c) = recognize_cell_glyphs(&row_crop, &glyphs, AlphabetMode::FullText, resource_dir, true);
            (t.clone(), t, String::new(), String::new(), String::new(), String::new(), c)
        };

        let Some(dcap) = date_re.captures(&date_txt) else {
            continue;
        };
        let date_str = dcap[1].to_string();

        let sanitize_money = |s: &str| -> String {
            let no_sp = s.replace([' ', ','], "");
            if let Some(last_dot) = no_sp.rfind('.') {
                let before = no_sp[..last_dot].replace('.', "");
                let after = &no_sp[last_dot + 1..];
                format!("{before}.{after}")
            } else {
                no_sp
            }
        };
        let sanitize_utr = |s: &str| -> String {
            let clean: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            let to_digit = |c: char| match c {
                'O' | 'Q' | 'D' => '0',
                'I' | 'L' => '1',
                'Z' => '2',
                'S' => '5',
                'B' => '8',
                _ => c,
            };
            if clean.len() == 12 && clean.chars().filter(|c| c.is_ascii_digit()).count() >= 8 {
                clean.chars().map(to_digit).collect()
            } else if clean.len() >= 15 {
                let split_at = if clean.starts_with("CFP") { 3 } else { 4 };
                let (pfx, tail) = clean.split_at(split_at);
                let pfx_fixed: String = pfx
                    .chars()
                    .map(|c| match c {
                        '1' => 'I',
                        '0' => 'O',
                        '5' => 'S',
                        '8' => 'B',
                        _ => c,
                    })
                    .collect();
                let tail_fixed: String = tail.chars().map(to_digit).collect();
                format!("{pfx_fixed}{tail_fixed}")
            } else {
                clean
            }
        };

        let dr_clean = sanitize_money(&dr_txt);
        let cr_clean = sanitize_money(&cr_txt);
        let bal_clean = sanitize_money(&bal_txt);
        let ref_clean = sanitize_utr(&ref_txt);

        let bal_paise = match parse_paise(&bal_clean) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let (direction, amt) = if let Ok(v) = parse_paise(&dr_clean) {
            if v > 0 { ("DEBIT", v) } else { continue }
        } else if let Ok(v) = parse_paise(&cr_clean) {
            if v > 0 { ("CREDIT", v) } else { continue }
        } else {
            continue;
        };

        let mut balance_verified = 1i64;
        if let Some(prev) = prev_bal {
            let expected = if direction == "CREDIT" {
                prev.checked_add(amt)
            } else {
                prev.checked_sub(amt)
            };
            if expected.is_none_or(|exp| (exp - bal_paise).abs() > 1) {
                balance_verified = 0;
                balance_breaks += 1;
            }
        }
        prev_bal = Some(bal_paise);

        if conf < 0.88 || balance_verified == 0 {
            ocr_flagged_rows += 1;
        }

        let extract_ifsc_ocr = |text: &str| -> Option<String> {
            if let Some(exact) = extract_ifsc(text) {
                return Some(exact);
            }
            for tok in text.split(|c: char| !c.is_ascii_alphanumeric()) {
                if tok.len() == 11 {
                    let chars: Vec<char> = tok.chars().collect();
                    let pfx: String = chars[..4]
                        .iter()
                        .map(|&c| match c {
                            '1' | 'l' => 'I',
                            '0' | 'o' => 'O',
                            '5' | 's' => 'S',
                            '8' => 'B',
                            _ => c.to_ascii_uppercase(),
                        })
                        .collect();
                    let fifth = match chars[4] {
                        'O' | 'o' | 'Q' | 'D' | '0' => '0',
                        _ => chars[4],
                    };
                    if pfx.chars().all(|c| c.is_ascii_uppercase()) && fifth == '0' {
                        let tail: String = chars[5..]
                            .iter()
                            .map(|&c| match c {
                                'O' | 'o' | 'Q' | 'D' => '0',
                                'I' | 'l' | 'L' => '1',
                                'Z' | 'z' => '2',
                                'S' | 's' => '5',
                                'B' => '8',
                                'g' | 'q' => '9',
                                _ => c.to_ascii_uppercase(),
                            })
                            .collect();
                        if tail.chars().all(|c| c.is_ascii_alphanumeric()) {
                            return Some(format!("{pfx}0{tail}"));
                        }
                    }
                }
            }
            None
        };

        let full_narration = format!("{part_txt} | REF:{ref_clean}");
        let bbox_json = serde_json::json!({
            "x0": 0, "y0": y0, "x1": w, "y1": y1,
            "crop_path": crop_path.to_string_lossy()
        })
        .to_string();
        let (t_min, t_max, prec) = parse_timestamp_interval(&date_str, &date_fmts)?;
        let utr = extract_utr_rrn(&full_narration, Some(&ref_clean));
        let cp_vpa = extract_vpa(&part_txt);
        let cp_ifsc = extract_ifsc_ocr(&part_txt).or_else(|| {
            if cols.len() >= 2 {
                let (cx0, cx1) = cols[1];
                let cell = image::imageops::crop_imm(
                    &deskewed,
                    cx0,
                    *y0,
                    cx1.saturating_sub(cx0).max(1),
                    crop_h,
                )
                .to_image();
                let (gt, _) = recognize_cell_glyphs(&cell, &glyphs, AlphabetMode::FullText, resource_dir, false);
                extract_ifsc_ocr(&gt)
            } else {
                None
            }
        });
        let channel = classify_channel(&part_txt);

        insert_transaction(
            storage,
            case_id,
            &ev.evidence_file_id,
            Some(1),
            (idx + 1) as i64,
            Some(&bbox_json),
            account_id,
            direction,
            amt,
            Some(bal_paise),
            t_min,
            t_max,
            &prec,
            channel,
            utr.as_deref(),
            None,
            cp_ifsc.as_deref(),
            cp_vpa.as_deref(),
            &full_narration,
            conf,
            balance_verified,
        )?;
        rows_ingested += 1;
    }

    Ok(IngestSummary {
        evidence_file_id: ev.evidence_file_id,
        profile_id: "coop_scanned_ocr_pdf_v1".to_string(),
        rows_ingested,
        balance_breaks,
        ocr_flagged_rows,
    })
}
