# 01 — Domain & Technical Research: Integrated Financial Investigation & Anti-Money Mule Platform (PS-06)

> **Scope:** Comprehensive technical, operational, mathematical, and Indian statutory research underpinning **PS-06 ("Integrated Financial Investigation & Anti-Money Mule Platform")** of the National Cyber Crime Investigation & Forensic Hackathon.  
> **Note:** This document establishes the domain and algorithmic foundation for the offline desktop blueprint in [`03_DESKTOP_APPLICATION_BLUEPRINT.md`](03_DESKTOP_APPLICATION_BLUEPRINT.md). No application source code is implemented in this repository.

---

## Table of Contents

1. [Executive Context: The Scale of Financial Cybercrime in India](#1-executive-context-the-scale-of-financial-cybercrime-in-india)
2. [Indian Financial Cybercrime Typologies & Money Mule Mechanics](#2-indian-financial-cybercrime-typologies--money-mule-mechanics)
3. [Real-World Indian Investigative & Evidentiary Workflows](#3-real-world-indian-investigative--evidentiary-workflows)
4. [Heterogeneous Financial Data Formats & Identifier Schemas](#4-heterogeneous-financial-data-formats--identifier-schemas)
5. [Core Technical Pillar I: Unified ETL & OCR Normalization Pipeline](#5-core-technical-pillar-i-unified-etl--ocr-normalization-pipeline)
6. [Core Technical Pillar II: Chronological Flow Network & Cycle Detection Algorithms](#6-core-technical-pillar-ii-chronological-flow-network--cycle-detection-algorithms)
7. [Core Technical Pillar III: Hybrid Unsupervised & Inductive Graph ML Mule Detection](#7-core-technical-pillar-iii-hybrid-unsupervised--inductive-graph-ml-mule-detection)
8. [References & Statutory / Academic Citations](#8-references--statutory--academic-citations)

---

## 1. Executive Context: The Scale of Financial Cybercrime in India

According to operational telemetry published by the **Indian Cyber Crime Coordination Centre (I4C)** under the Ministry of Home Affairs (MHA), financial cybercrime in India has transitioned from isolated card-skimming incidents to industrial-scale, automated fund-laundering networks:

- **Annual Victim Losses:** Citizens reported **₹22,845 crore** in cyber fraud losses across 2024 (~19.18–22.68 lakh NCRP complaints) and **₹22,495 crore** across 2025 (~24.02–28.15 lakh complaints). While complaint volume rose ~24% year-over-year, aggregate loss plateaued primarily due to real-time lien interventions through the **1930 / CFCFRMS** mechanism.
- **Dominant Loss Vectors:** Investment and task scams account for roughly **75%–76%** of total financial losses, followed by "Digital Arrest" coercion scams (~9%) and sextortion/loan-app extortion (~4%).
- **The Investigative Bottleneck ("Golden Hour" Dispersion):** Criminal syndicates dissipate victim deposits across **3 to 6+ banking layers within 15 to 120 minutes** using automated payout APIs, bulk IMPS/UPI scripts, and thousands of rented Tier-2/Tier-3 bank accounts. Meanwhile, Investigating Officers (IOs) at Cyber Crime Police Stations (CCPS), State Cyber Cells, and Economic Offences Wings (EOW) still reconcile multi-bank PDFs, CSVs, and payment gateway spreadsheets manually in Microsoft Excel—taking days or weeks per FIR while funds exit via cash ATMs, P2P crypto desks, or cross-border channels.

PS-06 directly addresses this asymmetry: unifying heterogeneous bank, UPI, and payment gateway records into an **offline, forensically sound, chronologically exact financial graph and ML triage engine**.

---

## 2. Indian Financial Cybercrime Typologies & Money Mule Mechanics

### 2.1 Primary Fraud Typologies Driving Mule Demand

| Typology | Social Engineering & Technical Vector | Fund Collection Rail | Dispersion & Cash-Out Pattern |
| :--- | :--- | :--- | :--- |
| **UPI Scam Frauds** | **Collect-request spoofing** ("Enter PIN to receive ₹5,000 refund"), malicious QR codes, screen-sharing RATs/remote-desktop apps (AnyDesk/TeamViewer), and lookalike **merchant VPAs** (`@okaxis`, `@ybl`, `@paytm`) impersonating military/OLX buyers, electricity boards, or courier services. | Direct P2P/P2M UPI push/collect into Tier-1 mule accounts or compromised merchant QR codes. | Rapid fan-out via **sub-₹1,00,000 UPI splits** (respecting daily/per-tx UPI caps) into 5–15 Layer-2 accounts within 10–30 minutes, followed by IMPS/NEFT consolidation. |
| **Illegal Instant Loan App Extortions** | Unlicensed Chinese/offshore-linked APK loan apps sideloaded via WhatsApp/SMS links; exfiltrate victim contacts, gallery, and call logs; disburse predatory 7-day micro-loans (e.g., ₹3,000 disbursed on ₹5,000 principal) and extort multiples via morphed-photo defamation to victim contacts. | **Payment Aggregator (PA) virtual accounts / Payout APIs** (cycling through rotating shell merchant MIDs on Razorpay/Cashfree/PayU-like rails or rogue Nidhi/NBFC aggregators). | Automated **API-driven payouts** from collection MIDs -> shell current accounts -> multi-hop IMPS/RTGS layering -> USDT/crypto OTC brokers or hawala settlement. |
| **Part-Time Job / Task Scams** | Telegram/WhatsApp outreach offering ₹50/task for YouTube/Google Maps likes; initial ₹150–₹500 "trust payouts" come from legitimate-looking or Layer-1 accounts, followed by "prepaid merchant welfare tasks" escalating from ₹5,000 to ₹50,00,000+ across fake trading/crypto dashboards. | Dynamic **rotating bank accounts / UPI IDs / PA payment links** shared per deposit window in Telegram groups. | Massive **many-to-one fan-in** into rented Tier-2/Tier-3 savings/current accounts, triggering instantaneous **burst drawdown** (`>95%` within `<15 min`) across Layer-2/3 mules across multiple states before bank fraud alerts fire. |

### 2.2 Money Mule Recruitment Tiers

Indian investigators encounter three distinct classes of mule accounts, each leaving different forensic and KYC signatures:

1. **Tier A — First-Degree / Knowingly Rented ("Commission Mules"):**
   - Recruited from college students, gig workers, or financially distressed individuals in Tier-2/Tier-3 towns (and known cyber-syndicate corridors) for **1%–5% commission** or fixed ₹3,000–₹15,000/month rent.
   - Account holder hands over the **SIM card, ATM debit card, net-banking credentials, and cheque book** ("kit") to a local mule herder ("khata supplier").
   - *Forensic signature:* Sudden transition from low-value local ATM/UPI lifestyle spend (or dormancy) to high-velocity interstate UPI/IMPS inflows from dozens of unrelated victims; login IPs/device IMEIs abruptly shift to a different state or CGNAT hub.
2. **Tier B — Compromised KYC / Synthetic / Unwitting Intermediaries:**
   - Opened using coerced or stolen Aadhaar/PAN e-KYC (often under pretext of PMJDY benefits, fake job onboarding, or SIM-swap identity theft), or unwitting **P2P crypto/gaming sellers** whose accounts receive tainted Layer-1/2 funds as consideration for USDT trades on Binance/KuCoin/Telegram OTC desks.
   - *Forensic signature:* Newly opened account (`account_age < 90 days`) with minimal initial balance (`₹0–₹1,000`) immediately receiving structured high-value transfers, or genuine merchant/P2P accounts showing sudden anomalous inbound spikes mixed with normal activity.
3. **Tier C — Shell / Udyam-MSME Merchant Current Accounts:**
   - Sole-proprietorship current accounts opened using instant online **Udyam MSME Registration** certificates, Shop & Establishment licenses, or rented GSTINs for fictitious "traders/enterprises" (e.g., *Shree Balaji Enterprises*, *Kisan Agro Solutions*).
   - Higher daily RTGS/NEFT/IMPS limits (₹10 lakh–₹5 crore+) enable **Layer-2 aggregation** and **Payment Gateway merchant onboarding (MIDs)** without triggering retail savings thresholds immediately.
   - *Forensic signature:* Zero genuine vendor/payroll/utility/GST outflows; 100% pass-through symmetry (`total_outflow / total_inflow ≈ 0.96–1.00`), high round-tripping or RTGS consolidation to bulk bullion/crypto/shell exporters.

### 2.3 Multi-Layer Fund Dispersion Mechanics (Layer 1 → Layer 2 → Layer 3+)

```
[Victim Account (SBI)]
        │  UPI P2M / Collect / IMPS (t0)
        ▼
[Layer-1 Mule (HDFC Savings / PA MID)]  <── Golden Hour Window (t0 + 2m to 15m)
   ├──► Split 40% via IMPS ──► [Layer-2 Mule A (ICICI Current / Udyam Shell)]
   ├──► Split 35% via UPI  ──► [Layer-2 Mule B (Axis Savings)]
   └──► Split 25% via NEFT ──► [Layer-2 Mule C / Cashfree Payout]
                                     │
                                     ▼  (t0 + 20m to 180m)
                   [Layer-3 Regional / Co-op / RRB Mules]
                   (Gramin Bank / Co-op Bank / Micro-ATM / AePS)
                                     │
        ┌────────────────────────────┼────────────────────────────┐
        ▼                            ▼                            ▼
  [ATM / Micro-ATM             [Circular Layering /         [Crypto P2P / Angadia /
   Cash Withdrawal]             Round-Tripping Loop]         Shell Export Remittance]
```

**Why Tier-2/Tier-3 Co-operative & Regional Rural Banks (RRBs) appear heavily at Layer 3:**  
While Tier-1 private/public banks (HDFC, ICICI, SBI, Axis) have rapidly integrated **CFCFRMS APIs** and **RBIH MuleHunter.ai** behavioral alerts, many district co-operative banks, urban co-operative banks, and smaller RRBs still rely on **batch/email nodal officer workflows** and lack real-time automated lien APIs. Syndicates deliberately route funds from Tier-1 Layer-1/2 accounts into Tier-3 co-op/RRB accounts or **AePS (Aadhaar Enabled Payment System) / Micro-ATM cash-out points** to defeat real-time 1930 freezes.

---

## 3. Real-World Indian Investigative & Evidentiary Workflows

### 3.1 Why Manual Excel Reconciliation Fails

In a typical Cyber Crime Police Station (CCPS), an Investigating Officer handling a single ₹50 lakh task-scam FIR receives:
- Victim's 1–2 bank statements (PDF/CSV),
- NCRP/CFCFRMS transaction trail dumps (multi-sheet Excel with truncated narrations),
- 15 to 80+ Layer-1/2/3 bank statements arriving asynchronously over weeks via email replies from Nodal Officers in wildly incompatible formats (scanned passbooks, password-locked PDFs, multi-line SBI/Co-op tables, CSVs).

Officers manually convert PDFs with ad-hoc online tools (creating **severe data-leakage and chain-of-custody risks**), copy-paste rows into Excel, extract 12-digit UTRs via brittle `MID()`/`FIND()` formulas, run `VLOOKUP` across sheets, and manually trace FIFO/Pro-Rata allocations. This workflow suffers from four systemic failures:
1. **Non-chronological misattribution:** Simple `VLOOKUP` or pivot sums match outbound credits/debits by amount or date without verifying `t_out >= t_in`, falsely attributing pre-existing balances or unrelated deposits to the victim's trail.
2. **Broken evidentiary chain of custody:** Uploading sensitive KYC and bank statements to free online PDF-to-Excel websites violates data confidentiality and contaminates digital evidence provenance.
3. **Missed circular layering & multi-case syndicates:** Spreadsheets cannot detect 4-hop circular loops or cross-account structural anomalies across 50+ statements.
4. **Slow Section 94 / 106 BNSS turnaround:** Manually drafting bank-wise freeze lists and KYC requisition notices introduces hours or days of delay.

### 3.2 End-to-End Statutory & Operational Workflow (Post-July 2024 Legal Regime)

With the enforcement of the new Indian criminal codes on **July 1, 2024**—the **Bharatiya Nagarik Suraksha Sanhita (BNSS), 2023** and the **Bharatiya Sakshya Adhiniyam (BSA), 2023**—financial cybercrime investigations follow a strict statutory pipeline:

| Stage | Operational / Portal Action | Statutory / Evidentiary Instrument | Technical Requirement for PS-06 Platform |
| :--- | :--- | :--- | :--- |
| **1. Intake & Golden Hour Lien** | Victim calls **1930** or files on **NCRP** (`cybercrime.gov.in`). **CFCFRMS** propagates disputed UTRs to destination banks to place an immediate **lien / hold** on disputed funds. | I4C CFCFRMS SOP & RBI Fraud Reporting Guidelines | Ingest NCRP/CFCFRMS complaint dumps & UTR lists directly into case workspace. |
| **2. Statutory Requisition & Account Freeze** | IO issues formal written orders to Bank Nodal Officers / Payment Aggregators requesting certified account statements, KYC/AOF, IP/device logs, and **debit freeze / lien continuation** on suspect mule layers. | **Section 94 BNSS, 2023** *(replaced Sec 91 CrPC, 1973)*: power to summon/order production of electronic records/documents.<br>**Section 106 BNSS, 2023** *(replaced Sec 102 CrPC)*: power to seize/attach suspected proceeds of crime (courts distinguish Sec 94 production vs Sec 106 freeze, so police SOPs pair Sec 94 + Sec 106 references and report seizures to the Magistrate). | **One-click Bank-Wise Suspect Mule Freeze List & Notice Package** (CSV/PDF/DOCX), separating *disputed layer amount (lien)* vs *full debit freeze* justification with exact UTR trail & timeline. |
| **3. Evidence Acquisition & Tamper-Evident Preservation** | Bank Nodal Officers & PAs return PDFs/CSVs/JSON logs via official police email or physical media; IO imports files into investigative workspace. | **Section 63 BSA, 2023** *(replaced Sec 65B IEA, 1872)* + **Schedule Certificate (Part A & Part B)**: explicitly requires **cryptographic hash value** (`SHA-256` / `SHA-1` / `MD5`) of the electronic record.<br>**Section 2A Bankers' Books Evidence Act (BBEA), 1891**: dual certificate by Branch Manager/Principal Accountant & Computer System In-Charge. | **Automatic SHA-256 hashing on file import** (`evidence_files` ledger), immutable append-only audit log, and **row-level provenance** (`evidence_file_id`, `page_no`, `row_index`, `file_sha256`) supporting Part A/Part B BSA exhibit generation. |
| **4. Multi-Source Reconciliation & Attribution** | IO links victim outflow -> PG/UPI -> Layer-1 -> Layer-2 -> Layer-3 accounts, eliminates unrelated legitimate traffic, detects circular round-tripping, and prioritizes high-risk mule nodes. | Chronological fund-flow traceability standard for Magistrate remand & chargesheet (Sec 193 BNSS). | Unified canonical ledger, OCR human-review queue, **chronological (`t_out >= t_in`) Max-Flow & cycle engine**, explainable ML mule risk triage. |
| **5. Chargesheet Exhibits & Court Presentation** | IO compiles annotated link diagrams, net capital transfer tables, bank-wise freeze schedules, and verified hash manifests for the Magistrate / Sessions Court. | **Section 63 BSA Part A/B Hash Report** + **Sec 2A BBEA** certified bank printouts + visual exhibits. | Deterministic offline export of PDF forensic dossier, GraphML/SVG link graphs, and hash-verified exhibit bundle. |

---

## 4. Heterogeneous Financial Data Formats & Identifier Schemas

### 4.1 Indian Bank Statement Variations (PDF & CSV)

Indian bank statements exhibit severe structural heterogeneity across public-sector, private, and regional banks:

| Bank / Tier | Typical Export Formats | Date Format Variants | Amount / Balance Schema | Narration & Reference Quirks |
| :--- | :--- | :--- | :--- | :--- |
| **State Bank of India (SBI)** | CSV/XLS (YONO/Corporate), e-PDF (often password-protected) | `DD MMM YYYY` (e.g., `14 Oct 2025`), `DD/MM/YYYY` | Split `Debit` / `Credit` columns; commas in Indian grouping (`1,25,000.00`) or standard; trailing `Cr`/`Dr` on balance in older exports. | Multi-line wrapped descriptions: `TO TRANSFER-UPI/DR/428719304512/RAMESH K/SBIN/ramesh@oksbi/Task1--` |
| **HDFC Bank** | CSV, XLS, Tab-delimited TXT, Vector PDF | `DD/MM/YY` or `DD/MM/YYYY` | Split `Withdrawal Amt.` / `Deposit Amt.` / `Closing Balance`; blank cells vs `0.00`. | Narration prefixes: `UPI-MULE ACCOUNT-9876543210@YBL-HDFC0001234-428719304513-PAYMENT`, `IMPS-428719305100-ICIC0000456-ACC...` |
| **ICICI Bank** | CSV/XLS (Corporate/Retail), Vector PDF | `DD-MM-YYYY HH:MM:SS` or `DD/MM/YYYY` | Either `Withdrawal Amt (INR)` / `Deposit Amt (INR)` OR single `Transaction Amount` + `Dr/Cr` (`CR`/`DR`) flag column. | Multi-token slashes: `UPI/428719305999/P2M/SHELL TRADERS/paytmqr...@paytm/AXISBANK` or `MMT/IMPS/428719306111/...` |
| **Axis Bank** | Vector PDF (multi-page repeating headers/footers), CSV | `DD-MM-YYYY` | `Debit`, `Credit`, `Balance` with `DR`/`CR` indicators; header/footer page summaries (`Opening Balance`, `Total Debit`) that must NOT be ingested as transactions! | `UPI/P2A/428719306500/SUNITA DEVI/SBIN0004122` or `NEFT/AXICN25287123456/VENDOR PAY` |
| **Tier-2/3 Co-op & Regional Rural Banks (RRBs)** | **Scanned/rasterized paper passbook PDFs** (skewed, stamped, low DPI, thermal dot-matrix font), unformatted TXT/CSV | `DD/MM/YY`, `DD.MM.YYYY`, inconsistent 2-digit years | Single `Amount` + `DR/CR` or merged `Particulars` text wrapping into `Chq No`; missing timestamps (date-only). | Truncated narrations (`BY CLG`, `UPI/42871930...`, `AEPS CW/UID...`), bilingual headers (Hindi/Marathi/Tamil/English), bank clerk stamps overlapping digits. |

**Common PDF Ingestion Edge Cases:**
1. **Password-protected statements:** Indian banks encrypt customer PDFs with deterministic formulas (e.g., PAN uppercase, `DDMMYYYY` DOB, first 4 letters of name + `DDMM`, or 11-digit CIF/Customer ID). An offline tool must support batch password hints and interactive unlock without sending PDFs externally.
2. **Vector vs. Rasterized PDFs:** Corporate/net-banking PDFs contain selectable text streams, whereas seized branch passbook scans (`coop_mule_layer3_scanned.pdf`) contain **0 extractable text characters** and embedded JPEG/TIFF/PNG page images requiring full image pre-processing + OCR.
3. **Summary/Footer Row Contamination:** Multi-page PDFs repeat column headers and inject `Carried Forward` / `Brought Forward` / `Page Total` rows that will corrupt balance-continuity checks if not filtered out.

### 4.2 NPCI UPI Identifier & Transaction Log Schemas

#### A. The 12-Digit UPI RRN / UTR Structure (and Its High-Volume Evolution)
In NPCI's Unified Payments Interface (UPI) and IMPS rails, the **12-digit Retrieval Reference Number (RRN)**—commonly displayed in consumer apps and bank statements as **UTR / UPI Ref No**—serves as the primary cross-institution join key:

- **Legacy / Traditional NPCI Construct (`YDDDSSSSSSSS`):**
  - `Y` (1 digit): Last digit of calendar year (e.g., `4` for 2024, `5` for 2025).
  - `DDD` (3 digits): Julian day of the year (`001`–`365`, or `366` in leap years; e.g., `287` = Oct 14).
  - `SSSSSSSS` (8 digits): System Trace Audit Number (STAN) sequence assigned by the remitting/PSP switch.
  - *Example:* `528719304512` → Year `2025`, Julian day `287`, STAN `19304512`.
- **Modern NPCI Expanded Construct (`SSSSSSSSSSSS`):**
  - Because India's UPI volume exceeded 100 million daily transactions per major PSP switch (exhausting the 8-digit daily STAN ceiling of $10^8 - 1$), NPCI instructed member banks and PSPs to **treat all 12 digits as an expanded STAN/switch-managed unique sequence** and **remove strict `YDDD` date validation** in parsers.
  - **Architectural Consequence for PS-06:** Parsers MUST accept any 12-digit numeric string (`\b\d{12}\b`) in UPI/IMPS context as a candidate RRN/UTR without rejecting non-Julian prefixes, while optionally using `YDDD` (when within valid `001–366` bounds matching the transaction year) as a secondary heuristic confidence boost!

#### B. Bank-Specific NEFT / RTGS UTR Formats
Unlike 12-digit UPI/IMPS RRNs, NEFT and RTGS settlements use **16-to-22-character alphanumeric UTRs** encoding the originating bank IFSC prefix, channel/year/Julian date, and sequence:
- **NEFT (16 chars):** `<4-char Bank Code><1-char channel/N><2-digit Year><3-digit Julian Day><6-digit seq>` or similar bank variants (e.g., `SBIN225287419012`, `HDFCN25287104921`, `AXICN25287123456`).
- **RTGS (22 chars):** `<4-char Bank Code>R<1-char><YYYYMMDD><8-digit seq>` (e.g., `HDFCR52025101451902341`, `ICICR52025101488210455`).
- Regex normalization must match `\b[A-Z]{4}[A-Z0-9]{12,18}\b` alongside 12-digit UPI/IMPS RRNs (`\b\d{12}\b`).

#### C. UPI PSP & NPCI Dispute Log Fields
Law enforcement receives structured CSV/JSON extracts from NPCI and PSP apps (PhonePe, Google Pay, Paytm, BHIM):
- **Identifiers:** `rrn` / `upi_txn_id` (35-char NPCI hex/alphanumeric UUID like `YBL...` / `AXI...`), `payer_vpa`, `payee_vpa` (`@okaxis`, `@oksbi`, `@ybl`, `@ibl`, `@axl`, `@paytm`), `payer_bank_ifsc`, `payee_bank_ifsc`, `payer_account_masked`, `payee_account_masked`.
- **Merchant & Telemetry:** `mcc` (Merchant Category Code: e.g., `0000` for P2P, `5411` grocery, `5999`/`7399` miscellaneous/business services often abused by shell merchants, `6012` financial institutions), `initiation_mode` (`00` Default, `01` QR, `04` Intent, `05` Secure QR), `txn_type` (`PAY` vs `COLLECT`), `device_id` / `imei`, `ip_address` (IPv4/IPv6 + CGNAT port), `geo_lat_lon`, `timestamp_ist` (millisecond precision `ISO-8601 +05:30`).

### 4.3 Payment Gateway / Payment Aggregator (PA) Export Schemas

Fraud syndicates increasingly mask Layer-1 victim collection behind compromised or shell **Payment Aggregator MIDs** (Razorpay, Cashfree, PayU style), then use automated **Payouts APIs** to spray funds into mule accounts:

| Field / Concept | Razorpay-Style Settlement CSV | Cashfree-Style Payouts JSON/CSV | Forensic Reconciliation Requirement |
| :--- | :--- | :--- | :--- |
| **Entity IDs** | `payment_id` (`pay_...`), `order_id` (`order_...`), `settlement_id` (`setl_...`), `merchant_id` | `transfer_id` (`cf_...` / merchant ref), `bene_id`, `batch_transfer_id` | Link victim's `pay_` collection -> batch `setl_` -> bank-level `settlement_utr`. |
| **Currency Units** | API/raw exports use **integer paise** (`100000` = ₹1,000.00); dashboard CSVs often use **decimal INR** (`1000.00`). | Usually decimal INR float/string (`"25000.00"`), occasionally paise in webhook logs. | Mandatory **unit-normalization rule** (`amount_paise BIGINT` internally as exact 64-bit integer to avoid IEEE-754 floating-point drift!). |
| **Fee & GST Split** | `amount` (gross captured), `fee` (MDR), `tax` (18% GST on MDR), `net_settlement = amount - fee - tax`. | `amount` (net disbursed to mule), `service_charge`, `service_tax`. | Crucial graph conservation invariant: **₹1,00,000 paid by victim (`pay_`) arrives as ₹97,640 in mule bank (`setl_`)** after 2% MDR + 18% GST. Naive exact-amount matching fails without fee/tax tolerance! |
| **Bank Join Key** | `settlement_utr` (16–22 char NEFT/RTGS UTR hitting merchant's nodal/current bank account) + `acquirer_rrn` (12-digit card/UPI RRN from victim). | `utr` / `bank_utr` (12-digit IMPS/UPI RRN or 16–22 char NEFT UTR hitting beneficiary mule account). | Enables bridging the **PA black box**: Victim Bank (`acquirer_rrn`) → PA (`pay_` / `setl_`) → Layer-1 Mule Current Account (`settlement_utr`) → Cashfree Payout (`utr`) → Layer-2 Mule. |

---

## 5. Core Technical Pillar I: Unified ETL & OCR Normalization Pipeline

To eliminate brittle manual spreadsheets while maintaining forensic admissibility, the ETL pipeline must convert arbitrary heterogeneous artifacts into a **single canonical relational transaction model** with full byte-level provenance:

1. **Forensic Intake & Hashing:** Compute **SHA-256** of the raw file immediately upon import (`evidence_files` table), lock read-only file hash, and log acquisition metadata (`imported_by`, `timestamp_utc`, `source_agency`) per **Section 63 BSA**.
2. **Dual-Path PDF Ingestion Router:**
   - **Page-level Vector vs. Raster Classifier:** Inspect each PDF page for extractable character count and font streams. If `char_count > threshold` and bounding boxes align cleanly, route to **Vector Table Extractor** (e.g., `pdfplumber` / `pdfium` / `lopdf` coordinate clustering). If `char_count == 0` or embedded full-page raster images dominate, route to **Image Pre-Processing + OCR**.
   - **Scanned Passbook Pre-Processing:** DPI normalization (300 DPI upsampling), **deskewing** (Hough transform / projection profile angle correction), **CLAHE** (Contrast Limited Adaptive Histogram Equalization) to suppress paper folds and bank clerk stamps, morphological horizontal/vertical line detection for table cell segmentation, and **dual-engine OCR** (e.g., bundled offline **PaddleOCR** PP-OCRv4 or **Tesseract 5 LSTM** trained on tabular financial digits + `tessedit_char_whitelist` for amount/date columns).
3. **Bank-Profile Registry & Multi-Line Narration Stitching:**
   - Declarative **YAML/TOML bank profile templates** mapping column aliases (`Withdrawal Amt.` / `Debit` / `Dr`), date formats, header/footer exclusion regexes (`Carried Forward`, `Opening Balance`), and continuation-line stitching (merging wrapped description lines that lack a leading valid date).
4. **Regex & Deterministic Narration Parser:**
   - Extracts `channel` (`UPI`, `IMPS`, `NEFT`, `RTGS`, `AEPS`, `ATM`, `CHQ`, `PG_SETTLEMENT`), `utr_rrn` (12-digit or 16–22 char alphanumeric), `counterparty_vpa`, `counterparty_ifsc`, `counterparty_account`, and `counterparty_name`.
5. **Arithmetic Balance Continuity & Confidence Scoring:**
   - For every sequential row $i$ in a bank statement: verify $|\,B_{i-1} + \text{Credit}_i - \text{Debit}_i - B_i\,| \le 1\text{ paise}$.
   - Any row failing balance continuity—or exhibiting low OCR mean character confidence (`< 0.88`) or ambiguous date parsing—is flagged for the **Interactive Human-in-the-Loop (HITL) Verification Queue** (side-by-side PDF crop vs extracted row), preventing silent OCR hallucinations from entering the graph or legal notices.
6. **Cross-Source UTR Deduplication & Linkage:**
   - A single movement from Victim SBI → Layer-1 HDFC appears in *both* the Victim's SBI statement (debit), the Layer-1 HDFC statement (credit), and optionally the NPCI UPI log (`rrn`). The canonical model preserves all raw source records (`raw_transactions`) while materializing a deduplicated **`canonical_transfers`** edge keyed by `(utr_rrn, amount_paise)` (with PG fee-adjusted linking where `pay_id` bridges `acquirer_rrn` to `settlement_utr`).

---

## 6. Core Technical Pillar II: Chronological Flow Network & Cycle Detection Algorithms

### 6.1 Why Static Flow Graphs Fail Forensically

Suppose Account $A$ sends ₹1,00,000 to $B$ at **10:00 AM**, and $B$ had previously sent ₹1,00,000 to $C$ at **09:00 AM** (one hour *before* receiving funds from $A$). A naive static graph draws edges $A \xrightarrow{₹1\text{L}} B \xrightarrow{₹1\text{L}} C$ and computes a Maximum Flow of ₹1,00,000 from $A$ to $C$—even though **causally and chronologically, $A$'s money could never have funded $B \to C$**. Worse, if $C$ later sends ₹1,00,000 to $A$ at **11:00 AM**, static cycle detection flags $A \to B \to C \to A$ as a circular money-laundering loop, creating a **forensic false positive** that can collapse under cross-examination in court.

**Fundamental Chronological Invariant:**  
For every multi-hop directed path or cycle $v_0 \xrightarrow{e_1} v_1 \xrightarrow{e_2} v_2 \dots \xrightarrow{e_k} v_k$, every intermediate transfer must satisfy:
$$t_{\text{out}}(e_{i+1}) \ge t_{\text{in}}(e_i) \quad \forall\, i \in \{1, \dots, k-1\}$$
(Strictly speaking, if timestamp precision differs across sources—e.g., second-level UPI logs vs date-only Tier-3 Co-op statements—each transaction carries an uncertainty interval $[t^{\min}, t^{\max}]$, and feasibility requires $t^{\max}_{\text{out}} \ge t^{\min}_{\text{in}}$, flagged transparently as an *exact-timestamp* vs *same-day-coarse* link).

### 6.2 Modeling the Financial Network & Time-Expanded Graph (TEG)

Let the raw transaction ledger induce a **temporal directed capacitated multigraph** $G = (V, E)$, where:
- $V$: resolved financial accounts (and optionally PG settlement hubs / cash-exit sinks).
- $E$: deduplicated canonical transfers $e = (u, v, c(e), [t^{\min}(e), t^{\max}(e)], \text{utr})$, where $c(e) \in \mathbb{Z}_{>0}$ is the amount in **paise**.

To solve exact **Chronological Maximum Flow** using standard Ford-Fulkerson / Edmonds-Karp / Dinic algorithms without violating $t_{\text{out}} \ge t_{\text{in}}$, we construct a **Time-Expanded Graph (TEG)** $G_{\text{TEG}} = (V_{\text{TEG}}, E_{\text{TEG}})$:

1. **Event-Time Node Splitting:** For each account $u \in V$, collect the sorted distinct event timestamps $t_1 < t_2 < \dots < t_{m_u}$ of all inflows/outflows touching $u$. Create time-indexed vertices $(u, t_1), (u, t_2), \dots, (u, t_{m_u})$.
2. **Holdover (Resting Balance) Edges:** Add directed temporal carry-forward edges $(u, t_j) \to (u, t_{j+1})$ with capacity equal to the account's maximum observed resting liquidity (or $\infty$ when tracing unrestricted co-mingled capacity, or capped by actual resting balance $B_u(t_j)$ when enforcing **balance-constrained taint attribution**).
3. **Transfer Edges:** Each real transfer $e = (u, v, c, t)$ becomes a single directed edge $(u, t_{\text{dep}}) \to (v, t_{\text{arr}})$ with capacity $c(e)$.
4. **Super-Source & Super-Sink:** Connect super-source $S^*$ to the victim account's initial fraud outflow time-nodes $(s, t_0)$, and connect all time-nodes of target sink/cash-out accounts $(d, t_j)$ to super-sink $T^*$.

**Theorem (Exact Chronological Equivalence):**  
Because every edge in $G_{\text{TEG}}$ moves strictly forward (or non-decreasing) in time $t$, **$G_{\text{TEG}}$ is a Directed Acyclic Graph (DAG)** (with simultaneous-timestamp ties broken consistently). Every $S^* \to T^*$ augmenting path found by **Dinic's Algorithm** ($O(V_{\text{TEG}}^2 E_{\text{TEG}})$, typically milliseconds for thousands of case nodes) or **Edmonds-Karp** automatically satisfies $t_{\text{out}} \ge t_{\text{in}}$ at every hop and computes the **provable upper bound of net capital transfer** from victim(s) $S^*$ to suspect exit cluster $T^*$.

### 6.3 Multi-Hop Circular / Layering Loop Detection

While $G_{\text{TEG}}$ is acyclic in time-space, **account-level round-tripping** (e.g., $A \to B \to C \to A$ where $t_{AB} \le t_{BC} \le t_{CA}$) corresponds to paths in $G_{\text{TEG}}$ starting at $(A, t_{\text{start}})$ and returning to $(A, t_{\text{end}})$ with $t_{\text{end}} \ge t_{\text{start}}$.
- Standard **Johnson's Cycle-Finding Algorithm** on a static graph ignores timestamps and generates exponentially many invalid non-chronological cycles.
- Instead, we run a **Bounded Temporal DFS (Time-Respecting Johnson Variant)** on the adjacency lists sorted by timestamp:
  - For each start edge $e_1 = (u_0, u_1, t_1)$, explore outgoing edges $e_{i+1} = (u_i, u_{i+1}, t_{i+1})$ via binary search over timestamps satisfying $t_{i+1} \ge t_i$ and $t_{i+1} - t_1 \le \Delta T_{\max}$ (e.g., 72 hours), up to hop bound $K_{\max}$ (e.g., 6–8 hops).
  - Track active account set on the current DFS stack to report **elementary chronological cycles** ($u_k = u_0$) with net loop volume $\min_i c(e_i)$ and loop duration $t_k - t_1$.
  - Any candidate cycle containing a reversal $t_{i+1} < t_i$ is mathematically pruned and optionally logged as a **rejected non-chronological decoy** for investigator transparency.

### 6.4 Split / Merge Co-Mingling & Attribution Caveats

When a Layer-2 mule account receives ₹50,000 of **tainted** victim money at 10:00 AM and ₹50,000 of **untainted** legitimate money at 10:05 AM, then sends ₹60,000 to Layer-3 $X$ at 10:10 AM and ₹40,000 to $Y$ at 10:15 AM, fungibility of bank balances creates an accounting ambiguity. No single heuristic is legally universal; therefore an investigative platform must expose three explicit, court-explainable attribution modes:
1. **Chronological Max-Flow Bound (Worst-Case Exposure):** Computes the maximum mathematically possible tainted capital reaching $X$ or $Y$ under conservation of flow (used to size provisional **Section 106 BNSS / CFCFRMS liens** so no suspect escape hatch is under-frozen).
2. **FIFO (First-In, First-Out / "Clayton's Case" Rule):** Attributes outflows strictly to the earliest unspent inflows in chronological order (common in Indian forensic accounting & banking jurisprudence).
3. **Pro-Rata (LIBR / Poisoning-Weighted Proportion):** Attributes each outflow proportionally to the tainted-vs-clean share of the account's instantaneous balance immediately prior to the debit (minimizes over-freezing innocent counterparties in mixed commercial accounts).

---

## 7. Core Technical Pillar III: Hybrid Unsupervised & Inductive Graph ML Mule Detection

### 7.1 Why Traditional Supervised / Transductive ML Fails on Cybercrime Mule Data

Deploying ML for Indian cybercrime investigators presents four structural realities that dictate model family selection:
1. **Extreme Label Scarcity & Delayed Ground Truth:** In an active investigation, an IO has a few confirmed Layer-1 victim targets, dozens of unverified Layer-2/3 accounts, and zero comprehensive negative labels ("confirmed non-mules"). Purely supervised classifiers overfit to past fraud waves.
2. **Cold-Start Unseen Accounts (Inductive Requirement):** Syndicates constantly open fresh Tier-2/3 accounts and shell Udyam accounts. **Transductive** graph models (such as vanilla spectral GCNs, Kipf & Welling 2017) learn fixed node embeddings tied to a static graph Laplacian and **cannot score newly imported accounts or unseen case graphs without full-graph retraining**. An offline desktop tool *must* use an **inductive** architecture.
3. **Concept Drift & Channel Shift:** Fraudsters shift rapidly from UPI collect-requests to PA payout cycling to AePS cash-outs.
4. **Evidentiary Explainability:** Police and courts cannot freeze a citizen's bank account based on an opaque neural score; every risk score must decompose into human-auditable **reason codes** (e.g., *"98.4% drawdown within 11 minutes; 14 distinct geographic inflows; account age 19 days"*).

### 7.2 Hybrid Architecture: Extended Isolation Forest (EIF) + Inductive GraphSAGE / Temporal GAT

Grounded in published AML and anomaly-detection literature, PS-06 combines two complementary model branches:

1. **Branch A — Tabular Behavioral Outlier Detection via Extended Isolation Forest (EIF):**
   - *Literature Grounding:* Standard **Isolation Forest** (**Liu, Ting, & Zhou, ICDM 2008**) isolates anomalies in $O(n)$ time via random axis-parallel splits—ideal for unlabeled, heavily skewed tabular fraud data where anomalies are "few and different." **Extended Isolation Forest (EIF)** (**Hariri, Carrasco Kind, & Brunner, IEEE TKDE 2019/2021**) replaces axis-aligned cuts with **random-slope hyperplanes**, eliminating well-documented rectangular ghost-region artifacts along feature axes (critical when velocity and drawdown ratio are strongly correlated).
   - *Role:* Scores every account independently against learned behavioral baselines, requiring **zero labels** at inference time and generalizing robustly across banks.
2. **Branch B — Relational / Structural Mule Scoring via Inductive GraphSAGE & Temporal Attention:**
   - *Literature Grounding:* **GraphSAGE** (**Hamilton, Ying, & Leskovec, NeurIPS 2017**) learns parameterized **neighborhood aggregation functions** ($\text{MEAN}$, $\text{POOL}$, or attention-weighted aggregators) rather than per-node embeddings. Combined with edge/attention weighting (**Graph Attention Networks — GAT, Veličković et al., ICLR 2018**) and continuous-time interaction encoding (**Temporal Graph Networks — TGN, Rossi et al., ICML-GRL 2020**), an inductive GNN computes risk embeddings for **any unseen account in a brand-new offline case graph** in a single forward pass—validated on real-world and large-scale AML benchmarks such as **Elliptic** (**Weber et al., 2019**, demonstrating GNN + Random Forest/tabular complementarity) and **IBM AML / AMLSim** (**Altman et al., NeurIPS 2023**, demonstrating multi-hop smurfing/fan-in-fan-out/cycle recognition via GNNs).

### 7.3 Domain-Grounded Feature Engineering (Account & Temporal-Graph Signals)

| Feature Category | Exact Mathematical Definition | Cybercrime Mule Rationale |
| :--- | :--- | :--- |
| **Rapid Drawdown Ratio ($\text{RDR}_\tau$)** | $\frac{1}{\lvert \mathcal{I} \rvert}\sum_{t \in \mathcal{I}} \frac{\text{Outflow}(t, t+\tau)}{\text{Inflow}(t) + \epsilon}$ clipped to $[0,1]$, for $\tau \in \{5\text{m}, 15\text{m}, 60\text{m}\}$ | Mules retain near-zero resting balance ("pass-through pipe"); $\text{RDR}_{15\text{m}} > 0.90$ strongly separates mules from payroll/retail accounts. |
| **Transaction Velocity Burst ($\text{TVB}$)** | $\frac{\max_{w=1\text{h}} \text{tx\_count}(w)}{\text{baseline\_daily\_tx\_rate} + 1}$ & Captures sudden transition from dormant/low-activity account to automated burst dispersion. |
| **Account Age & Dormancy-to-Burst Ratio** | $\Delta t_{\text{age}} = t_{\text{last\_tx}} - t_{\text{open}}$ (if KYC open date available) and $\Delta t_{\text{dormant}}$ before burst | Tier-B/C accounts are frequently `< 90 days` old or revived after `> 180 days` of zero activity. |
| **Pass-Through Symmetry ($S_{\text{io}}$)** | $1 - \frac{\lvert \sum \text{In} - \sum \text{Out} \rvert}{\sum \text{In} + \sum \text{Out} + \epsilon}$ | Values $\approx 1.0$ indicate pure conduit behavior rather than wealth accumulation or consumption. |
| **Fan-In / Fan-Out Shannon Entropy ($H_{\text{in}}, H_{\text{out}}$)** | $-\sum_{j} p_j \log_2 p_j$ over counterparty volume shares | Layer-1 task-scam collectors show high $H_{\text{in}}$ (many unrelated victims) and low $H_{\text{out}}$ (concentrated upstream aggregators); Layer-2 dispersers invert this ($H_{\text{in}}$ low, $H_{\text{out}}$ high). |
| **Temporal Inter-Arrival & Round-Amount Fraction** | $\text{CV}(\Delta t_{\text{inter-tx}})$, fraction of transfers ending in `000` or exact split ratios | Automated Payout APIs and script-driven IMPS dispersion exhibit low inter-arrival jitter and structured rounding. |
| **2-Hop Chronological Neighborhood Features** | GraphSAGE aggregation over incoming (`t_in <= t`) and outgoing (`t_out >= t`) neighbor RDR, centrality, and bank-tier diversity | Enables inductive detection of Layer-2/3 accounts even when their individual statement looks moderately sparse. |

### 7.4 Strict Anti-Memorization & Evaluation Discipline

A common failure mode in hackathon ML prototypes is training or selecting models on a small synthetic dataset and reporting `99% F1` from memorization. This research explicitly prohibits that anti-pattern:
1. **Model-family selection** is anchored in inductive graph properties, unlabeled anomaly physics (EIF), and published large-scale AML benchmarks (**Elliptic**, **IBM AML**), **not** accuracy on synthetic test fixtures.
2. **Pre-trained offline ONNX weights** shipped with the desktop application are trained on large-scale, temporally split real/benchmark financial graphs (with domain feature standardization), while **synthetic fixtures in `fixtures/` are used strictly for software invariant testing** (schema parsing, chronological ordering $t_{\text{out}} \ge t_{\text{in}}$, feature computation accuracy, monotonicity sanity checks—e.g., increasing drawdown speed must monotonically non-decrease risk score—and zero-crash ONNX inference).
3. **Human-in-the-Loop Legal Guardrail:** ML scores rank suspect accounts for investigator review; **no automated legal freeze is ever triggered without explicit IO sign-off** and supporting statutory provenance.

---

## 8. References & Statutory / Academic Citations

### Indian Statutory & Regulatory Framework
1. **Bharatiya Sakshya Adhiniyam (BSA), 2023** — Section 63 (Admissibility of electronic records; Schedule Certificate Part A [custodian + cryptographic hash value] & Part B [expert verification]), effective July 1, 2024 (replacing Section 65B, Indian Evidence Act, 1872).
2. **Bharatiya Nagarik Suraksha Sanhita (BNSS), 2023** — Section 94 (Summons/order to produce documents or electronic communications; replacing Section 91 CrPC, 1973) & Section 106 (Power of police officer to seize certain property / report freezing actions to Magistrate; replacing Section 102 CrPC, 1973).
3. **Bankers' Books Evidence Act, 1891** — Section 2(8) & Section 2A (Certified copies of computer-generated bank printouts requiring Branch Manager/Principal Accountant & Computer System In-Charge certificates).
4. **MHA / I4C Annual Cybercrime Operational Briefings (2024–2025)** — NCRP, 1930 Helpline, CFCFRMS, Suspect Registry, Samanvaya, Pratibimb, and I4C–RBIH *MuleHunter.ai* collaboration.
5. **NPCI UPI / IMPS Technical Guidelines** — 12-digit RRN/UTR evolution from `YDDDSSSSSSSS` (Julian + 8-digit STAN) to expanded 12-digit `SSSSSSSSSSSS` STAN without strict `YDDD` validation.

### Machine Learning & Graph Theory Literature
6. **Liu, F. T., Ting, K. M., & Zhou, Z.-H. (2008).** *Isolation Forest.* IEEE International Conference on Data Mining (ICDM).
7. **Hariri, S., Carrasco Kind, M., & Brunner, R. J. (2019/2021).** *Extended Isolation Forest.* IEEE Transactions on Knowledge and Data Engineering (TKDE), 33(4), 1479–1489.
8. **Hamilton, W. L., Ying, R., & Leskovec, J. (2017).** *Inductive Representation Learning on Large Graphs (GraphSAGE).* Advances in Neural Information Processing Systems (NeurIPS 30).
9. **Veličković, P., Cucurull, G., Casanova, A., Romero, A., Liò, P., & Bengio, Y. (2018).** *Graph Attention Networks (GAT).* International Conference on Learning Representations (ICLR).
10. **Rossi, E., Chamberlain, B., Frasca, F., Eynard, D., Monti, F., & Bronstein, M. (2020).** *Temporal Graph Networks for Deep Learning on Dynamic Graphs.* ICML Workshop on Graph Representation Learning (GRL+).
11. **Weber, M., Domeniconi, G., Chen, J., Weidele, D. K. I., Bellei, C., Robinson, T., & Leiserson, C. E. (2019).** *Anti-Money Laundering in Bitcoin: Experimenting with Graph Convolutional Networks for Financial Forensics (Elliptic).* KDD Workshop on Anomaly Detection in Finance.
12. **Altman, E., Blanuša, J., von Niederhäusern, L., Egressy, B., Anghel, A., & Atasu, K. (2023).** *Realistic Synthetic Financial Transactions for Anti-Money Laundering Models (IBM AML).* Advances in Neural Information Processing Systems (NeurIPS Datasets & Benchmarks).
13. **Dinic, E. A. (1970) / Edmonds, J., & Karp, R. M. (1972).** Maximum Flow algorithms; **Johnson, D. B. (1975).** *Finding all the elementary circuits of a directed graph.* SIAM Journal on Computing.
