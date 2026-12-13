import { useCallback, useMemo, useState } from "react";
import { Button, DataTable, EmptyState, RiskBadge, Segmented, StageHeader, type Column, type SegmentOption } from "../ui";
import { DispositionButtons, type Disposition } from "../components/DispositionButtons";
import { RiskExplainPanel } from "../components/RiskExplainDrawer";
import type { MuleScoreRecord } from "../types/arthchakra";

interface Props {
  scores: MuleScoreRecord[];
  onRunScoring: () => Promise<void>;
  onInspectGraph?: (accountId: string) => void;
  onDispose: (accountId: string, disposition: Disposition) => Promise<void> | void;
}

type Filter = "ALL" | MuleScoreRecord["io_disposition"];

export function MuleTriageQueue({ scores, onRunScoring, onInspectGraph, onDispose }: Props) {
  const [filter, setFilter] = useState<Filter>("ALL");
  const [selectedAcct, setSelectedAcct] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const counts = useMemo(() => {
    const c: Record<string, number> = { ALL: scores.length };
    for (const s of scores) c[s.io_disposition] = (c[s.io_disposition] ?? 0) + 1;
    return c;
  }, [scores]);

  const options = useMemo<SegmentOption<Filter>[]>(
    () => [
      { value: "ALL", label: "All", count: counts.ALL },
      { value: "UNREVIEWED", label: "Unreviewed", count: counts.UNREVIEWED ?? 0 },
      { value: "APPROVED_FREEZE", label: "Freeze", count: counts.APPROVED_FREEZE ?? 0 },
      { value: "HOLD_WATCH", label: "Hold", count: counts.HOLD_WATCH ?? 0 },
      { value: "DISMISSED_LEGITIMATE", label: "Dismissed", count: counts.DISMISSED_LEGITIMATE ?? 0 },
    ],
    [counts]
  );

  const filtered = useMemo(
    () => scores.filter((s) => filter === "ALL" || s.io_disposition === filter).sort((a, b) => b.fused_risk_score - a.fused_risk_score),
    [scores, filter]
  );
  const activeScore = useMemo(() => scores.find((s) => s.account_id === selectedAcct) ?? null, [scores, selectedAcct]);

  const handleRun = async () => {
    setBusy(true);
    try {
      await onRunScoring();
    } finally {
      setBusy(false);
    }
  };

  const close = useCallback(() => setSelectedAcct(null), []);

  const panelOpen = activeScore !== null;
  const columns = useMemo<Column<MuleScoreRecord>[]>(
    () => [
      { key: "acct", header: "Account", width: "minmax(170px,1.2fr)", render: (s) => <span className="num">{s.account_id}</span> },
      { key: "risk", header: "Risk", width: "150px", render: (s) => <RiskBadge score={s.fused_risk_score} /> },
      // The detail panel lists reason codes in full, so the column yields its space while it is open.
      ...(panelOpen
        ? []
        : [
            {
              key: "why",
              header: "Why flagged",
              width: "minmax(0,1.4fr)",
              render: (s: MuleScoreRecord) => (
                <span className="text-text-2" title={s.reason_codes.join("\n")}>
                  {s.reason_codes[0] ?? "—"}
                  {s.reason_codes.length > 1 && <span className="num text-text-3"> +{s.reason_codes.length - 1}</span>}
                </span>
              ),
            },
          ]),
      ...(panelOpen
        ? []
        : [
            {
              key: "inspect",
              header: "",
              width: "76px",
              render: (s: MuleScoreRecord) => (
          <Button
            size="sm"
            variant="ghost"
            onClick={(e) => {
              e.stopPropagation();
              setSelectedAcct(s.account_id);
            }}
          >
            Explain
          </Button>
              ),
            },
          ]),
      {
        key: "decision",
        header: "Decision",
        width: "250px",
        render: (s) => <DispositionButtons accountId={s.account_id} current={s.io_disposition} onDispose={onDispose} />,
      },
    ],
    [onDispose, panelOpen]
  );

  return (
    <div className="space-y-5">
      <StageHeader
        stage={6}
        kicker="TRIAGE"
        title="Inductive ML Mule Suspect Triage Queue"
        description="Accounts ranked by fused risk. Only freezes you approve are carried into the export."
        actions={
          <Button variant="primary" loading={busy} onClick={handleRun}>
            {scores.length ? "Re-run scoring" : "Run scoring"}
          </Button>
        }
      />

      {scores.length === 0 ? (
        <EmptyState
          title="No accounts scored yet"
          body="Scoring ranks every account by how much it looks like a pass-through mule. It needs an ingested ledger."
          actionLabel="Run scoring"
          onAction={handleRun}
        />
      ) : (
        <div className="flex items-start gap-5">
          <div className="min-w-0 flex-1 space-y-3">
            <Segmented label="Filter by decision" options={options} value={filter} onChange={setFilter} />
            <DataTable
              label="Mule suspects"
              columns={columns}
              rows={filtered}
              getKey={(s) => s.account_id}
              selectedKey={selectedAcct}
              onRowClick={(s) => setSelectedAcct(s.account_id)}
              maxHeight="calc(100vh - 17rem)"
              empty={<p className="text-sm text-text-2">No accounts match this filter.</p>}
              footer={`${filtered.length} of ${scores.length} accounts · ↑/↓ to move, Esc to close the panel`}
            />
          </div>
          <RiskExplainPanel score={activeScore} onClose={close} onDispose={onDispose} onInspectGraph={onInspectGraph} />
        </div>
      )}
    </div>
  );
}
