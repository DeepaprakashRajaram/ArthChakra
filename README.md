# ArthChakra

**ArthChakra** is a 100% offline, air-gapped financial forensics desktop workstation for Indian cybercrime investigators that unifies multi-bank statement ETL, chronological `t_out >= t_in` fund-flow tracing, ONNX mule scoring, and Section 94/106 BNSS + Section 63 BSA statutory export—with zero cloud uploads and zero outbound telemetry.

> **Hackathon Project:** Created for the **National Cyber Crime Investigation & Forensic Hackathon — Problem Statement 06 (PS-06 / TNCYB-2026)**.

---

## Why ArthChakra (vs. Existing Tools)

| Capability | Manual Excel | Cloud Analyzers (Perfios / Precisa) | Commercial LEA Tools (CypherSOL / iAcuity) | **ArthChakra** |
| :--- | :---: | :---: | :---: | :---: |
| **100% Offline / Air-Gapped** | Yes | No (cloud PII risk) | Partial / server-licensed | **Yes (zero-egress Tauri CSP)** |
| **Integer Paise Accounting (`1 INR = 100 paise`)** | Float errors | Credit-focused | Opaque | **Exact 64-bit `i64` / `i128`** |
| **Chronological Max-Flow (`t_out >= t_in`)** | No | No | Heuristic | **TEG Dinic + FIFO + Pro-Rata** |
| **Offline ML + Conformal Uncertainty** | No | Credit risk only | Rule-based | **EIF + LightGBM + Edge-GATv2 (`ort`)** |
| **Sec 63 BSA Row-Level Hash Provenance** | No | No | Report-level | **SHA-256 vault + hash-chained `audit_log`** |

**Scope & Honest Boundaries:** ArthChakra is a human-in-the-loop (HITL) investigative copilot, **not** an autonomous auto-freeze bot. No account can enter a Section 94/106 BNSS freeze notice without explicit Investigating Officer (`APPROVED_FREEZE`) disposition.

---

## 7-Stage Investigator Workflow

1. **Officer Login & RBAC (`auth`):** Local Argon2id + SQLite session management with forced temporary-password rotation and admin-only officer provisioning.
2. **Case Intake & Workspace:** Creates an isolated local case workspace linked to NCRP Acknowledgement / FIR metadata.
3. **Evidence Locker (Section 63 BSA):** Streaming SHA-256 ingestion into read-only `evidence_vault/<sha256>` across 10 Indian bank/UPI/PG TOML profiles (`SBI`, `HDFC`, `ICICI`, `Axis` vector PDF, `Co-op` CSV & scanned OCR PDF, `NPCI UPI`, `NCRP 1930`, `Razorpay`, `Cashfree`), with `gross - fee - gst == net` conservation checks.
4. **OCR HITL QA Queue:** Dual-path offline OCR (`ppocr_v4_det.onnx` + `ppocr_v4_rec.onnx` + `16×16` glyph fallback + IFSC/RRN lexicon correction) routing low-confidence rows for side-by-side crop verification.
5. **Unified Ledger:** Virtualized transaction table, timeline, and UTR/PG reconciliation bridges.
6. **Chronological Flow Graph (`t_out >= t_in`):** Interactive React Flow DAG with draggable node blocks, golden-hour time scrubber, `CHRONO_MAX_FLOW` / `FIFO` / `PRO_RATA` modes, cycle detection, and `t_out < t_in` decoy rejection.
7. **Mule Triage & Statutory Export:** Offline `ort` ONNX scoring (`Tuned EIF` + `Monotone LightGBM` + `Edge-Featured Temporal GATv2` + Platt Calibrator + 90% split-conformal bands + LOFO model drivers) feeding bank-wise Section 94/106 BNSS CSV/DOCX freeze bundles and Section 63 BSA hash manifests.

---

## Quickstart (Local Build & Verification)

### Prerequisites
- **Node.js** `>= 20` and `npm`
- **Rust** stable toolchain (`cargo`, `rustc`)
- **System ONNX Runtime** (`libonnxruntime.so.1.23` on Linux or `ORT_DYLIB_PATH`) + Tauri 2 system libraries (`webkit2gtk-4.1` on Linux)

### 1. Install Dependencies & Run Tests
```bash
npm install
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --all-targets
```

### 2. Build Standalone Offline Binary
```bash
cargo build --release --manifest-path src-tauri/Cargo.toml --features custom-protocol
./src-tauri/target/release/arthchakra
```

---

## Architecture & Repository Layout

- `src/` — React 19 + TypeScript + Tailwind v4 + React Flow + TanStack Virtual frontend (all fonts/assets bundled locally).
- `src-tauri/` — Rust core: SQLite 11-table canonical schema, Argon2id officer auth, SHA-256 custody vault, ETL parsers, Dinic TEG + Temporal DFS graph engine, `ort` ONNX inference, and BNSS/BSA exporters.
- `models/` — Offline ML & OCR artifacts (`eif_model.json`, `lgbm_mule_v1.onnx`, `edge_gatv2_v1.onnx`, `calibrator.json`, `conformal.json`, `feature_scaler.json`, `ocr/ppocr_v4_*.onnx`).
- `profiles/` — 10 TOML parser profiles for Indian banks, UPI PSPs, and Payment Gateways.
- `scripts/` — Reproducible Python training & ONNX parity export pipeline (`train_edge_gatv2_and_paysim.py`).
- `fixtures/` — Synthetic Indian cybercrime test suite (`manifest.json`, `ground_truth_scenarios.json`) used strictly for verification (excluded from ML training).
- `docs/` — Domain/legal research (`01`), comparative tool teardown (`02`), and desktop blueprint (`03`).
