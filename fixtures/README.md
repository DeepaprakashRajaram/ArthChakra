# PS-06 Synthetic Indian Financial Test Fixtures

This directory contains realistic, internally consistent, 100% synthetic Indian financial test fixtures for validating the **PS-06 Integrated Financial Investigation & Anti-Money Mule Platform** (ETL + OCR pipeline, chronological Max-Flow & cycle detection, Section 63 BSA SHA-256 evidence hashing, Section 94 BNSS freeze-list export, and ML mule feature extraction).

> **Note:** All names, account numbers, IFSC codes, VPAs, device IDs, and IP addresses are completely synthetic.

## Fixture Inventory & Schemas

| File | Format | Parser Profile | Purpose & Key Columns |
|---|---|---|---|
| `bank_statements/csv/sbi_victim_account.csv` | CSV | `sbi_csv_v1` | Victim account (`SBIN0004412`, `DD MMM YYYY`). Columns: `Txn Date, Value Date, Description, Ref No./Cheque No., Debit, Credit, Balance`. |
| `bank_statements/csv/hdfc_mule_layer1.csv` | CSV | `hdfc_csv_v1` | Layer-1 Mule (`HDFC0001842`, `DD/MM/YY`, Indian INR comma grouping). Columns: `Date, Narration, Chq./Ref.No., Value Dt, Withdrawal Amt., Deposit Amt., Closing Balance`. |
| `bank_statements/csv/icici_mule_layer2.csv` | CSV | `icici_csv_v1` | Layer-2 Mule (`ICIC0000419`, `DD-MM-YYYY`). Columns: `S No., Value Date, Transaction Date, Cheque Number, Transaction Remarks, Withdrawal Amount (INR ), Deposit Amount (INR ), Balance (INR )`. |
| `bank_statements/csv/gramin_coop_mule_layer3.csv` | CSV | `coop_csv_v1` | Tier-3 Rural/Co-op Mule (`GRBK0000108`, `DD/MM/YYYY`, `Dr/Cr` column). Columns: `Posting Date, Particulars, Instrument ID, Dr/Cr, Amount, Running Balance`. |
| `bank_statements/pdf/axis_mule_layer2_vector.pdf` | PDF (Vector) | `axis_vector_pdf_v1` | Layer-2 Mule (`UTIB0001428`) clean extractable vector PDF bank statement. |
| `bank_statements/pdf/coop_mule_layer3_scanned.pdf` | PDF (Scanned Raster) | `coop_scanned_ocr_pdf_v1` | Layer-3 Mule (`SHBK0000214`) image-only scanned statement (200 DPI, 1.05° skew, paper grain, blue bank stamp, JPEG artifacts, **0 embedded text characters**) to exercise the offline OCR pipeline. |
| `upi_logs/npci_psp_upi_logs.csv` | CSV | `npci_upi_v1` | NPCI/PSP UPI switch logs with valid 12-digit numeric RRNs (`YDDDSSSSSSSS`). Columns: `txn_timestamp, rrn_utr, payer_vpa, payee_vpa, payer_account_masked, payee_account_masked, payer_ifsc, payee_ifsc, amount_inr, txn_status, mcc, device_id, originating_ip`. |
| `upi_logs/upi_dispute_extract.json` | JSON | `ncrp_1930_json_v1` | NCRP / 1930 cybercrime complaint extracts (`NCRP-2026-KA-089412`, `NCRP-2026-MH-112045`) with disputed RRNs and Layer-1 trails. |
| `payment_gateway/razorpay_style_settlements.csv` | CSV | `razorpay_settlement_csv_v1` | Razorpay-style merchant ledger in paise (`amount_paise, fee_paise, tax_paise, debit_paise, credit_paise, rrn, settlement_utr`). |
| `payment_gateway/cashfree_style_payouts.json` | JSON | `cashfree_payout_json_v1` | Cashfree-style automated payout JSON (`transfer_id, utr, bene_account, bene_ifsc, amount_inr, transfer_mode`). |
| `ground_truth_scenarios.json` | JSON | `ground_truth_v1` | Machine-readable edge list, expected chronological cycles, rejected decoys, expected chronological Max-Flow, and mule indicators. |
| `manifest.json` | JSON | `manifest_v1` | File inventory with exact byte sizes, SHA-256 hashes, and parser profiles. |

