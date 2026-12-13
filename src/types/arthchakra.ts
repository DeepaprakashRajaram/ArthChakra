export interface CaseRecord {
  case_id: string;
  ncrp_ack_no: string | null;
  fir_number: string | null;
  police_station: string;
  investigating_officer: string;
  created_at_utc: string;
  notes: string | null;
}

export interface EvidenceFileRecord {
  evidence_file_id: string;
  case_id: string;
  original_filename: string;
  source_type: string;
  bank_or_provider: string | null;
  sha256_hex: string;
  file_size_bytes: number;
  vault_rel_path: string;
  was_password_locked: number;
  ingested_by: string;
  ingested_at_utc: string;
}

export interface IngestSummary {
  evidence_file_id: string;
  profile_id: string;
  rows_ingested: number;
  balance_breaks: number;
  ocr_flagged_rows: number;
}

export interface BankAccountRecord {
  account_id: string;
  case_id: string;
  account_number_norm: string;
  ifsc_code: string | null;
  bank_name: string;
  bank_tier: string | null;
  account_type: string | null;
  holder_name: string | null;
  account_open_date: string | null;
  role_tag: string;
}

export interface TransactionRecord {
  txn_id: string;
  case_id: string;
  evidence_file_id: string;
  page_no: number | null;
  row_index: number;
  bbox_json: string | null;
  account_id: string;
  direction: string;
  amount_paise: number;
  balance_after_paise: number | null;
  txn_ts_min_us: number;
  txn_ts_max_us: number;
  ts_precision: string;
  channel: string;
  utr_rrn: string | null;
  counterparty_acct: string | null;
  counterparty_ifsc: string | null;
  counterparty_vpa: string | null;
  raw_narration: string;
  ocr_confidence: number;
  balance_verified: number;
  io_verified: number;
}

export interface PgSettlementRecord {
  pg_record_id: string;
  pg_provider: string;
  record_kind: string;
  payment_id: string | null;
  acquirer_rrn: string | null;
  settlement_utr: string | null;
  gross_amount_paise: number;
  fee_paise: number;
  gst_tax_paise: number;
  net_amount_paise: number;
}

export interface UtrLinkageEdge {
  edge_id: string;
  source_account_id: string;
  target_account_id: string;
  utr_rrn: string | null;
  transfer_amount_paise: number;
  effective_ts_min_us: number;
  effective_ts_max_us: number;
  linkage_confidence: number;
  linkage_method: string;
}

export interface OcrQaRow {
  transaction: TransactionRecord;
  crop_data_url: string | null;
}

export interface UnifiedLedgerData {
  accounts: BankAccountRecord[];
  transactions: TransactionRecord[];
  utr_linkages: UtrLinkageEdge[];
  pg_settlements: PgSettlementRecord[];
}

export interface ChronoCycle {
  cycle_id: string;
  node_sequence: string[];
  edge_ids: string[];
  bottleneck_paise: number;
  duration_seconds: number;
}

export interface RejectedDecoy {
  decoy_id: string;
  node_sequence: string[];
  edge_ids: string[];
  reason: string;
}

export interface EdgeFlowAttribution {
  edge_id: string;
  source_account_id: string;
  target_account_id: string;
  attributed_paise: number;
  effective_ts_min_us: number;
  ambiguous_same_day: boolean;
}

export interface FlowAnalysisResult {
  analysis_id: string;
  attribution_mode: string;
  total_tainted_paise: number;
  edge_flows: EdgeFlowAttribution[];
  detected_cycles: ChronoCycle[];
  rejected_decoys: RejectedDecoy[];
}

export interface MuleFeatureVector {
  rdr_5m: number;
  rdr_15m: number;
  rdr_60m: number;
  tvb_1h: number;
  account_age_days: number;
  dormancy_gap_days: number;
  pass_through_symmetry: number;
  fan_in_entropy: number;
  fan_out_entropy: number;
  inter_arrival_cv: number;
  round_amount_ratio: number;
  night_activity_ratio: number;
  coop_rrb_exit_ratio: number;
  utr_velocity_hops: number;
}

export interface MuleScoreRecord {
  score_id: string;
  account_id: string;
  model_version: string;
  eif_anomaly_score: number;
  gnn_structural_score: number;
  fused_risk_score: number;
  features?: MuleFeatureVector;
  reason_codes: string[];
  io_disposition: "UNREVIEWED" | "APPROVED_FREEZE" | "HOLD_WATCH" | "DISMISSED_LEGITIMATE";
}

export interface ExportBundleSummary {
  export_dir: string;
  notice_count: number;
  approved_accounts_count: number;
  bsa_manifest_sha256: string;
  files_written: string[];
}

export function formatPaiseInr(paise: number): string {
  const neg = paise < 0;
  const abs = Math.abs(paise);
  const rupees = Math.floor(abs / 100);
  const rem = abs % 100;
  return `${neg ? "-" : ""}₹${rupees.toLocaleString("en-IN")}.${rem.toString().padStart(2, "0")}`;
}

export function formatEpochUsIst(us: number): string {
  if (!Number.isFinite(us) || us <= 0) return "—";
  const d = new Date(Math.floor(us / 1000));
  return d.toLocaleString("en-IN", {
    timeZone: "Asia/Kolkata",
    year: "numeric",
    month: "short",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

export type RiskSeverity = "CRITICAL" | "HIGH" | "MEDIUM" | "LOW";

export function getRiskSeverity(score: number): RiskSeverity {
  if (score >= 0.85) return "CRITICAL";
  if (score >= 0.70) return "HIGH";
  if (score >= 0.45) return "MEDIUM";
  return "LOW";
}
