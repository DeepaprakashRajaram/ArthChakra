import { useCallback, useEffect, useMemo, useState } from "react";
import { api, type SessionInfo } from "./api/tauri";
import { CaseHeader } from "./components/CaseHeader";
import { StageNav, type StageStatus } from "./components/StageNav";
import { InlineAlert } from "./ui";
import { ChangePasswordDialog } from "./components/ChangePassword";
import { OfficerAdmin } from "./pages/OfficerAdmin";
import { CaseCreation } from "./pages/CaseCreation";
import { EvidenceLocker } from "./pages/EvidenceLocker";
import { FlowGraphExplorer } from "./pages/FlowGraphExplorer";
import { MuleTriageQueue } from "./pages/MuleTriageQueue";
import { OcrQaQueue } from "./pages/OcrQaQueue";
import { StatutoryExporter } from "./pages/StatutoryExporter";
import { UnifiedLedger } from "./pages/UnifiedLedger";
import type {
  CaseRecord,
  EvidenceFileRecord,
  ExportBundleSummary,
  FlowAnalysisResult,
  IngestSummary,
  MuleScoreRecord,
  OcrQaRow,
  UnifiedLedgerData,
} from "./types/arthchakra";

type Disposition = "APPROVED_FREEZE" | "HOLD_WATCH" | "DISMISSED_LEGITIMATE";
interface AppError {
  message: string;
  detail: string;
}
const toError = (message: string, e: unknown): AppError => ({ message, detail: String(e) });

interface WorkbenchProps {
  officer: SessionInfo;
  theme: "light" | "dark";
  onToggleTheme: () => void;
  onLock: () => void;
  onOfficerUpdate: (o: SessionInfo) => void;
}

