-- ============================================================================
-- ArthChakra Canonical Relational & Forensic Provenance Schema (SQLite)
-- ============================================================================

PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS cases (
    case_id               TEXT PRIMARY KEY,
    ncrp_ack_no           TEXT,
    fir_number            TEXT,
    police_station        TEXT NOT NULL,
    investigating_officer TEXT NOT NULL,
    created_at_utc        TEXT NOT NULL,
    notes                 TEXT
);

CREATE TABLE IF NOT EXISTS evidence_files (
    evidence_file_id    TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    original_filename   TEXT NOT NULL,
    source_type         TEXT NOT NULL CHECK (source_type IN (
                            'BANK_CSV', 'BANK_PDF_VECTOR', 'BANK_PDF_SCANNED',
                            'UPI_PSP_CSV', 'UPI_DISPUTE_JSON',
                            'PG_RAZORPAY_CSV', 'PG_CASHFREE_JSON', 'NCRP_EXPORT'
                        )),
    bank_or_provider    TEXT,
    sha256_hex          TEXT NOT NULL CHECK (length(sha256_hex) = 64),
    file_size_bytes     BIGINT NOT NULL,
    vault_rel_path      TEXT NOT NULL,
    was_password_locked INTEGER NOT NULL DEFAULT 0,
    ingested_by         TEXT NOT NULL,
    ingested_at_utc     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_log (
    audit_id            INTEGER PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    actor_id            TEXT NOT NULL,
    action_type         TEXT NOT NULL,
    target_table        TEXT,
    target_record_id    TEXT,
    payload_json        TEXT NOT NULL,
    prev_entry_sha256   TEXT NOT NULL,
    entry_sha256        TEXT NOT NULL,
    timestamp_utc       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS bank_accounts (
    account_id          TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    account_number_norm TEXT NOT NULL,
    ifsc_code           TEXT,
    bank_name           TEXT NOT NULL,
    bank_tier           TEXT CHECK (bank_tier IN ('PSU', 'PRIVATE', 'COOP_RRB', 'PAYMENT_BANK', 'PG_NODAL', 'CASH_EXIT', 'UNKNOWN')),
    account_type        TEXT CHECK (account_type IN ('SAVINGS', 'CURRENT', 'OD_CC', 'VIRTUAL_PA', 'UNKNOWN')),
    holder_name         TEXT,
    account_open_date   TEXT,
    role_tag            TEXT DEFAULT 'UNCLASSIFIED'
);

CREATE TABLE IF NOT EXISTS vpa_handles (
    vpa_id              TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    vpa_address         TEXT NOT NULL,
    psp_handle          TEXT NOT NULL,
    linked_account_id   TEXT REFERENCES bank_accounts(account_id),
    mcc                 TEXT,
    confidence          REAL NOT NULL DEFAULT 1.0,
    UNIQUE(case_id, vpa_address)
);

CREATE TABLE IF NOT EXISTS transactions (
    txn_id              TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    evidence_file_id    TEXT NOT NULL REFERENCES evidence_files(evidence_file_id),
    page_no             INTEGER,
    row_index           INTEGER NOT NULL,
    bbox_json           TEXT,
    account_id          TEXT NOT NULL REFERENCES bank_accounts(account_id),
    direction           TEXT NOT NULL CHECK (direction IN ('DEBIT', 'CREDIT')),
    amount_paise        BIGINT NOT NULL CHECK (amount_paise > 0),
    balance_after_paise BIGINT,
    txn_ts_min_us       BIGINT NOT NULL,
    txn_ts_max_us       BIGINT NOT NULL,
    ts_precision        TEXT NOT NULL CHECK (ts_precision IN ('SECOND', 'MINUTE', 'DATE_ONLY')),
    channel             TEXT NOT NULL,
    utr_rrn             TEXT,
    counterparty_acct   TEXT,
    counterparty_ifsc   TEXT,
    counterparty_vpa    TEXT,
    raw_narration       TEXT NOT NULL,
    ocr_confidence      REAL NOT NULL DEFAULT 1.0,
    balance_verified    INTEGER NOT NULL DEFAULT 1,
    io_verified         INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS pg_settlements (
    pg_record_id        TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    evidence_file_id    TEXT NOT NULL REFERENCES evidence_files(evidence_file_id),
    row_index           INTEGER NOT NULL,
    pg_provider         TEXT NOT NULL,
    record_kind         TEXT NOT NULL CHECK (record_kind IN ('COLLECTION_SETTLEMENT', 'PAYOUT_DISBURSAL')),
    payment_id          TEXT,
    order_id            TEXT,
    settlement_id       TEXT,
    acquirer_rrn        TEXT,
    settlement_utr      TEXT,
    gross_amount_paise  BIGINT NOT NULL,
    fee_paise           BIGINT NOT NULL DEFAULT 0,
    gst_tax_paise       BIGINT NOT NULL DEFAULT 0,
    net_amount_paise    BIGINT NOT NULL,
    event_ts_us         BIGINT NOT NULL,
    merchant_or_bene_id TEXT
);

CREATE TABLE IF NOT EXISTS utr_linkages (
    edge_id               TEXT PRIMARY KEY,
    case_id               TEXT NOT NULL REFERENCES cases(case_id),
    source_account_id     TEXT NOT NULL REFERENCES bank_accounts(account_id),
    target_account_id     TEXT NOT NULL REFERENCES bank_accounts(account_id),
    debit_txn_id          TEXT REFERENCES transactions(txn_id),
    credit_txn_id         TEXT REFERENCES transactions(txn_id),
    pg_record_id          TEXT REFERENCES pg_settlements(pg_record_id),
    utr_rrn               TEXT,
    transfer_amount_paise BIGINT NOT NULL CHECK (transfer_amount_paise > 0),
    effective_ts_min_us   BIGINT NOT NULL,
    effective_ts_max_us   BIGINT NOT NULL,
    linkage_confidence    REAL NOT NULL,
    linkage_method        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS flow_analyses (
    analysis_id           TEXT PRIMARY KEY,
    case_id               TEXT NOT NULL REFERENCES cases(case_id),
    source_account_ids    TEXT NOT NULL,
    attribution_mode      TEXT NOT NULL CHECK (attribution_mode IN ('CHRONO_MAX_FLOW', 'FIFO', 'PRO_RATA')),
    max_hops              INTEGER NOT NULL,
    total_tainted_paise   BIGINT NOT NULL,
    attributed_flows_json TEXT NOT NULL,
    detected_cycles_json  TEXT NOT NULL,
    rejected_decoys_json  TEXT NOT NULL,
    executed_at_utc       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS mule_scores (
    score_id             TEXT PRIMARY KEY,
    case_id              TEXT NOT NULL REFERENCES cases(case_id),
    account_id           TEXT NOT NULL REFERENCES bank_accounts(account_id),
    model_version        TEXT NOT NULL,
    eif_anomaly_score    REAL NOT NULL,
    gnn_structural_score REAL NOT NULL,
    fused_risk_score     REAL NOT NULL,
    features_json        TEXT NOT NULL,
    reason_codes_json    TEXT NOT NULL,
    io_disposition       TEXT NOT NULL DEFAULT 'UNREVIEWED' CHECK (io_disposition IN (
                             'UNREVIEWED', 'APPROVED_FREEZE', 'HOLD_WATCH', 'DISMISSED_LEGITIMATE'
                         )),
    scored_at_utc        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS bnss_freeze_notices (
    notice_id            TEXT PRIMARY KEY,
    case_id              TEXT NOT NULL REFERENCES cases(case_id),
    target_bank_name     TEXT NOT NULL,
    target_accounts_json TEXT NOT NULL,
    statutory_basis      TEXT NOT NULL DEFAULT 'SEC_94_AND_106_BNSS_2023',
    export_sha256        TEXT NOT NULL,
    export_dir_path      TEXT NOT NULL,
    generated_by         TEXT NOT NULL,
    generated_at_utc     TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_txn_case_utr ON transactions(case_id, utr_rrn);
CREATE INDEX IF NOT EXISTS idx_txn_acct_time ON transactions(account_id, txn_ts_min_us);
CREATE INDEX IF NOT EXISTS idx_edge_case_time ON utr_linkages(case_id, effective_ts_min_us);
