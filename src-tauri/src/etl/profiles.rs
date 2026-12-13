use std::fs;
use std::path::Path;
use serde::Deserialize;
use crate::models::Result;

#[derive(Debug, Clone, Deserialize)]
pub struct BankProfileFile {
    pub profile: ProfileMeta,
    pub columns: Option<ColumnMapping>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProfileMeta {
    pub id: String,
    pub source_type: String,
    pub bank_name: String,
    pub bank_tier: String,
    pub ifsc_prefix: Option<String>,
    pub header_markers: Vec<String>,
    pub date_formats: Vec<String>,
    pub date_precision: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ColumnMapping {
    pub date: Option<String>,
    pub narration: Option<String>,
    pub ref_col: Option<String>,
    pub debit: Option<String>,
    pub credit: Option<String>,
    pub drcr_flag: Option<String>,
    pub amount: Option<String>,
    pub balance: Option<String>,
}

pub fn load_all_profiles(dir: &Path) -> Result<Vec<BankProfileFile>> {
    let mut profiles = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("toml") {
            let content = fs::read_to_string(&path)?;
            let parsed: BankProfileFile = toml::from_str(&content)?;
            profiles.push(parsed);
        }
    }
    profiles.sort_by(|a, b| a.profile.id.cmp(&b.profile.id));
    Ok(profiles)
}