export function Workbench({ officer: session, theme, onToggleTheme, onLock, onOfficerUpdate }: WorkbenchProps) {
  const [view, setView] = useState<"pipeline" | "officers">("pipeline");
  const [pwOpen, setPwOpen] = useState(false);
  const [stage, setStage] = useState(1);
  const [cases, setCases] = useState<CaseRecord[]>([]);
  const [activeCaseId, setActiveCaseId] = useState<string | null>(null);
  const [evidenceFiles, setEvidenceFiles] = useState<EvidenceFileRecord[]>([]);
  const [summaries, setSummaries] = useState<IngestSummary[]>([]);
  const [ocrRows, setOcrRows] = useState<OcrQaRow[]>([]);
  const [ledger, setLedger] = useState<UnifiedLedgerData | null>(null);
  const [flowResult, setFlowResult] = useState<FlowAnalysisResult | null>(null);
  const [muleScores, setMuleScores] = useState<MuleScoreRecord[]>([]);
  const [exportBundle, setExportBundle] = useState<ExportBundleSummary | null>(null);
  const [auditCount, setAuditCount] = useState<number | null>(null);
  const [focusAccountId, setFocusAccountId] = useState<string | null>(null);
  const [pipelineBusy, setPipelineBusy] = useState(false);
  const [dataLoading, setDataLoading] = useState(false);
  const [error, setError] = useState<AppError | null>(null);

  const activeCase = useMemo(() => cases.find((c) => c.case_id === activeCaseId) ?? null, [cases, activeCaseId]);

  useEffect(() => {
    api
      .listCases()
      .then((list) => {
        setCases(list);
        if (list[0]) setActiveCaseId(list[0].case_id);
      })
      .catch(() => {});
  }, []);

  const refreshCaseData = useCallback(async (caseId: string) => {
    const [evs, qa, led, analysis] = await Promise.all([
      api.listEvidenceFiles(caseId),
      api.getOcrQaQueue(caseId),
      api.getUnifiedLedger(caseId),
      api.getCaseAnalysis(caseId).catch(() => ({ flow_result: null, mule_scores: [] as MuleScoreRecord[] })),
    ]);
    return { evs, qa, led, analysis };
  }, []);

  useEffect(() => {
    setEvidenceFiles([]);
    setSummaries([]);
    setOcrRows([]);
    setLedger(null);
    setFlowResult(null);
    setMuleScores([]);
    setExportBundle(null);
    setAuditCount(null);
    setFocusAccountId(null);
    setError(null);
    if (!activeCaseId) {
      return;
    }
    let stale = false;
    setDataLoading(true);
    refreshCaseData(activeCaseId)
      .then(({ evs, qa, led, analysis }) => {
        if (stale) return;
        setEvidenceFiles(evs);
        setOcrRows(qa);
        setLedger(led);
        setFlowResult(analysis.flow_result);
        setMuleScores(analysis.mule_scores);
      })
      .catch((e) => !stale && setError(toError("Could not load this case's data.", e)))
      .finally(() => !stale && setDataLoading(false));
    return () => {
      stale = true;
    };
  }, [activeCaseId, refreshCaseData]);

  /** Runs an async action, surfacing failures as a dismissible alert. */
  const guard = useCallback(async (message: string, fn: () => Promise<void>) => {
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(toError(message, e));
    }
  }, []);

  const caseId = activeCase?.case_id ?? null;

  const handleCreateCase = useCallback(
    (args: { ncrpAckNo?: string; firNumber?: string; policeStation: string; investigatingOfficer: string }) =>
      guard("The case could not be created.", async () => {
        const created = await api.createCase(args);
        setCases((prev) => [created, ...prev]);
        setActiveCaseId(created.case_id);
        setStage(2);
      }),
    [guard]
  );

  const handleSelectCase = useCallback((id: string) => {
    setActiveCaseId(id);
    setStage(2);
  }, []);

  const handleSwitchCase = useCallback((id: string) => setActiveCaseId(id), []);

  const handleIngest = useCallback(
    (filePaths: string[], password?: string) =>
      guard("Some files could not be ingested.", async () => {
        if (!caseId) return;
        const sums = await api.ingestEvidencePaths({ caseId, filePaths, password });
        setSummaries((prev) => [...prev, ...sums]);
        const { evs, qa, led, analysis } = await refreshCaseData(caseId);
        setEvidenceFiles(evs);
        setOcrRows(qa);
        setLedger(led);
        setFlowResult(analysis.flow_result);
        setMuleScores(analysis.mule_scores);
      }),
    [guard, caseId, refreshCaseData]
  );

  const handleVerify = useCallback(
    (patch: Parameters<typeof api.submitOcrCorrection>[0]["patch"]) =>
      guard("The correction was not saved.", async () => {
        if (!caseId) return;
        await api.submitOcrCorrection({ caseId, patch });
        const { evs, qa, led, analysis } = await refreshCaseData(caseId);
        setEvidenceFiles(evs);
        setOcrRows(qa);
        setLedger(led);
        setFlowResult(analysis.flow_result);
        setMuleScores(analysis.mule_scores);
      }),
    [guard, caseId, refreshCaseData]
  );

  const handleFlowRun = useCallback(
    (args: {
      sourceAccounts: string[];
      targetAccounts: string[];
      mode: "CHRONO_MAX_FLOW" | "FIFO" | "PRO_RATA";
      maxHops: number;
    }) =>
      guard("Flow tracing failed.", async () => {
        if (!caseId) return;
        setFlowResult(await api.runFlowAnalysis({ caseId, ...args }));
      }),
    [guard, caseId]
  );

  const victimSeeds = useMemo(
    () => (ledger?.accounts ?? []).filter((a) => a.role_tag === "VICTIM").map((a) => a.account_id),
    [ledger]
  );

  const handleRunScoring = useCallback(
    () =>
      guard("Scoring failed.", async () => {
        if (!caseId) return;
        setMuleScores(await api.runMuleScoring(caseId, victimSeeds));
      }),
    [guard, caseId, victimSeeds]
  );

  const handleDispose = useCallback(
    (accountId: string, disposition: Disposition) =>
      guard("The decision was not saved.", async () => {
        if (!caseId) return;
        await api.setMuleDisposition({ caseId, accountId, disposition, });
        setMuleScores((prev) => prev.map((m) => (m.account_id === accountId ? { ...m, io_disposition: disposition } : m)));
      }),
    [guard, caseId]
  );

  const handleInspectGraph = useCallback((acctId: string) => {
    setFocusAccountId(acctId);
    setStage(5);
  }, []);

  const handleExport = useCallback(
    (outputDir: string) =>
      guard("The export bundle could not be generated.", async () => {
        if (!caseId) return;
        setExportBundle(await api.exportStatutoryBundle({ caseId, outputDir, }));
      }),
    [guard, caseId]
  );

  const handleVerifyAudit = useCallback(
    () =>
      guard("Audit chain verification failed.", async () => {
        if (!caseId) return;
        setAuditCount(await api.verifyCaseAuditChain(caseId));
      }),
    [guard, caseId]
  );

  const edgeCount = ledger?.utr_linkages.length ?? 0;

  const handleQuickPipeline = useCallback(async () => {
    if (!caseId || !ledger) return;
    setPipelineBusy(true);
    await guard("Trace and score did not finish.", async () => {
      const inDeg = new Map<string, number>();
      const outDeg = new Map<string, number>();
      for (const e of ledger.utr_linkages) {
        outDeg.set(e.source_account_id, (outDeg.get(e.source_account_id) ?? 0) + 1);
        inDeg.set(e.target_account_id, (inDeg.get(e.target_account_id) ?? 0) + 1);
      }
      const accts = ledger.accounts.map((a) => a.account_id);
      const sources = accts.filter((id) => (outDeg.get(id) ?? 0) > 0 && (inDeg.get(id) ?? 0) === 0);
      const targets = accts.filter((id) => (inDeg.get(id) ?? 0) > 0 && (outDeg.get(id) ?? 0) === 0);
      const [flow, scores] = await Promise.all([
        api.runFlowAnalysis({
          caseId,
          sourceAccounts: sources.length > 0 ? sources : accts.slice(0, 1),
          targetAccounts: targets.length > 0 ? targets : accts.slice(-1),
          mode: "CHRONO_MAX_FLOW",
          maxHops: 6,
        }),
        api.runMuleScoring(caseId, victimSeeds.length > 0 ? victimSeeds : sources),
      ]);
      setFlowResult(flow);
      setMuleScores(scores);
      setStage(6);
    });
    setPipelineBusy(false);
  }, [caseId, ledger, guard, victimSeeds]);

  const selectStage = useCallback((n: number) => {
    setView("pipeline");
    setStage(n);
  }, []);
  const toggleOfficers = useCallback(() => setView((v) => (v === "officers" ? "pipeline" : "officers")), []);
  const openPassword = useCallback(() => setPwOpen(true), []);
  const closePassword = useCallback(() => setPwOpen(false), []);
  const submitPassword = useCallback(
    async (currentPassword: string, newPassword: string) => {
      onOfficerUpdate(await api.authChangePassword({ currentPassword, newPassword }));
    },
    [onOfficerUpdate]
  );
  const dismissError = useCallback(() => setError(null), []);

  const unverifiedOcr = useMemo(() => ocrRows.filter((r) => !r.transaction.io_verified).length, [ocrRows]);
  const unreviewed = useMemo(() => muleScores.filter((m) => m.io_disposition === "UNREVIEWED").length, [muleScores]);
  const approvedFreezeCount = useMemo(
    () => muleScores.filter((m) => m.io_disposition === "APPROVED_FREEZE").length,
    [muleScores]
  );

  const status = useMemo<Record<number, StageStatus>>(
    () => ({
      1: activeCase ? "done" : "todo",
      2: evidenceFiles.length > 0 ? "done" : "todo",
      3: unverifiedOcr > 0 ? "attention" : ocrRows.length > 0 ? "done" : "todo",
      4: (ledger?.transactions.length ?? 0) > 0 ? "done" : "todo",
      5: flowResult ? "done" : "todo",
      6: unreviewed > 0 ? "attention" : muleScores.length > 0 ? "done" : "todo",
      7: exportBundle ? "done" : "todo",
    }),
    [activeCase, evidenceFiles.length, unverifiedOcr, ocrRows.length, ledger, flowResult, unreviewed, muleScores.length, exportBundle]
  );
  const counts = useMemo(() => ({ 2: evidenceFiles.length, 3: unverifiedOcr, 6: unreviewed, 7: approvedFreezeCount }), [
    evidenceFiles.length,
    unverifiedOcr,
    unreviewed,
    approvedFreezeCount,
  ]);
  const hints = useMemo(
    () => ({
      2: activeCase ? "No files yet" : "Open a case first",
      4: "Needs evidence",
      5: "Needs ledger",
      6: "Needs a trace",
      7: "Needs approved freezes",
    }),
    [activeCase]
  );

  return (
    <div className="relative z-10 flex h-screen text-text">
      <StageNav
        activeStage={view === "officers" ? 0 : stage}
        onSelect={selectStage}
        status={status}
        counts={counts}
        hints={hints}
        auditVerified={auditCount}
      />
      <div className="flex min-w-0 flex-1 flex-col">
        <CaseHeader
          cases={cases}
          activeCase={activeCase}
          onSelectCase={handleSwitchCase}
          theme={theme}
          onToggleTheme={onToggleTheme}
          officer={session}
          onLock={onLock}
          onChangePassword={openPassword}
          officersOpen={view === "officers"}
          onToggleOfficers={toggleOfficers}
          canTrace={edgeCount > 0}
          pipelineBusy={pipelineBusy}
          onRunPipeline={handleQuickPipeline}
        />
        <main className="min-h-0 flex-1 overflow-y-auto px-6 py-6 min-[1280px]:px-8">
          {error && <InlineAlert message={error.message} detail={error.detail} onDismiss={dismissError} />}
          {view === "officers" && session.role === "admin" && <OfficerAdmin me={session} />}
          {view === "pipeline" && stage === 1 && (
            <CaseCreation
              cases={cases}
              activeCaseId={activeCaseId}
              onCreate={handleCreateCase}
              onSelectCase={handleSelectCase}
            />
          )}
          {view === "pipeline" && stage === 2 && (
            <EvidenceLocker
              key={caseId ?? "none"}
              hasCase={!!activeCase}
              evidenceFiles={evidenceFiles}
              summaries={summaries}
              loading={dataLoading}
              onIngest={handleIngest}
              onNavigate={setStage}
            />
          )}
          {view === "pipeline" && stage === 3 && <OcrQaQueue key={caseId ?? "none"} rows={ocrRows} loading={dataLoading} onVerify={handleVerify} />}
          {view === "pipeline" && stage === 4 && <UnifiedLedger key={caseId ?? "none"} ledger={ledger} loading={dataLoading} onNavigate={setStage} />}
          {view === "pipeline" && stage === 5 && (
            <FlowGraphExplorer
              key={caseId ?? "none"}
              accounts={ledger?.accounts ?? []}
              edges={ledger?.utr_linkages ?? []}
              scores={muleScores}
              result={flowResult}
              focusAccountId={focusAccountId}
              onRun={handleFlowRun}
              onDispose={handleDispose}
            />
          )}
          {view === "pipeline" && stage === 6 && (
            <MuleTriageQueue
              key={caseId ?? "none"}
              scores={muleScores}
              onInspectGraph={handleInspectGraph}
              onRunScoring={handleRunScoring}
              onDispose={handleDispose}
            />
          )}
          {view === "pipeline" && stage === 7 && (
            <StatutoryExporter
              key={caseId ?? "none"}
              scores={muleScores}
              bundle={exportBundle}
              auditCount={auditCount}
              onExport={handleExport}
              onVerifyAudit={handleVerifyAudit}
            />
          )}
        </main>
      </div>
      <ChangePasswordDialog open={pwOpen} onClose={closePassword} onSubmit={submitPassword} />
    </div>
  );
}
