use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use crate::models::{ArthError, Result};

pub fn sha256_file_hex(path: &Path) -> Result<(String, i64)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    let mut total: i64 = 0;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total
            .checked_add(n as i64)
            .ok_or_else(|| ArthError::Validation("file size overflow".into()))?;
    }
    Ok((hex_encode(&hasher.finalize()), total))
}

pub fn sha256_str_hex(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for p in parts {
        hasher.update(p.as_bytes());
    }
    hex_encode(&hasher.finalize())
}

/// Streams `src` once into a temporary file inside `vault_dir` while computing its SHA-256,
/// sets read-only permissions, and atomically renames it to `evidence_vault/<sha256_hex>`.
/// If `dest` already exists, verifies its SHA-256 matches before returning.
pub fn stream_to_readonly_vault(src: &Path, vault_dir: &Path) -> Result<(String, i64, String)> {
    fs::create_dir_all(vault_dir)?;
    let tmp_path = vault_dir.join(format!(".tmp_{}", Uuid::now_v7()));

    let res = (|| -> Result<(String, i64, String)> {
        let mut in_file = File::open(src)?;
        let mut out_file = File::create(&tmp_path)?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        let mut total: i64 = 0;

        loop {
            let n = in_file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            out_file.write_all(&buf[..n])?;
            total = total
                .checked_add(n as i64)
                .ok_or_else(|| ArthError::Validation("file size overflow".into()))?;
        }
        out_file.sync_all()?;
        drop(out_file);

        let sha256_hex = hex_encode(&hasher.finalize());
        let dest = vault_dir.join(&sha256_hex);

        if dest.exists() {
            let (existing_sha, _) = sha256_file_hex(&dest)?;
            let _ = fs::remove_file(&tmp_path);
            if existing_sha != sha256_hex {
                return Err(ArthError::AuditChainBroken(format!(
                    "existing vault object {sha256_hex} failed SHA-256 verification"
                )));
            }
        } else {
            let mut perms = fs::metadata(&tmp_path)?.permissions();
            perms.set_readonly(true);
            fs::set_permissions(&tmp_path, perms)?;
            fs::rename(&tmp_path, &dest)?;
        }

        Ok((sha256_hex.clone(), total, format!("evidence_vault/{sha256_hex}")))
    })();

    if res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    res
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}