## Embedded Investigation Scenarios

### Scenario A — Part-Time Job / Task Scam + Chronological Layering & Cycle (`2026-10-22`)
- **Initial Fraud (`INR 3,50,000.00`)**: `VICTIM_SBI` (`rohan.verma92@oksbi`) sends `INR 1,50,000.00` via direct UPI (`629510151201`, `629510170502`) to `MULE_L1_HDFC` (`HDFC0001842`), plus `INR 2,00,000.00` via Razorpay PG (`629510210411`, `629510234519`), settled net of fees (`INR 1,97,640.00`, UTR `HDFCR520261022004812`) into `MULE_L1_HDFC`.
- **Rapid Drawdown at Layer-1**: `MULE_L1_HDFC` (account age 12 days) disperses `97.80%` (`INR 3,40,000.00` / `3,47,640.00`) within 12 minutes to Layer-2 (`MULE_L2_ICICI` and `MULE_L2_AXIS`).
- **Layer-2 -> Layer-3 Dispersion**: `MULE_L2_ICICI` funds `PG_CASHFREE` (`ICIC629510420001`, `INR 1,20,000.00`) which immediately disburses via IMPS (`CFP629510441001`, `CFP629510452502`) to `MULE_L3_COOP_CSV` and `MULE_L3_COOP_SCAN`, alongside direct transfers from `MULE_L2_AXIS` and `MULE_L2_ICICI`.
- **Chronological Circular Layering (`t_out >= t_in`)**:
  - `MULE_L1_HDFC -> MULE_L2_AXIS -> MULE_L3_COOP_CSV -> MULE_L1_HDFC` (`10:24:30 -> 10:46:15 -> 11:02:10`, bottleneck `INR 52,000.00`).
  - `MULE_L1_HDFC -> MULE_L2_ICICI -> PG_CASHFREE -> MULE_L3_COOP_SCAN -> MULE_L1_HDFC` (`10:21:10 -> 10:42:00 -> 10:45:25 -> 11:04:00`, bottleneck `INR 50,000.00`).
- **Non-Chronological Decoys (`t_out < t_in`) — Must Be Rejected**:
  - `MULE_L2_ICICI -> MULE_L1_HDFC` on `2026-10-18` (`ICICN26291008412`, `INR 45,000.00`), 4 days *before* the `2026-10-22` fraud inflow.
  - `MULE_L3_COOP_CSV -> MULE_L2_AXIS` on `2026-10-19` (`IMPS629211050091`, `INR 25,000.00`), 3 days *before* the `2026-10-22` fraud inflow.
- **Expected Net Chronological Max-Flow (`VICTIM_SBI -> AGGREGATOR_MULE`)**: **`INR 3,20,000.00`** (`90,000 + 1,12,000 + 1,18,000`).

### Scenario B — Illegal Instant Loan App Extortion / UPI Cluster (`2026-10-24`)
- Five distinct victims send `INR 1,10,000.00` total (`629714051801`–`629714263305`) within a 21m15s burst into `MULE_L3_COOP_CSV` (`GRBK0000108`, account age **10 days**).
- `MULE_L3_COOP_CSV` draws down `96.82%` (`INR 1,06,500.00`) within 4m47s via UPI (`629714281011`) and IMPS (`GRBK629714312012`).

## How to Validate Against These Fixtures
1. **Evidence Hashing (Sec 63 BSA)**: Compute SHA-256 of every imported file and compare against `manifest.json`.
2. **ETL & OCR**: Parse CSVs and vector PDF (`axis_mule_layer2_vector.pdf`) directly; route `coop_mule_layer3_scanned.pdf` through OCR and reconcile every statement's running balance (`prev + credit - debit == next`).
3. **Chronological Graph Engine**: Build time-respecting edges and verify `expected_chronological_cycles` are detected, `expected_rejected_non_chronological_decoys` are rejected, and `VICTIM_SBI -> AGGREGATOR_MULE` Max-Flow equals `INR 3,20,000.00`.
4. **Mule Feature Extraction**: Verify `MULE_L1_HDFC` (age 12d, drawdown 97.80% in <12m) and `MULE_L3_COOP_CSV` (age 10d on Oct 24, 5-victim burst, drawdown 96.82% in <9m) trigger high-risk mule indicators.
