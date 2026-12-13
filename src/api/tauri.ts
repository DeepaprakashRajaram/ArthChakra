import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import type {
  CaseRecord,
  EvidenceFileRecord,
  ExportBundleSummary,
  FlowAnalysisResult,
  IngestSummary,
  MuleScoreRecord,
  OcrQaRow,
  UnifiedLedgerData,
} from "../types/arthchakra";

export const SESSION_EXPIRED_EVENT = "arthchakra:session-expired";

export interface SessionInfo {
  officer_id: string;
  username: string;
  display_name: string;
  role: "admin" | "officer";
  must_change_password: boolean;
}
export interface OfficerRecord {
  officer_id: string;
  username: string;
  display_name: string;
  role: "admin" | "officer";
  active: boolean;
  locked: boolean;
  must_change_password: boolean;
  created_at_utc: string;
}
export interface AuthStatus {
  initialized: boolean;
  session: SessionInfo | null;
  idle_timeout_secs: number;
}

/** Thin wrapper: a backend "SESSION_REQUIRED" means the session lapsed, so tell the app to lock. */
async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await tauriInvoke<T>(cmd, args);
  } catch (e) {
    if (String(e) === "SESSION_REQUIRED") window.dispatchEvent(new Event(SESSION_EXPIRED_EVENT));
    throw e;
  }
}

export const api = {
  authStatus: () => invoke<AuthStatus>("auth_status"),
  authSetup: (args: { username: string; displayName: string; password: string }) =>
    invoke<SessionInfo>("auth_setup", args),
  authLogin: (args: { username: string; password: string }) => invoke<SessionInfo>("auth_login", args),
  authLogout: () => invoke<void>("auth_logout"),
  authChangePassword: (args: { currentPassword: string; newPassword: string }) =>
    invoke<SessionInfo>("auth_change_password", args),
  listOfficers: () => invoke<OfficerRecord[]>("auth_list_officers"),
  createOfficer: (args: { username: string; displayName: string; role: "admin" | "officer"; tempPassword: string }) =>
    invoke<void>("auth_create_officer", args),
  setOfficerActive: (args: { officerId: string; active: boolean }) => invoke<void>("auth_set_officer_active", args),
  setOfficerRole: (args: { officerId: string; role: "admin" | "officer" }) => invoke<void>("auth_set_officer_role", args),
  resetOfficerPassword: (args: { officerId: string; tempPassword: string }) =>
    invoke<void>("auth_reset_password", args),
  unlockOfficer: (args: { officerId: string }) => invoke<void>("auth_unlock_officer", args),

  createCase: (args: {
    ncrpAckNo?: string;
    firNumber?: string;
    policeStation: string;
    investigatingOfficer: string;
    notes?: string;
  }) => invoke<CaseRecord>("create_case", args),

  listCases: () => invoke<CaseRecord[]>("list_cases"),

  ingestEvidencePaths: (args: {
    caseId: string;
    filePaths: string[];
    password?: string;
  }) => invoke<IngestSummary[]>("ingest_evidence_paths", args),

  listEvidenceFiles: (caseId: string) =>
    invoke<EvidenceFileRecord[]>("list_evidence_files", { caseId }),

  getOcrQaQueue: (caseId: string) => invoke<OcrQaRow[]>("get_ocr_qa_queue", { caseId }),

  submitOcrCorrection: (args: {
    caseId: string;
    patch: {
      txn_id: string;
      direction: string;
      amount_paise: number;
      balance_after_paise: number | null;
      raw_narration: string;
      utr_rrn: string | null;
    };
  }) => invoke<void>("submit_ocr_correction", args),

  getUnifiedLedger: (caseId: string) =>
    invoke<UnifiedLedgerData>("get_unified_ledger", { caseId }),

  runFlowAnalysis: (args: {
    caseId: string;
    sourceAccounts: string[];
    targetAccounts: string[];
    mode: "CHRONO_MAX_FLOW" | "FIFO" | "PRO_RATA";
    maxHops: number;
  }) => invoke<FlowAnalysisResult>("run_flow_analysis", args),

  runMuleScoring: (caseId: string, seedAccounts: string[]) =>
    invoke<MuleScoreRecord[]>("run_mule_scoring", { caseId, seedAccounts }),

  setMuleDisposition: (args: {
    caseId: string;
    accountId: string;
    disposition: "UNREVIEWED" | "APPROVED_FREEZE" | "HOLD_WATCH" | "DISMISSED_LEGITIMATE";
  }) => invoke<void>("set_mule_disposition", args),

  exportStatutoryBundle: (args: {
    caseId: string;
    outputDir: string;
  }) => invoke<ExportBundleSummary>("export_statutory_bundle", args),

  getCaseAnalysis: (caseId: string) =>
    invoke<{ flow_result: FlowAnalysisResult | null; mule_scores: MuleScoreRecord[] }>("get_case_analysis", { caseId }),

  verifyCaseAuditChain: (caseId: string) =>
    invoke<number>("verify_case_audit_chain", { caseId }),
};
