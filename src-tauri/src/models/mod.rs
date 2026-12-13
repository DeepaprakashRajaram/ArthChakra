use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ArthError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("csv error: {0}")]
    Csv(#[from] csv::Error),
    #[error("toml error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid currency amount: {0}")]
    InvalidAmount(String),
    #[error("audit chain integrity violation: {0}")]
    AuditChainBroken(String),
    #[error("validation error: {0}")]
    Validation(String),
    #[error("password required for encrypted PDF: {0}")]
    PdfPasswordRequired(String),
    #[error("parse error: {0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, ArthError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseRecord {
    pub case_id: String,
    pub ncrp_ack_no: Option<String>,
    pub fir_number: Option<String>,
    pub police_station: String,
    pub investigating_officer: String,
    pub created_at_utc: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceFileRecord {
    pub evidence_file_id: String,
    pub case_id: String,
    pub original_filename: String,
    pub source_type: String,
    pub bank_or_provider: Option<String>,
    pub sha256_hex: String,
    pub file_size_bytes: i64,
    pub vault_rel_path: String,
    pub was_password_locked: i64,
    pub ingested_by: String,
    pub ingested_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub audit_id: i64,
    pub case_id: String,
    pub actor_id: String,
    pub action_type: String,
    pub target_table: Option<String>,
    pub target_record_id: Option<String>,
    pub payload_json: String,
    pub prev_entry_sha256: String,
    pub entry_sha256: String,
    pub timestamp_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankAccountRecord {
    pub account_id: String,
    pub case_id: String,
    pub account_number_norm: String,
    pub ifsc_code: Option<String>,
    pub bank_name: String,
    pub bank_tier: Option<String>,
    pub account_type: Option<String>,
    pub holder_name: Option<String>,
    pub account_open_date: Option<String>,
    pub role_tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionRecord {
    pub txn_id: String,
    pub case_id: String,
    pub evidence_file_id: String,
    pub page_no: Option<i64>,
    pub row_index: i64,
    pub bbox_json: Option<String>,
    pub account_id: String,
    pub direction: String,
    pub amount_paise: i64,
    pub balance_after_paise: Option<i64>,
    pub txn_ts_min_us: i64,
    pub txn_ts_max_us: i64,
    pub ts_precision: String,
    pub channel: String,
    pub utr_rrn: Option<String>,
    pub counterparty_acct: Option<String>,
    pub counterparty_ifsc: Option<String>,
    pub counterparty_vpa: Option<String>,
    pub raw_narration: String,
    pub ocr_confidence: f64,
    pub balance_verified: i64,
    pub io_verified: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PgSettlementRecord {
    pub pg_record_id: String,
    pub case_id: String,
    pub evidence_file_id: String,
    pub row_index: i64,
    pub pg_provider: String,
    pub record_kind: String,
    pub payment_id: Option<String>,
    pub order_id: Option<String>,
    pub settlement_id: Option<String>,
    pub acquirer_rrn: Option<String>,
    pub settlement_utr: Option<String>,
    pub gross_amount_paise: i64,
    pub fee_paise: i64,
    pub gst_tax_paise: i64,
    pub net_amount_paise: i64,
    pub event_ts_us: i64,
    pub merchant_or_bene_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UtrLinkageEdge {
    pub edge_id: String,
    pub case_id: String,
    pub source_account_id: String,
    pub target_account_id: String,
    pub debit_txn_id: Option<String>,
    pub credit_txn_id: Option<String>,
    pub pg_record_id: Option<String>,
    pub utr_rrn: Option<String>,
    pub transfer_amount_paise: i64,
    pub effective_ts_min_us: i64,
    pub effective_ts_max_us: i64,
    pub linkage_confidence: f64,
    pub linkage_method: String,
}
