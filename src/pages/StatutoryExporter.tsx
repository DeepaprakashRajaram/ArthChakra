import { useState } from "react";
import { Button, EmptyState, Field, Hash, Input, Panel, PanelHeader, StageHeader, SuccessNote } from "../ui";
import type { ExportBundleSummary, MuleScoreRecord } from "../types/arthchakra";

interface Props {
  scores: MuleScoreRecord[];
  bundle: ExportBundleSummary | null;
  auditCount: number | null;
  onExport: (outputDir: string) => Promise<void>;
  onVerifyAudit: () => Promise<void>;
}

export function StatutoryExporter({ scores, bundle, auditCount, onExport, onVerifyAudit }: Props) {
  const [outputDir, setOutputDir] = useState("/tmp/arthchakra_export");
  const [busy, setBusy] = useState<"export" | "audit" | null>(null);
  const approvedCount = scores.filter((s) => s.io_disposition === "APPROVED_FREEZE").length;

  const run = async (kind: "export" | "audit", fn: () => Promise<void>) => {
    setBusy(kind);
    try {
      await fn();
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="max-w-4xl space-y-6">
      <StageHeader
        stage={7}
        kicker="EXPORT"
        title="Section 94/106 BNSS Freeze & Section 63 BSA Exhibit Exporter"
        description="Writes bank-wise CSV schedules, DOCX freeze notices for nodal officers, and a SHA-256 manifest for the BSA certificate."
      />

      <Panel>
        <PanelHeader
          title="Generate bundle"
          actions={
            <p className="text-sm text-text-2">
              Approved freezes: <span className="num font-semibold text-critical">{approvedCount}</span>
            </p>
          }
        />
        <div className="space-y-4 p-4">
          {approvedCount === 0 && (
            <EmptyState
              title="No approved freezes yet"
              body="Only accounts you approve in Mule triage are included in notices. Review the queue first."
            />
          )}
          <div className="flex flex-wrap items-end gap-3">
            <Field label="Export directory" className="min-w-64 flex-1">
              <Input mono value={outputDir} onChange={(e) => setOutputDir(e.target.value)} />
            </Field>
            <Button
              variant="primary"
              loading={busy === "export"}
              disabled={busy !== null || approvedCount === 0 || !outputDir.trim()}
              onClick={() => run("export", () => onExport(outputDir))}
            >
              Generate bundle
            </Button>
            <Button loading={busy === "audit"} disabled={busy !== null} onClick={() => run("audit", onVerifyAudit)}>
              Verify audit chain
            </Button>
          </div>
        </div>
      </Panel>

      {auditCount !== null && (
        <SuccessNote>
          Audit chain intact: <span className="num font-semibold">{auditCount}</span> entries verified.
        </SuccessNote>
      )}

      {bundle && (
        <Panel>
          <PanelHeader title={`${bundle.notice_count} bank-wise notices for ${bundle.approved_accounts_count} accounts`} />
          <div className="space-y-3 p-4 text-sm">
            <p className="text-text-2">
              BSA manifest SHA-256: <Hash value={bundle.bsa_manifest_sha256} head={12} tail={12} copy />
            </p>
            <ul className="space-y-1">
              {bundle.files_written.map((f) => (
                <li key={f} className="num break-all text-xs text-text-2">
                  {f}
                </li>
              ))}
            </ul>
          </div>
        </Panel>
      )}
    </div>
  );
}
