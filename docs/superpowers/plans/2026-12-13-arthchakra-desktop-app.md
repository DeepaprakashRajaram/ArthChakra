# ArthChakra Desktop Application Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (native inline execution) to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build **ArthChakra**, a 100% offline, air-gapped Tauri 2 + React 19 + Rust + SQLite + ONNX Runtime (`ort`) desktop application for Indian cybercrime financial forensics and anti-money mule investigation, verified end-to-end against `fixtures/`.

**Architecture:** A Tauri 2 desktop application with a React 19 + TypeScript + Tailwind CSS frontend (7-stage Investigator Workspace) communicating via typed Tauri IPC commands to a multi-threaded Rust core (`tokio` + `rayon`). The Rust core enforces Section 63 BSA SHA-256 evidence custody and hash-chained `audit_log` in embedded SQLite, runs a declarative TOML-profiled ETL + offline image-preprocessing/ONNX OCR pipeline, solves Time-Expanded Graph (TEG) Dinic Max-Flow (`t_out >= t_in`) + Bounded Temporal DFS cycle detection, scores accounts via offline Extended Isolation Forest + Inductive GraphSAGE/GAT (`ort`), and exports bank-wise Section 94/106 BNSS freeze packages and Section 63 BSA manifests.

**Tech Stack:** Tauri 2 (`tauri = "2"`), Rust (`rusqlite` bundled, `sha2`, `csv`, `toml`, `regex`, `chrono`, `lopdf`, `image`, `ort`, `serde`, `serde_json`, `rayon`, `tokio`, `uuid`, `zip`), React 19, TypeScript, Vite, Tailwind CSS, Vitest.

**Spec:** `docs/03_DESKTOP_APPLICATION_BLUEPRINT.md`, `docs/01_DOMAIN_AND_TECHNICAL_RESEARCH.md`, `fixtures/README.md`, `fixtures/ground_truth_scenarios.json`, `fixtures/manifest.json`.

## Global Constraints

1. **100% Offline / Zero Egress:** Tauri CSP locked to `default-src 'self'; connect-src 'self' ipc: http://ipc.localhost`. Zero outbound HTTP clients (`reqwest`, telemetry, auto-updaters, cloud APIs) in runtime binary.
2. **Integer Paise Accounting:** All currency values stored and computed in 64-bit signed integer paise (`BIGINT`, `1 INR = 100 paise`). No IEEE-754 floating-point arithmetic in balances, PG fee/GST splits, or Max-Flow capacities.
3. **Section 63 BSA Chain-of-Custody:** Streaming SHA-256 on file import into read-only `evidence_vault/<sha256>`, append-only hash-chained `audit_log`, and `(evidence_file_id, page_no, row_index, bbox_json)` provenance on every transaction row.
4. **Canonical 11-Table Schema:** Exact tables `cases`, `evidence_files`, `audit_log`, `bank_accounts`, `vpa_handles`, `transactions`, `pg_settlements`, `utr_linkages`, `flow_analyses`, `mule_scores`, `bnss_freeze_notices`.
5. **Dual-Path ETL + Offline OCR:** 10 TOML bank/log/PG profiles, 12-digit RRN (`YDDDSSSSSSSS` + expanded STAN) and 16–22 char NEFT/RTGS UTR extraction, PG `gross - fee - gst == net` bridging, intra-statement balance continuity checks, and side-by-side OCR HITL QA queue.
6. **Chronological Graph Engine (`t_out >= t_in`):** Time-Expanded Graph (TEG) + Dinic Max-Flow (`CHRONO_MAX_FLOW`, `FIFO`, `PRO_RATA`), Bounded Temporal DFS cycle detector + `t_out < t_in` decoy rejection, `DATE_ONLY` intervals `[00:00:00, 23:59:59.999999 IST]` upgraded to `SECOND` precision via NPCI RRN joins.
7. **Inductive ML & Anti-Memorization:** 14-feature extractor + offline ONNX (`ort`) EIF + Inductive GraphSAGE/GAT with plain-English reason codes. Never train or tune on `fixtures/`.
8. **Human-in-the-Loop Statutory Export:** Explicit IO disposition (`APPROVED_FREEZE`) required before any account enters Section 94/106 BNSS freeze packages or Section 63 BSA hash manifests.

## Review Focus

1. **Integer Paise Parsing with Indian Comma Grouping (`1,97,640.00`):** Must parse without float rounding (`19764000` paise) and reject malformed decimals cleanly.
2. **Expanded 12-Digit STAN vs Legacy `YDDDSSSSSSSS` RRN:** Parser must accept any 12-digit numeric RRN without rejecting non-Julian `YDDD` prefixes.
3. **`DATE_ONLY` vs `SECOND` Timestamp Uncertainty:** Uncorroborated `DATE_ONLY` rows use `[00:00:00 IST, 23:59:59.999999 IST]` and upgrade to `SECOND` precision when joined with NPCI UPI logs; same-day `DATE_ONLY` pairs are tagged `AMBIGUOUS_SAME_DAY_ORDER`.
4. **PG Fee-Split Conservation:** Razorpay `gross - fee - gst == net` (`10000000 - 100000 - 18000 == 9882000` paise per payment, `19764000` paise settled) must bridge `acquirer_rrn` to `settlement_utr` without requiring gross==net equality.
5. **Strict Anti-Freeze Gate:** Accounts with `UNREVIEWED`, `HOLD_WATCH`, or `DISMISSED_LEGITIMATE` disposition must never appear in exported Section 94/106 BNSS freeze notices.

