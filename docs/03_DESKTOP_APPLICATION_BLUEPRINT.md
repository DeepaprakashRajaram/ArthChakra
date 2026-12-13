# 03 — Desktop Application Blueprint: **ArthChakra** (100% Offline, Air-Gapped Anti-Money Mule Platform)

> **Codename:** **ArthChakra** (*"Financial Flow Wheel"* — Indigenous Offline Financial Forensics & Anti-Money Mule Workbench)  
> **Target Problem Statement:** PS-06 — Integrated Financial Investigation & Anti-Money Mule Platform  
> **Blueprint Status:** Implementation-ready architectural & algorithmic specification. **No source code is implemented in this repository.**  
> **Ground-Truth Verification Target:** Designed and verified conceptually against the synthetic Indian financial test suite under [`../fixtures/`](../fixtures/README.md).

---

## Table of Contents

1. [Non-Functional Requirements & Air-Gap Security Guarantees](#1-non-functional-requirements--air-gap-security-guarantees)
2. [System Architecture & Technology Stack Rationale](#2-system-architecture--technology-stack-rationale)
3. [End-to-End Investigator UX & Case Workflow](#3-end-to-end-investigator-ux--case-workflow)
4. [Canonical Relational & Graph Data Model (SQLite / DuckDB DDL)](#4-canonical-relational--graph-data-model-sqlite--duckdb-ddl)
5. [Unified ETL, Pre-Processing & Offline OCR Pipeline](#5-unified-etl-pre-processing--offline-ocr-pipeline)
6. [Chronological Flow Network & Cycle Detection Engine (`t_out >= t_in`)](#6-chronological-flow-network--cycle-detection-engine-t_out--t_in)
7. [ML Mule Detection Pipeline & Literature-Grounded Evaluation Plan](#7-ml-mule-detection-pipeline--literature-grounded-evaluation-plan)
8. [Verification & Acceptance Testing Strategy Against `fixtures/`](#8-verification--acceptance-testing-strategy-against-fixtures)

---

## 1. Non-Functional Requirements & Air-Gap Security Guarantees

Indian Cyber Crime Police Stations (CCPS), State Cyber Forensic Labs, and Economic Offences Wings (EOW) handle subpoenaed KYC documents, Aadhaar/PAN records, and sub-judice bank ledgers that **cannot leave police custody or touch third-party cloud APIs**. ArthChakra is architected around five hard operational invariants:

| Guarantee | Concrete Architectural Enforcement |
| :--- | :--- |
| **1. Zero Outbound Network Calls** | No telemetry, auto-updaters, external analytics, cloud OCR, or remote LLM/API calls. Tauri Content Security Policy (CSP) locks frontend origins (`default-src 'self'; connect-src 'self' ipc: http://ipc.localhost`). Rust core compiles without `reqwest` or external HTTP client crates in the runtime binary. Passes strict OS firewall / offline-VM packet-capture verification (0 bytes egress). |
| **2. Fully Bundled Offline Models & Assets** | All OCR weights (PaddleOCR PP-OCRv4 ONNX / Tesseract 5 `eng` + financial digit traineddata), OpenCV/image pre-processing libraries, and ML ONNX artifacts (Extended Isolation Forest + Inductive GraphSAGE weights + feature scalers) are packaged inside the installer's read-only resource bundle with SHA-256 integrity checks at startup. |
| **3. Cross-Platform Native Packaging** | Single codebase packaged as: **Windows x64** (`.msi` / `.exe` NSIS installer + portable `.zip` for USB/locked-down police workstations), **Linux x64** (`.AppImage` / `.deb`), and **macOS** (`.dmg` universal `x86_64` + `arm64`). |
| **4. Evidentiary Integrity at Rest** | Every case workspace is stored in a self-contained directory containing raw immutable evidence copies (`evidence_vault/<sha256>`), a local relational analytical store (`case.duckdb` / `case.sqlite` with optional **SQLCipher AES-256** case passphrase encryption), and an append-only hash-chained `audit_log`. |
| **5. Deterministic Integer Currency Accounting** | All monetary values are stored and computed in **64-bit signed integer paise (`BIGINT`)** (`₹1.00 = 100 paise`). IEEE-754 floating-point arithmetic is strictly prohibited in balance reconciliation, PG fee splits, and Max-Flow capacities. |

---

## 2. System Architecture & Technology Stack Rationale

### 2.1 Why Tauri 2 (Rust Core + React/TypeScript UI) + DuckDB + ONNX Beats Electron

| Dimension | Electron (Node.js + Bundled Chromium) | **ArthChakra Stack: Tauri 2 (Rust) + DuckDB + ONNX Runtime (`ort`) + OCR Worker** |
| :--- | :--- | :--- |
| **Installer & RAM Footprint** | 250–400 MB installer; 600 MB–1.5 GB idle RAM (critical failure on older 8 GB police station PCs). | **~35–85 MB core binary** (plus ~120 MB bundled offline OCR/ML ONNX weights); **< 180 MB base RAM** using OS-native WebView2 (Win), WebKitGTK (Linux), WKWebView (macOS). |
| **Graph & Crypto Performance** | JavaScript single-threaded event loop stalls on 50k+ edge Time-Expanded Dinic Max-Flow or multi-PDF SHA-256 hashing. | **Memory-safe Rust (`rayon` multi-threading)** hashes 1 GB of PDFs in seconds and solves Time-Expanded Dinic Max-Flow on 100k edges in `< 50 ms`. |
| **Analytical Storage** | Requires spawning heavy external DB daemons or slow pure-JS SQLite wrappers. | **Embedded DuckDB / SQLite** inside the Rust process handles columnar CSV/JSON/UTR joins across millions of rows with zero DBA setup. |
| **ML & OCR Execution** | Requires bundling a full 2 GB+ Python/PyTorch/CUDA environment. | **Embedded ONNX Runtime (`ort` Rust crate)** executes both **PP-OCRv4** detection/recognition models and **GraphSAGE / EIF** inference natively on CPU across Win/Linux/macOS with zero PyTorch runtime dependency. *(Optional slim Python/PyMuPDF fallback sidecar only if needed during rapid prototyping, replaceable 100% by `pdfium-render` + `ort`.)* |

### 2.2 High-Level Component Architecture

```
+-----------------------------------------------------------------------------------+
|                      ARTHCHAKRA DESKTOP APPLICATION (OFFLINE)                     |
|   Windows (.msi / Portable)  |  Linux (.AppImage / .deb)  |  macOS (.dmg Univ.)   |
+-----------------------------------------------------------------------------------+
|  PRESENTATION LAYER (Tauri WebView: React 19 + TypeScript + Tailwind)             |
|  [1. Evidence Locker]  [2. OCR HITL QA]  [3. Unified Ledger]  [4. Flow Graph UI]  |
|  [5. Mule ML Triage]   [6. Sec 94 BNSS & Sec 63 BSA Notice/Exhibit Exporter]      |
+-----------------------------------------+-----------------------------------------+
                                          |  Tauri Typed IPC (JSON / Binary Arrow)
                                          v
+-----------------------------------------------------------------------------------+
|  CORE FORENSIC ENGINE (Rust Backend — Multi-Threaded via Tokio + Rayon)           |
|                                                                                   |
|  +---------------------------+   +---------------------------------------------+  |
|  | Forensic Vault & Custody  |   | Unified ETL & Bank-Profile Parser Engine    |  |
|  | - Streaming SHA-256       |   | - PDF Password Unlocker (lopdf / pdfium)    |  |
|  | - Sec 63 BSA Ledger       |   | - Vector vs Raster Page Classifier          |  |
|  | - Hash-Chained Audit Log  |   | - Image Preproc (Deskew, CLAHE, Table Grid) |  |
|  +---------------------------+   | - Offline PaddleOCR (ONNX) / Tesseract 5    |  |
|                                  | - YAML Bank Profiles + Regex Narration      |  |
|                                  | - Arithmetic Balance Continuity Verifier    |  |
|                                  +---------------------------------------------+  |
|                                                                                   |
|  +---------------------------+   +---------------------------------------------+  |
|  | Chronological Graph Core  |   | Inductive ML & Anomaly Engine (ONNX / Rust) |  |
|  | - Cross-Source UTR Join   |   | - Temporal Feature Extractor (RDR, TVB, H)  |  |
|  | - PA Fee/GST Bridge       |   | - Branch A: Extended Isolation Forest (EIF) |  |
|  | - Time-Expanded Graph     |   | - Branch B: Inductive GraphSAGE/GAT (ONNX)  |  |
|  | - Dinic Max-Flow (t>=t_in)|   | - Feature Attribution / Reason-Code Gen     |  |
|  | - Temporal Johnson Cycles |   +---------------------------------------------+  |
|  +---------------------------+                                                    |
|                                                                                   |
|  +-----------------------------------------------------------------------------+  |
|  | Statutory Export Engine: Sec 94/106 BNSS Freeze Bundles + Sec 63 BSA Exhibits|  |
|  +-----------------------------------------------------------------------------+  |
+-----------------------------------------+-----------------------------------------+
                                          |
                                          v
+-----------------------------------------------------------------------------------+
|  LOCAL STORAGE (Zero Network)                                                     |
|  [case.sqlite / case.duckdb (Optional SQLCipher)]  [evidence_vault/<sha256>.bin]   |
|  [Bundled Read-Only Weights: ppocr_v4.onnx, eif_model.bin, graphsage_v1.onnx]     |
+-----------------------------------------------------------------------------------+
```

### 2.3 Sequence Diagram: Evidence Import to Statutory Freeze Export

```mermaid
sequenceDiagram
    actor IO as Investigating Officer
    participant UI as Tauri React UI
    participant Vault as Rust Custody Vault
    participant ETL as ETL & OCR Engine
    participant DB as Local SQLite/DuckDB
    participant Graph as Chronological Flow Engine
    participant ML as ONNX EIF + GraphSAGE

    IO->>UI: Drop Bank PDFs, CSVs, UPI Logs, PG Exports
    UI->>Vault: Stream files & compute SHA-256
    Vault->>DB: Record evidence_files (sha256, timestamp, officer_id)
    Vault->>ETL: Route Vector PDF / Scanned OCR / CSV / JSON
    alt Password-Protected PDF
        ETL-->>UI: Prompt password / common Indian bank patterns
        IO->>UI: Supply unlock password (kept in RAM only)
    end
    ETL->>ETL: Parse rows, extract UTR/VPA, check balance continuity
    alt Low OCR Confidence (<0.88) or Balance Break
        ETL-->>UI: Flag rows in Side-by-Side OCR QA Queue
        IO->>UI: Verify/correct cell -> logged in audit_log
    end
    ETL->>DB: Commit raw transactions + provenance (file_id, page, row)
    IO->>Graph: Select Victim Source(s) & Run Chronological Trace
    Graph->>Graph: Deduplicate UTRs + Bridge PG settlements
    Graph->>Graph: Build Time-Expanded Graph (t_out >= t_in) + Dinic + Temporal DFS
    Graph->>ML: Compute temporal features & score unseen accounts (EIF + GraphSAGE)
    ML-->>UI: Ranked Suspect Mule Queue + Reason Codes + Interactive Flow Graph
    IO->>UI: Review suspects & approve freeze targets
    UI->>Vault: Generate Bank-Wise Sec 94/106 BNSS Notice Bundle + Sec 63 BSA Hash Manifest
```

---

## 3. End-to-End Investigator UX & Case Workflow

The UI is structured as a **linear 7-stage investigative workspace** tailored to how Indian cybercrime officers actually build remand notes and chargesheets—minimizing configuration overhead:

1. **Stage 1 — Case Creation & Officer Credentials:**
   - Capture FIR / NCRP Acknowledgement Number, Police Station / Cyber Cell code, Investigating Officer name & rank, and optional SQLCipher workspace passphrase.
2. **Stage 2 — Drag-and-Drop Evidence Locker (Instant Section 63 BSA Intake):**
   - Officer drags bank statements (CSV/PDF), NPCI/PSP UPI extracts, and Razorpay/Cashfree PG reports into the workspace.
   - UI immediately displays computed **64-char SHA-256 digests**, file byte sizes, detected parser profile (`SBI CSV`, `Axis Vector PDF`, `Co-op Scanned Passbook`, `Razorpay Settlements`), and locks an immutable **Intake Custody Receipt**.
   - Password-locked PDFs trigger a local unlock modal offering quick presets (`DOB DDMMYYYY`, `PAN`, `First4+DDMM`, custom password).
3. **Stage 3 — Interactive OCR & Balance-Continuity QA Queue:**
   - Displays *only* flagged rows (e.g., scanned Tier-3 passbook rows with OCR confidence `< 0.88` or arithmetic balance mismatch `|prev_bal + cr - dr - curr_bal| > 1 paise`).
   - **Left pane:** High-DPI cropped image strip of the exact table row from the PDF. **Right pane:** Editable extracted fields (`Date`, `Narration`, `Debit`, `Credit`, `Balance`) with real-time live balance delta indicator. Every human edit creates an immutable entry in `audit_log` preserving original OCR output alongside IO-verified value.
4. **Stage 4 — Unified Ledger & Entity Resolution:**
   - Single searchable/filterable ledger merging all banks, UPI logs, and PG payouts.
   - Displays automatic **Cross-Source UTR Linkages** (e.g., linking victim SBI debit `RRN 528719304512` $\leftrightarrow$ NPCI log $\leftrightarrow$ HDFC Layer-1 credit) and **PG Fee Bridges** (linking `pay_...` gross ₹1,00,000 minus MDR+GST to `setl_...` `settlement_utr`).
   - Resolves multiple VPA handles (`@okaxis`, `@ybl`) and masked account numbers onto canonical `bank_accounts` nodes.
5. **Stage 5 — Chronological Fund Flow Graph Explorer:**
   - Interactive directed multigraph canvas (Cytoscape.js / Sigma.js WebGL for 10k+ nodes):
     - **Layer Columns / Swimlanes:** Victim $\to$ PG/Aggregator $\to$ Layer 1 $\to$ Layer 2 $\to$ Layer 3 $\to$ Cash/Exit.
     - **Time-Scrubber Slider:** Scrubbing time $t$ animates money dispersion chronologically minute-by-minute ("Golden Hour Replay").
     - **Attribution Mode Switch:** `Chronological Max-Flow Bound` | `FIFO (Clayton's Rule)` | `Pro-Rata Co-Mingling`.
     - **Cycle & Decoy Inspector:** Highlights verified chronological circular loops ($t_{\text{out}} \ge t_{\text{in}}$) in red, while offering an explicit toggle to inspect **rejected non-chronological edge sequences ($t_{\text{out}} < t_{\text{in}}$)** with exact timestamp proofs explaining why they are *not* part of the tainted flow.
6. **Stage 6 — ML Mule Suspect Triage Queue:**
   - Ranked table of accounts by fused **Mule Risk Score (`0.00–1.00`)**, showing:
     - Branch breakdowns: `EIF Anomaly` + `Inductive GraphSAGE Structural Score`.
     - **Plain-English Reason Codes** (for court/remand explanation): e.g., *"Rapid Drawdown: 97.8% outflow within 9 min"*, *"High Fan-In/Concentrated Fan-Out (H_in=3.42, H_out=0.61)"*, *"Dormant/New Account Burst (age 14 days)"*, *"2-hop link to confirmed Layer-1 collector"*.
     - Status workflow: `UNREVIEWED` $\to$ `APPROVED_FREEZE` / `HOLD_WATCH` / `DISMISSED_LEGITIMATE` (suppresses dismissed accounts from freeze package).
7. **Stage 7 — One-Click Section 94 / 106 BNSS Freeze Package & Section 63 BSA Exhibit Bundle:**
   - Groups all IO-approved suspect mule accounts **by Bank / Payment Aggregator** (SBI, HDFC, ICICI, Axis, Gramin/Co-op, Razorpay/Cashfree) and exports:
     - **Bank-Wise Freeze & KYC Requisition CSV/XLSX** (Account No, IFSC, Disputed Layer Amount in INR, Recommended Action [`LIEN_DISPUTED_AMOUNT` vs `DEBIT_FREEZE`], Linked UTRs, Earliest/Latest Tainted Timestamp).
     - **Draft Section 94 + Section 106 BNSS Notice Letters (DOCX & PDF)** pre-populated with FIR/NCRP details, chronological flow summary table, and Nodal Officer requisition checklist (KYC/AOF, IP/Device logs, CCTV/ATM footage if cash-out detected).
     - **Section 63 BSA Hash Report & Part A/Part B Certificate Templates (PDF/JSON)** listing every imported source file's exact `SHA-256` hash, ingestion timestamp, and audit trail.

---

## 4. Canonical Relational & Graph Data Model (SQLite / DuckDB DDL)

All tables use strict foreign-key integrity, UTC/IST ISO-8601 epoch microseconds (`BIGINT`), and integer paise (`BIGINT`) for exact arithmetic.

```sql
-- ============================================================================
-- ArthChakra Canonical Relational & Forensic Provenance Schema (SQLite/DuckDB)
-- ============================================================================

CREATE TABLE cases (
    case_id             TEXT PRIMARY KEY,               -- UUIDv7
    ncrp_ack_no         TEXT,                           -- e.g., '31910250041299'
    fir_number          TEXT,                           -- e.g., 'FIR 0412/2025'
    police_station      TEXT NOT NULL,
    investigating_officer TEXT NOT NULL,
    created_at_utc      TEXT NOT NULL,
    notes               TEXT
);

CREATE TABLE evidence_files (
    evidence_file_id    TEXT PRIMARY KEY,               -- UUIDv7
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    original_filename   TEXT NOT NULL,
    source_type         TEXT NOT NULL CHECK (source_type IN (
                            'BANK_CSV', 'BANK_PDF_VECTOR', 'BANK_PDF_SCANNED',
                            'UPI_PSP_CSV', 'UPI_DISPUTE_JSON',
                            'PG_RAZORPAY_CSV', 'PG_CASHFREE_JSON', 'NCRP_EXPORT'
                        )),
    bank_or_provider    TEXT,                           -- e.g., 'SBI', 'HDFC', 'AXIS', 'RAZORPAY'
    sha256_hex          TEXT NOT NULL CHECK (length(sha256_hex) = 64),
    file_size_bytes     BIGINT NOT NULL,
    vault_rel_path      TEXT NOT NULL,                  -- Read-only vault copy path
    was_password_locked INTEGER NOT NULL DEFAULT 0,
    ingested_by         TEXT NOT NULL,
    ingested_at_utc     TEXT NOT NULL
);

-- Append-only hash-chained forensic audit log (supports Sec 63 BSA defensibility)
CREATE TABLE audit_log (
    audit_id            INTEGER PRIMARY KEY,            -- Monotonic sequence
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    actor_id            TEXT NOT NULL,
    action_type         TEXT NOT NULL,                  -- 'FILE_IMPORT', 'OCR_EDIT', 'FLOW_RUN', 'FREEZE_EXPORT'
    target_table        TEXT,
    target_record_id    TEXT,
    payload_json        TEXT NOT NULL,
    prev_entry_sha256   TEXT NOT NULL,                  -- '0000...0' for genesis
    entry_sha256        TEXT NOT NULL,                  -- SHA256(prev_entry_sha256 || payload_json || timestamp_utc)
    timestamp_utc       TEXT NOT NULL
);

CREATE TABLE bank_accounts (
    account_id          TEXT PRIMARY KEY,               -- Canonical node ID (e.g., 'IFSC:ACCT' or 'PG:MID')
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    account_number_norm TEXT NOT NULL,                  -- Normalized or masked fallback
    ifsc_code           TEXT,
    bank_name           TEXT NOT NULL,
    bank_tier           TEXT CHECK (bank_tier IN ('PSU', 'PRIVATE', 'COOP_RRB', 'PAYMENT_BANK', 'PG_NODAL', 'CASH_EXIT', 'UNKNOWN')),
    account_type        TEXT CHECK (account_type IN ('SAVINGS', 'CURRENT', 'OD_CC', 'VIRTUAL_PA', 'UNKNOWN')),
    holder_name         TEXT,
    account_open_date   TEXT,                           -- ISO-8601 date if KYC available
    role_tag            TEXT DEFAULT 'UNCLASSIFIED'   -- 'VICTIM', 'MULE_SUSPECT', 'EXIT_NODE', 'LEGITIMATE'
);

CREATE TABLE vpa_handles (
    vpa_id              TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    vpa_address         TEXT NOT NULL,                  -- e.g., 'shreebalaji@okaxis'
    psp_handle          TEXT NOT NULL,                  -- '@okaxis', '@ybl', '@oksbi', '@paytm'
    linked_account_id   TEXT REFERENCES bank_accounts(account_id),
    mcc                 TEXT,
    confidence          REAL NOT NULL DEFAULT 1.0,
    UNIQUE(case_id, vpa_address)
);

-- Raw normalized transactions with complete evidentiary provenance
CREATE TABLE transactions (
    txn_id              TEXT PRIMARY KEY,               -- UUIDv7
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    evidence_file_id    TEXT NOT NULL REFERENCES evidence_files(evidence_file_id),
    page_no             INTEGER,                        -- 1-indexed PDF page (NULL for CSV/JSON)
    row_index           INTEGER NOT NULL,               -- Row number inside page/CSV
    bbox_json           TEXT,                           -- OCR bounding box [x0,y0,x1,y1] for HITL crop
    account_id          TEXT NOT NULL REFERENCES bank_accounts(account_id),
    direction           TEXT NOT NULL CHECK (direction IN ('DEBIT', 'CREDIT')),
    amount_paise        BIGINT NOT NULL CHECK (amount_paise > 0),
    balance_after_paise BIGINT,                         -- Running closing balance if reported
    txn_ts_min_us       BIGINT NOT NULL,                -- Epoch microseconds UTC (start of uncertainty interval)
    txn_ts_max_us       BIGINT NOT NULL,                -- Equals txn_ts_min_us for exact timestamp; end-of-day IST for date-only
    ts_precision        TEXT NOT NULL CHECK (ts_precision IN ('SECOND', 'MINUTE', 'DATE_ONLY')),
    channel             TEXT NOT NULL,                  -- 'UPI', 'IMPS', 'NEFT', 'RTGS', 'AEPS', 'ATM', 'PG_SETTLEMENT', 'OTHER'
    utr_rrn             TEXT,                           -- Extracted 12-digit RRN or 16-22 char NEFT/RTGS UTR
    counterparty_acct   TEXT,
    counterparty_ifsc   TEXT,
    counterparty_vpa    TEXT,
    raw_narration       TEXT NOT NULL,
    ocr_confidence      REAL NOT NULL DEFAULT 1.0,      -- 1.0 for native CSV/vector PDF/JSON
    balance_verified    INTEGER NOT NULL DEFAULT 1,     -- 0 if arithmetic continuity breaks
    io_verified         INTEGER NOT NULL DEFAULT 0      -- 1 if manually confirmed in HITL QA
);

-- Payment Gateway Settlement & Payout Bridge (Razorpay / Cashfree / PayU)
CREATE TABLE pg_settlements (
    pg_record_id        TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    evidence_file_id    TEXT NOT NULL REFERENCES evidence_files(evidence_file_id),
    row_index           INTEGER NOT NULL,
    pg_provider         TEXT NOT NULL,                  -- 'RAZORPAY', 'CASHFREE', 'PAYU'
    record_kind         TEXT NOT NULL CHECK (record_kind IN ('COLLECTION_SETTLEMENT', 'PAYOUT_DISBURSAL')),
    payment_id          TEXT,                           -- 'pay_...' or transfer_id
    order_id            TEXT,                           -- 'order_...'
    settlement_id       TEXT,                           -- 'setl_...'
    acquirer_rrn        TEXT,                           -- Victim-side 12-digit UPI/Card RRN
    settlement_utr      TEXT,                           -- Bank-side UTR hitting merchant/mule bank
    gross_amount_paise  BIGINT NOT NULL,
    fee_paise           BIGINT NOT NULL DEFAULT 0,
    gst_tax_paise       BIGINT NOT NULL DEFAULT 0,
    net_amount_paise    BIGINT NOT NULL,
    event_ts_us         BIGINT NOT NULL,
    merchant_or_bene_id TEXT
);

-- Canonical Deduplicated Graph Edges (joining Bank A Debit <-> UPI/PG <-> Bank B Credit)
CREATE TABLE utr_linkages (
    edge_id             TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    source_account_id   TEXT NOT NULL REFERENCES bank_accounts(account_id),
    target_account_id   TEXT NOT NULL REFERENCES bank_accounts(account_id),
    debit_txn_id        TEXT REFERENCES transactions(txn_id),
    credit_txn_id       TEXT REFERENCES transactions(txn_id),
    pg_record_id        TEXT REFERENCES pg_settlements(pg_record_id),
    utr_rrn             TEXT,
    transfer_amount_paise BIGINT NOT NULL CHECK (transfer_amount_paise > 0),
    effective_ts_min_us BIGINT NOT NULL,
    effective_ts_max_us BIGINT NOT NULL,
    linkage_confidence  REAL NOT NULL,                  -- 1.0 exact UTR+amount match; 0.85 PG net-of-fee match
    linkage_method      TEXT NOT NULL                   -- 'EXACT_UTR', 'PG_SETTLEMENT_BRIDGE', 'SINGLE_SIDED_BANK_STATEMENT'
);

CREATE TABLE flow_analyses (
    analysis_id         TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    source_account_ids  TEXT NOT NULL,                  -- JSON array of victim source account_ids
    attribution_mode    TEXT NOT NULL CHECK (attribution_mode IN ('CHRONO_MAX_FLOW', 'FIFO', 'PRO_RATA')),
    max_hops            INTEGER NOT NULL,
    total_tainted_paise BIGINT NOT NULL,
    attributed_flows_json TEXT NOT NULL,                -- Per-edge & per-account attributed flows
    detected_cycles_json TEXT NOT NULL,                 -- Valid chronological cycles (t_out >= t_in)
    rejected_decoys_json TEXT NOT NULL,                 -- Explicit non-chronological cycles rejected (t_out < t_in)
    executed_at_utc     TEXT NOT NULL
);

CREATE TABLE mule_scores (
    score_id            TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    account_id          TEXT NOT NULL REFERENCES bank_accounts(account_id),
    model_version       TEXT NOT NULL,                  -- e.g., 'eif_v1+graphsage_v1_onnx'
    eif_anomaly_score   REAL NOT NULL,                  -- [0, 1]
    gnn_structural_score REAL NOT NULL,                 -- [0, 1]
    fused_risk_score    REAL NOT NULL,                  -- [0, 1]
    features_json       TEXT NOT NULL,                  -- RDR_5m/15m/60m, TVB, S_io, H_in, H_out, age_days
    reason_codes_json   TEXT NOT NULL,                  -- Top human-readable attributions
    io_disposition      TEXT NOT NULL DEFAULT 'UNREVIEWED' CHECK (io_disposition IN (
                            'UNREVIEWED', 'APPROVED_FREEZE', 'HOLD_WATCH', 'DISMISSED_LEGITIMATE'
                        )),
    scored_at_utc       TEXT NOT NULL
);

CREATE TABLE bnss_freeze_notices (
    notice_id           TEXT PRIMARY KEY,
    case_id             TEXT NOT NULL REFERENCES cases(case_id),
    target_bank_name    TEXT NOT NULL,
    target_accounts_json TEXT NOT NULL,                 -- Accounts, IFSC, disputed paise, linked UTRs
    statutory_basis     TEXT NOT NULL DEFAULT 'SEC_94_AND_106_BNSS_2023',
    export_sha256       TEXT NOT NULL,
    export_dir_path     TEXT NOT NULL,
    generated_by        TEXT NOT NULL,
    generated_at_utc    TEXT NOT NULL
);

CREATE INDEX idx_txn_case_utr ON transactions(case_id, utr_rrn);
CREATE INDEX idx_txn_acct_time ON transactions(account_id, txn_ts_min_us);
CREATE INDEX idx_edge_case_time ON utr_linkages(case_id, effective_ts_min_us);
```

---

## 5. Unified ETL, Pre-Processing & Offline OCR Pipeline

### 5.1 Multi-Format Ingestion & PDF Unlock Workflow

1. **Format Sniffing & Integrity Lock:** Inspect magic bytes (`%PDF-`, UTF-8 CSV/BOM, JSON object/array, ZIP/XLSX) rather than trusting file extensions. Copy raw file read-only into `evidence_vault/<sha256>` before parsing.
2. **Offline PDF Decryption:** If encrypted, query the UI for a password and test common Indian bank password templates locally in memory without persisting plaintext passwords to disk.
3. **Per-Page Vector vs. Raster Classification:**
   - Render/inspect each PDF page via `pdfium-render` / `lopdf`:
     - **Vector Page** (`extractable_chars >= 80` and text coordinates form structured tabular columns): extract text spans with `(x0, y0, x1, y1)` bounding boxes directly—achieving **100% character fidelity** without OCR noise.
     - **Raster / Scanned Page** (`extractable_chars < 20` or full-page bitmap detected, such as `coop_mule_layer3_scanned.pdf`): dispatch page bitmap to the **Image Pre-Processing & Offline OCR Engine**.

### 5.2 Scanned Passbook Image Pre-Processing & OCR Stack

Indian Tier-2/Tier-3 passbook scans suffer from thermal-printer dot-matrix fade, angled camera/scanner skew, ink stamps, and ruled grid lines. The pre-processing pipeline applies:

1. **Resolution Standardization:** Resample page raster to **300 DPI** grayscale.
2. **Skew Detection & Affine Deskew:** Estimate dominant text-line angle via projection-profile variance maximization ($\theta \in [-10^\circ, +10^\circ]$) and rotate cleanly.
3. **Illumination & Stamp Suppression (CLAHE + Adaptive Thresholding):** Apply **CLAHE** (`clipLimit=2.0, tileGridSize=(8,8)`) followed by Gaussian-weighted adaptive binarization to separate dark printed digits from faint bank stamps and paper creases.
4. **Table Structure & Cell Segmentation:** Detect horizontal row baselines and vertical column dividers via morphological open/close kernels (`getStructuringElement`), yielding exact cell crops `(page_no, row_index, col_index, bbox)` stored for side-by-side HITL QA.
5. **Dual-Stage Offline OCR (ONNX):**
   - Run bundled **PaddleOCR PP-OCRv4** text-detection + recognition ONNX models (lightweight ~15 MB total, high accuracy on dense multi-line English/alphanumeric banking text).
   - For numeric-only columns (`Debit`, `Credit`, `Balance`), apply post-OCR financial sanitization (`O -> 0`, `l/I -> 1` in strict numeric contexts, Indian comma stripping `1,25,000.00 -> 12500000 paise`) **only as a flagged suggestion** when `balance_verified == 0`, preserving the raw OCR string for officer confirmation.

### 5.3 Declarative Bank-Profile Registry & Narration Extraction

Bank layouts are isolated into versioned, human-auditable **TOML Bank Profiles** (zero hardcoded parser spaghetti per bank):

```toml
# Example profile snippet: profiles/banks/sbi_csv_v2.toml
[profile]
id = "sbi_csv_v2"
bank_name = "State Bank of India"
bank_tier = "PSU"
header_markers = ["Txn Date", "Value Date", "Description", "Ref No./Cheque No.", "Debit", "Credit", "Balance"]
footer_ignore_regex = "(?i)^(closing balance|opening balance|brought forward|total\\s+)"
date_formats = ["%d %b %Y", "%d/%m/%Y", "%d-%m-%Y"]
date_precision = "DATE_ONLY"  # Escalated to SECOND if narration/UPI log supplies timestamp

[columns]
date = "Txn Date"
narration = "Description"
ref = "Ref No./Cheque No."
debit = "Debit"
credit = "Credit"
balance = "Balance"
```

**Deterministic Narration Regex Extractor (Ordered Cascade):**
- **Channel Classification:** `UPI`, `IMPS`, `NEFT`, `RTGS`, `AEPS`, `ATM`, `CHQ`, `PG`.
- **UTR / RRN Extraction:**
  - UPI/IMPS 12-digit RRN: `(?i)(?:UPI|IMPS|RRN|UTR|REF)[^\d]{0,12}(\d{12})\b` with fallback `\b(\d{12})\b` (supporting both legacy `YDDDSSSSSSSS` and modern expanded `SSSSSSSSSSSS` STAN without rejecting non-Julian prefixes).
  - NEFT/RTGS 16–22 char UTR: `\b([A-Z]{4}[A-Z0-9]{12,18})\b`.
- **VPA & IFSC Extraction:**
  - VPA: `\b([a-zA-Z0-9.\-_]{2,64}@[a-zA-Z0-9]{2,32})\b`.
  - IFSC: `\b([A-Z]{4}0[A-Z0-9]{6})\b`.

### 5.4 Cross-Source Reconciliation & Arithmetic Verification

1. **Intra-Statement Balance Continuity Check:** Sort rows in natural statement order; verify `prev_balance_paise + credit_paise - debit_paise == balance_paise`. Any discontinuity triggers `balance_verified = 0` and surfaces the exact row gap in the QA Queue.
2. **Cross-Source UTR Deduplication:**
   - Match `DEBIT` in Account $A$ and `CREDIT` in Account $B$ sharing normalized `utr_rrn` and `amount_paise` (within $\pm 24\text{h}$ if one side is `DATE_ONLY`, or $\pm 5\text{ min}$ if both have `SECOND` precision).
   - Merge NPCI PSP UPI log metadata (`timestamp_ist` to second/millisecond precision, `payer_vpa`, `payee_vpa`, `mcc`, `device_id`, `ip_address`) directly onto the bank statement row—**upgrading `DATE_ONLY` bank rows to `SECOND` precision** whenever joined by exact 12-digit `rrn`!
3. **Payment Gateway (PA) Fee-Adjusted Bridging:**
   - Join `pg_settlements` where `acquirer_rrn` matches the victim bank debit's 12-digit RRN (or `payment_id` matches UPI merchant ref), and `settlement_utr` matches the Layer-1 merchant bank credit's NEFT/RTGS UTR.
   - Verify conservation across fee deduction: `gross_amount_paise - fee_paise - gst_tax_paise == net_amount_paise`, propagating victim taint proportionally into the batch `setl_` settlement without requiring exact gross==net equality.

---

## 6. Chronological Flow Network & Cycle Detection Engine (`t_out >= t_in`)

### 6.1 Formal Invariant & Timestamp Uncertainty Handling

Let every canonical transfer edge $e = (u, v, c, [t^{\min}, t^{\max}])$ carry an amount $c > 0$ (in paise) and an execution time interval:
- For **UPI logs, PG webhooks, and timestamped CSVs** (`SECOND` precision): $t^{\min}(e) = t^{\max}(e) = t(e)$.
- For **date-only bank statements** (`DATE_ONLY` precision, when no UPI log supplies an exact second): $[t^{\min}(e), t^{\max}(e)] = [\text{00:00:00 IST on date}, \text{23:59:59.999999 IST on date}]$.

**Chronological Admissibility Rule:**  
Edge $e_{\text{out}}$ leaving vertex $v$ can causally carry funds delivered by incoming edge $e_{\text{in}}$ into $v$ **if and only if**:
$$t^{\max}(e_{\text{out}}) \ge t^{\min}(e_{\text{in}})$$
(For exact timestamps, this reduces strictly to $t_{\text{out}} \ge t_{\text{in}}$.) Every edge pair matched only via overlapping same-day `DATE_ONLY` intervals is tagged `AMBIGUOUS_SAME_DAY_ORDER` in the graph UI so investigators know whether timestamp corroboration from PSP logs is needed.

### 6.2 Time-Expanded Graph (TEG) & Dinic's Maximum Flow Algorithm

To compute exact **Chronological Maximum Flow** from victim source set $S$ to exit/sink set $T$:

1. **Vertex Expansion:** For each account $u \in V$, extract the sorted unique event epochs $\tau_1 < \tau_2 < \dots < \tau_{k_u}$ touching $u$. Create nodes $(u, \tau_1), \dots, (u, \tau_{k_u})$.
2. **Temporal Carry-Forward (Holdover) Arcs:** Add directed edge $(u, \tau_j) \to (u, \tau_{j+1})$ representing funds resting in account $u$ between event $\tau_j$ and $\tau_{j+1}$.
   - *Mode A (Unrestricted Taint Capacity):* Capacity $=\infty$ (or total account volume).
   - *Mode B (Balance-Constrained Capacity — Default):* Capacity $= \max(0, B_u(\tau_j))$ where $B_u(\tau_j)$ is the observed closing balance at $\tau_j$, ensuring resting funds cannot exceed real bank liquidity.
3. **Transfer Arcs:** Each canonical transfer $e = (u, v, c, t_{\text{dep}}, t_{\text{arr}})$ maps to directed arc $(u, t_{\text{dep}}) \to (v, t_{\text{arr}})$ with capacity $c$. (When $e$ bridges two `DATE_ONLY` records on day $D$, $t_{\text{dep}}$ is anchored conservatively or aligned via statement row sequence.)
4. **Super-Source $S^*$ & Super-Sink $T^*$:** Connect $S^* \to (s, \tau_0)$ with capacity equal to victim fraud outflow(s), and connect $(d, \tau_j) \to T^*$ with $\infty$ capacity for target suspect exit accounts $d \in T$.
5. **Execution:** Run **Dinic's Algorithm** (BFS level-graph construction + DFS blocking-flow search) on $G_{\text{TEG}}$:
   - Because all edges in $G_{\text{TEG}}$ satisfy $\tau_{\text{dest}} \ge \tau_{\text{src}}$, **no backward-in-time path can exist in the residual network**.
   - **Computational Complexity:** For typical cybercrime case graphs ($|V| \le 5,000$ accounts, $|E| \le 100,000$ edges), $|V_{\text{TEG}}| \le 200,000$ and Dinic terminates in **< 50 milliseconds** in Rust.

### 6.3 Why Static Max-Flow Fails (Worked Forensic Counter-Example)

Consider Victim $V$, Mule $M_1$, Mule $M_2$, and Suspect $X$:
- **09:00 IST:** $M_1 \xrightarrow{₹1,00,000} M_2$ *(legitimate or prior unrelated transfer)*
- **10:00 IST:** $V \xrightarrow{₹1,00,000} M_1$ *(victim scammed)*
- **11:00 IST:** $M_2 \xrightarrow{₹1,00,000} V$ *(unrelated refund/decoy)*

| Algorithm | Computed Flow $V \to M_2$ | Cycle $V \to M_1 \to M_2 \to V$ Detected? | Forensic Validity |
| :--- | :---: | :---: | :--- |
| **Naive Static Max-Flow / Johnson's** | **₹1,00,000** | **YES (False Positive!)** | **INVALID** — forces ₹1,00,000 to travel backward in time from 10:00 to 09:00 at $M_1$. |
| **ArthChakra TEG Dinic & Temporal DFS** | **₹0** | **NO (Logged as Rejected Decoy)** | **FORENSICALLY SOUND** — enforces $t_{\text{out}} \ge t_{\text{in}}$ at $M_1$ (`09:00 < 10:00` rejected). |

### 6.4 Bounded Temporal Johnson / DFS Cycle Detection

To uncover genuine multi-hop circular/layering loops (e.g., round-tripping $A \to B \to C \to A$ designed to inflate turnover or obscure origin):
- Maintain outgoing edges per node sorted ascending by $t^{\min}$.
- For each candidate seed edge $e_1 = (u_0, u_1, t_1)$ within the investigation window, execute depth-limited DFS ($2 \le \text{hops} \le K_{\max}$, default $K_{\max}=6$, configurable up to $10$) binary-searching at each node $u_i$ for outgoing edges $e_{i+1}$ satisfying:
  $$t^{\max}(e_{i+1}) \ge t^{\min}(e_i) \quad \text{and} \quad t^{\min}(e_{i+1}) - t^{\min}(e_1) \le \Delta T_{\max}$$
- Prevent repeated intermediate vertices on the active path stack; whenever $u_{i+1} = u_0$, emit an **elementary chronological cycle** annotated with bottleneck volume $\min_j c(e_j)$ and total cycle elapsed duration.
- **Explicit Decoy Audit:** Optionally run a fast static pass in background solely to diff `Static_Cycles \ Chronological_Cycles`, surfacing rejected `t_out < t_in` decoys in a collapsible drawer so investigators can verify why non-chronological loops were excluded.

### 6.5 Attribution Modes for Co-Mingled Accounts

To handle split/merge ambiguity in court filings transparently:
1. **`CHRONO_MAX_FLOW` (Upper-Bound Exposure):** Exact Time-Expanded Dinic flow; answers *"What is the maximum rupee amount of victim capital that could physically have reached each downstream mule?"* (Primary basis for initial Section 106 BNSS / CFCFRMS lien sizing).
2. **`FIFO` (First-In, First-Out Queue Simulation):** Maintains a chronological taint-tagged rupee queue inside each account; processes inflows and outflows strictly by timestamp.
3. **`PRO_RATA` (Instantaneous Balance Proportion):** Updates each account's tainted share $\rho_u(t) = \frac{\text{TaintedBalance}_u(t)}{\text{TotalBalance}_u(t)}$ on every credit, debiting $\rho_u(t) \cdot \text{amount}$ downstream.

---

## 7. ML Mule Detection Pipeline & Literature-Grounded Evaluation Plan

### 7.1 Dual-Branch Hybrid Architecture (ONNX Offline Inference)

Every resolved `bank_account` in a case graph is scored through two orthogonal, complementary models bundled as offline artifacts:

1. **Branch A — Extended Isolation Forest (EIF) (`eif_model.bin`):**
   - *Basis:* **Liu, Ting, & Zhou (ICDM 2008)** + **Hariri, Carrasco Kind, & Brunner (IEEE TKDE 2019/2021)**.
   - *Why EIF:* Operates purely on unlabeled tabular behavioral dynamics, uses random-slope hyperplanes to eliminate axis-parallel ghost-artifact bias between correlated velocity/drawdown metrics, and detects novel mule behavior patterns never seen in labeled training data.
   - *Output:* Normalized path-length anomaly score $s_{\text{EIF}}(u) \in [0, 1]$ via $2^{-\frac{E(h(x))}{c(\psi)}}$.
2. **Branch B — Inductive GraphSAGE + Edge-Attention (GAT) (`graphsage_gat_v1.onnx`):**
   - *Basis:* **Hamilton, Ying, & Leskovec (NeurIPS 2017)** (GraphSAGE inductive neighborhood aggregation) + **Veličković et al. (ICLR 2018)** (attention weighting over incoming/outgoing counterparties) + **Rossi et al. (ICML-GRL 2020)** (temporal encoding of $\Delta t$ between hops), grounded empirically in AML graph benchmarks (**Weber et al., Elliptic 2019**; **Altman et al., IBM AML NeurIPS 2023**).
   - *Why Inductive (Not Transductive GCN):* Transductive GCNs require all test nodes to exist inside the fixed training adjacency matrix. **GraphSAGE learns a shared aggregation operator $(\mathbf{W}_k, \mathbf{a}_k)$ over 2-hop ego-subgraphs**, enabling ArthChakra to score **brand-new, unseen Tier-2/Tier-3 mule accounts imported into a brand-new police FIR case** in milliseconds with zero retraining!
3. **Score Fusion & Explainable Reason Codes:**
   - $S_{\text{mule}}(u) = \alpha \cdot s_{\text{EIF}}(u) + (1 - \alpha) \cdot s_{\text{GNN}}(u)$ (default $\alpha = 0.45$, calibrated on public/LEA temporal validation).
   - **Per-Account Feature Attribution:** Computes TreeSHAP-style / leave-one-feature-out path perturbations for EIF and attention-weight inspection for GAT edges, emitting ranked plain-English **Reason Codes** (e.g., `RDR_15m = 97.4%`, `2-hop neighbor of seed victim outflow`, `Account age 18 days`).

### 7.2 Engineered Domain Feature Vector (14 Core Signals)

| Feature | Formula / Extraction | Domain Signal |
| :--- | :--- | :--- |
| `rdr_5m`, `rdr_15m`, `rdr_60m` | Mean $\frac{\text{Outflow}(t, t+\tau)}{\text{Inflow}(t)+\epsilon}$ across significant credits | Rapid pass-through drawdown within minutes of victim deposit |
| `tvb_1h` | Peak 1-hour tx count / median daily active tx rate | Sudden automated burst vs normal human cadence |
| `account_age_days` | Days from `account_open_date` (or first seen tx) to burst peak | Newly opened Tier-B/C shell/KYC mule identification |
| `dormancy_gap_days` | Max zero-activity gap immediately preceding first burst tx | Dormant account revival ("khata reactivation") |
| `pass_through_symmetry` | $1 - \frac{\lvert \sum \text{In} - \sum \text{Out}\rvert}{\sum \text{In} + \sum \text{Out} + \epsilon}$ | Near-1.0 indicates pure conduit, zero net savings |
| `fan_in_entropy`, `fan_out_entropy` | Normalized Shannon entropy $-\sum p_j \log_2 p_j / \log_2 k$ | Separates many-to-one victim collectors from one-to-many dispersers |
| `inter_arrival_cv` | $\sigma(\Delta t) / \mu(\Delta t)$ of outbound transfers | Low CV indicates scripted/PA Payout API dispersion |
| `round_amount_ratio` | Fraction of transfers divisible by ₹1,000 or ₹500 | Structured laundering splits |
| `night_activity_ratio` | Fraction of transactions between `23:00–05:00 IST` | Cross-timezone scam call-center/API operations |
| `coop_rrb_exit_ratio` | Share of outflows sent to `COOP_RRB` or `AEPS/ATM` channels | Deliberate routing toward low-CFCFRMS-latency Tier-3 exits |
| `utr_velocity_hops` | Min chronological hop distance from known complaint source | Structural proximity inside the temporal graph |

### 7.3 Strict Anti-Memorization Policy & Three-Tier Validation Framework

> **Hard Policy:** Synthetic fixtures created for hackathon testing (`fixtures/`) **MUST NEVER** be used to train, fit, tune hyperparameters on, or select ML model families, nor shall synthetic precision/recall/F1 numbers ever be cited as proof of real-world ML accuracy.

Instead, ML design and validation follow a rigorous **three-tier offline discipline**:

1. **Tier 1 — Literature & Inductive Generalization Justification:** Model choice (EIF + Inductive GraphSAGE/GAT) is derived from structural properties (cold-start inductive scoring on unseen police cases, class imbalance, temporal causality) proven in **Elliptic (Weber et al., 2019)** and **IBM AML (Altman et al., 2023)**.
2. **Tier 2 — Pre-Deployment Temporal-Split Benchmarking (Real/Public AML Corpora):** Offline weight training uses **strict temporal train/validation/test splits** (train on months $1\dots T-2$, calibrate on $T-1$, test on unseen future month $T$ with **disjoint account IDs**) on public large-scale AML benchmarks (IBM AML + Elliptic) and, during agency deployment, authorized anonymized state cyber-cell retrospective datasets—evaluated by **PR-AUC, Recall@Top-K (Top 20/50 triage budget), and False-Positive Rate on legitimate commercial merchants**.
3. **Tier 3 — Algorithmic & Monotonicity Invariant Testing on `fixtures/`:** On synthetic fixtures, automated tests verify **engineering invariants only**:
   - Deterministic ONNX feature vector extraction & zero NaN/Inf outputs;
   - **Inductive invariance:** Scoring an unseen account node in an isolated graph succeeds without model retraining;
   - **Monotonicity sanity checks:** Perturbing an account's drawdown delay from `24h` down to `5 min` or increasing `pass_through_symmetry` toward `1.0` produces a non-decreasing risk score;
   - **Human-in-the-Loop Gate:** No account can enter `bnss_freeze_notices` solely from `fused_risk_score`; `io_disposition` must be explicitly set to `APPROVED_FREEZE` by the Investigating Officer.

---

## 8. Verification & Acceptance Testing Strategy Against `fixtures/`

The blueprinted ingestion, normalization, chronological flow, and invariant-testing pipelines map 1-to-1 onto the synthetic Indian financial test suite located at `/home/dinosaur404/Projects/TNCYB-2026/fixtures/`:

| Fixture Path | Artifact Type & Realistic Quirks | Blueprint Component Tested | Expected Verification Outcome |
| :--- | :--- | :--- | :--- |
| `fixtures/bank_statements/csv/sbi_victim_account.csv` | SBI-style CSV (`DD MMM YYYY`, split Debit/Credit, multi-token UPI narrations) | Bank-profile CSV parser + narration UTR extractor + balance verifier | 100% row ingestion, exact running balance reconciliation, victim `RRN` keys extracted. |
| `fixtures/bank_statements/csv/hdfc_mule_layer1.csv` | HDFC-style CSV (split Withdrawal/Deposit, rapid drawdown burst + co-mingled decoy) | Cross-source UTR deduplication + RDR feature extraction + decoy isolation | Joins Victim SBI debit & PG settlement; computes `RDR_15m > 0.90`; rejects pre-fraud decoy `t_out < t_in`. |
| `fixtures/bank_statements/csv/icici_mule_layer2.csv` | ICICI-style CSV (`DD-MM-YYYY` dates, split `Withdrawal Amount (INR )` / `Deposit Amount (INR )` columns, circular layering legs & prior decoy transfer) | Split-column schema normalizer + Temporal cycle detector | Normalizes split withdrawal/deposit paise amounts; participates in valid chronological layering loop (`t_out >= t_in`) and isolates prior non-chronological decoy. |
| `fixtures/bank_statements/csv/gramin_coop_mule_layer3.csv` | Tier-3 RRB/Co-op CSV (`DD/MM/YYYY` dates, `Dr/Cr` single amount flag column, `DATE_ONLY` timestamps; cash deposit, UPI, IMPS, NEFT transfers) | `DR`/`CR` flag normalizer + Uncertainty-interval `DATE_ONLY` handling + Tier-3 exit tagging | Normalizes signed paise amounts; bounds `[00:00, 23:59]` linked via UTR without false rejection; flagged as `COOP_RRB` / `CASH_EXIT`. |
| `fixtures/bank_statements/pdf/axis_mule_layer2_vector.pdf` | 1-page **vector PDF** (top summary banner, split `Debit (INR)` / `Credit (INR)` columns) | Vector vs Raster classifier + Axis vector table parser + banner filtering | `extractable_chars > 0` bypasses OCR; top summary banner excluded from transaction rows; exact balance continuity passes. |
| `fixtures/bank_statements/pdf/coop_mule_layer3_scanned.pdf` | **Rasterized / scanned-style image-only PDF** (0 text chars, slight skew/noise/stamp feel) | Image-only detector + Deskew/CLAHE + Offline OCR + HITL QA Queue | Programmatically verified `0` extractable text chars & `>= 1` raster image/page; OCR recovers UTRs & amounts matching ground truth. |
| `fixtures/upi_logs/npci_psp_upi_logs.csv` | NPCI/PSP UPI log (12-digit `YDDDSSSSSSSS` RRNs [parser also supports expanded 12-digit sequential STAN], VPAs, MCCs, IP/device) | UPI RRN join + `DATE_ONLY` $\to$ `SECOND` timestamp precision upgrade | Upgrades bank statement rows to second-level precision; binds VPA handles to `bank_accounts`. |
| `fixtures/upi_logs/upi_dispute_extract.json` | NCRP/NPCI dispute JSON extract | JSON intake parser + victim seed initialization | Seeds source nodes $S$ and disputed UTR list automatically. |
| `fixtures/payment_gateway/razorpay_style_settlements.csv` | Razorpay-style CSV (`pay_`, `order_`, `setl_`, `settlement_utr`, paise/INR, fee + 18% GST) | PG fee-split conservation bridge (`gross - fee - gst == net`) | Bridges victim `acquirer_rrn` to Layer-1 `settlement_utr` cleanly despite MDR/GST deduction. |
| `fixtures/payment_gateway/cashfree_style_payouts.json` | Cashfree-style Payouts JSON (`transfer_id`, `utr`, beneficiary account/IFSC) | JSON payout parser + Layer-1 $\to$ Layer-2 edge creation | Links automated PA payout UTRs directly to ICICI/Axis Layer-2 mule credits. |
| `fixtures/ground_truth_scenarios.json` | Machine-readable expected graph flows, chronological cycles, and decoy rejection spec | End-to-end automated verification harness | Confirms exact chronological Max-Flow, detects valid loop, **rejects `t_out < t_in` decoy**, and validates Sec 94 BNSS freeze export list + Sec 63 BSA SHA-256 manifest (`fixtures/manifest.json`). |

---

*See [`../README.md`](../README.md) for the complete repository index and showcase summary.*