---

### Task 1: Toolchain Check & Tauri 2 + React 19 Workspace Scaffold
**Files:**
- Create: `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src/main.tsx`, `src/App.tsx`, `src/index.css`
- Create: `src-tauri/Cargo.toml`, `src-tauri/build.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`
- Verify: `cargo check` in `src-tauri/`, `npm run build` in root.

### Task 2: Storage, Section 63 BSA Custody Vault & Hash-Chained Audit Log (TDD)
**Files:**
- Create: `src-tauri/src/models/mod.rs`, `src-tauri/src/storage/mod.rs`, `src-tauri/src/storage/schema.sql`, `src-tauri/src/storage/vault.rs`
- Test: `src-tauri/src/storage/tests.rs`
- Interfaces: `Storage::open(path)`, `Storage::create_case(...)`, `Storage::ingest_evidence_file(...)`, `Storage::append_audit_log(...)`, `Storage::verify_audit_chain(case_id)`.

### Task 3: Declarative TOML Bank Profiles & Narration/UTR/VPA/IFSC Extractors (TDD)
**Files:**
- Create: `profiles/banks/*.toml` (all 10 profiles)
- Create: `src-tauri/src/etl/mod.rs`, `src-tauri/src/etl/profiles.rs`, `src-tauri/src/etl/extractors.rs`, `src-tauri/src/etl/paise.rs`
- Test: `src-tauri/src/etl/tests_extractors.rs`
- Interfaces: `parse_paise(str) -> Result<i64>`, `extract_utr_rrn(narration, ref_col) -> Option<String>`, `extract_vpa(text)`, `extract_ifsc(text)`, `classify_channel(narration)`.

### Task 4: CSV, JSON, Vector PDF & Offline Image-Preproc/ONNX OCR Parsers + Balance Verifier (TDD)
**Files:**
- Create: `src-tauri/src/etl/csv_parser.rs`, `src-tauri/src/etl/json_parser.rs`, `src-tauri/src/etl/pdf_vector.rs`, `src-tauri/src/etl/pdf_ocr.rs`, `src-tauri/src/etl/reconcile.rs`
- Create: `models/ocr_char_cnn.onnx` (trained offline on synthetic font glyphs, never on `fixtures/`)
- Test: `src-tauri/src/etl/tests_parsers.rs`
- Interfaces: `ingest_and_parse_file(storage, case_id, file_path, profile_override, password) -> Result<IngestSummary>`, `reconcile_case(storage, case_id) -> Result<ReconcileSummary>`, `apply_ocr_correction(storage, case_id, txn_id, officer_id, patch)`.

### Task 5: Chronological Graph Engine — TEG + Dinic Max-Flow, FIFO/Pro-Rata & Bounded Temporal DFS (TDD)
**Files:**
- Create: `src-tauri/src/graph/mod.rs`, `src-tauri/src/graph/teg.rs`, `src-tauri/src/graph/dinic.rs`, `src-tauri/src/graph/attribution.rs`, `src-tauri/src/graph/cycles.rs`
- Test: `src-tauri/src/graph/tests.rs`
- Interfaces: `run_chronological_flow(storage, case_id, source_accounts, target_accounts, mode, max_hops) -> Result<FlowAnalysisResult>`.

### Task 6: Inductive ML Engine (14 Features + Offline ONNX EIF & GraphSAGE/GAT) & Statutory Exporters (TDD)
**Files:**
- Create: `models/eif_model.json`, `models/graphsage_gat_v1.onnx`, `models/feature_scaler.json` (generated from synthetic non-fixture AML distribution)
- Create: `src-tauri/src/ml/mod.rs`, `src-tauri/src/ml/features.rs`, `src-tauri/src/ml/eif.rs`, `src-tauri/src/ml/gnn_onnx.rs`, `src-tauri/src/ml/scorer.rs`
- Create: `src-tauri/src/export/mod.rs`, `src-tauri/src/export/bnss.rs`, `src-tauri/src/export/bsa.rs`
- Test: `src-tauri/src/ml/tests.rs`, `src-tauri/src/export/tests.rs`
- Interfaces: `score_case_accounts(storage, case_id) -> Result<Vec<MuleScoreRecord>>`, `set_io_disposition(storage, case_id, account_id, disposition, officer_id)`, `export_bnss_bsa_bundle(storage, case_id, output_dir, officer_id) -> Result<ExportBundleSummary>`.

### Task 7: Typed Tauri IPC Commands & 7-Stage Investigator React UI
**Files:**
- Create: `src-tauri/src/commands/mod.rs` (wired in `src-tauri/src/lib.rs`)
- Create: `src/types/arthchakra.ts`, `src/api/tauri.ts`, `src/components/StageNav.tsx`, `src/pages/CaseCreation.tsx`, `src/pages/EvidenceLocker.tsx`, `src/pages/OcrQaQueue.tsx`, `src/pages/UnifiedLedger.tsx`, `src/pages/FlowGraphExplorer.tsx`, `src/pages/MuleTriageQueue.tsx`, `src/pages/StatutoryExporter.tsx`
- Test: `src/__tests__/app.test.tsx` (Vitest)

### Task 8: End-to-End Acceptance Verification Against `fixtures/` & Rust Review
**Files:**
- Create: `src-tauri/tests/fixtures_acceptance.rs`
- Run: `cargo test` (including `fixtures_acceptance`), `npm test`, `npm run build`, `cargo tauri build` (or `cargo build --release`), and `review-rust` audit.
