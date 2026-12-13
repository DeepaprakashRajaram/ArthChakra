import { useState } from "react";
import { UploadCloud } from "lucide-react";
import {
  Button,
  DataTable,
  EmptyState,
  Field,
  Hash,
  Input,
  Panel,
  StageHeader,
  SuccessNote,
  Textarea,
  type Column,
} from "../ui";
import type { EvidenceFileRecord, IngestSummary } from "../types/arthchakra";

// Demo fixtures ship with the repo; adjust if the project lives elsewhere.
const FIXTURE_ROOT = "/home/dinosaur404/Projects/TNCYB-2026/fixtures";
const DEMO_FIXTURE_PATHS = [
  "bank_statements/csv/sbi_victim_account.csv",
  "bank_statements/csv/hdfc_mule_layer1.csv",
  "bank_statements/csv/icici_mule_layer2.csv",
  "bank_statements/csv/gramin_coop_mule_layer3.csv",
  "bank_statements/pdf/axis_mule_layer2_vector.pdf",
  "bank_statements/pdf/coop_mule_layer3_scanned.pdf",
  "upi_logs/npci_psp_upi_logs.csv",
  "upi_logs/upi_dispute_extract.json",
  "payment_gateway/razorpay_style_settlements.csv",
  "payment_gateway/cashfree_style_payouts.json",
]
  .map((p) => `${FIXTURE_ROOT}/${p}`)
  .join("\n");

interface Props {
  hasCase: boolean;
  evidenceFiles: EvidenceFileRecord[];
  summaries: IngestSummary[];
  loading?: boolean;
  onIngest: (paths: string[], password?: string) => Promise<void>;
  onNavigate: (stage: number) => void;
}

const COLUMNS: Column<EvidenceFileRecord>[] = [
  { key: "name", header: "File", width: "minmax(0,1.4fr)", render: (e) => <span className="font-medium">{e.original_filename}</span> },
  { key: "type", header: "Type", width: "120px", render: (e) => <span className="num text-text-2">{e.source_type}</span> },
  {
    key: "size",
    header: "Bytes",
    width: "110px",
    align: "right",
    render: (e) => <span className="num text-text-2">{e.file_size_bytes.toLocaleString("en-IN")}</span>,
  },
  { key: "sha", header: "SHA-256", width: "minmax(0,1fr)", render: (e) => <Hash value={e.sha256_hex} head={10} tail={8} copy /> },
];

export function EvidenceLocker({ hasCase, evidenceFiles, summaries, loading, onIngest, onNavigate }: Props) {
  const [pathsText, setPathsText] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const paths = pathsText
      .split("\n")
      .map((s) => s.trim())
      .filter(Boolean);
    if (paths.length === 0) return;
    setBusy(true);
    try {
      await onIngest(paths, password || undefined);
      setPathsText("");
    } finally {
      setBusy(false);
    }
  };

  if (!hasCase) {
    return (
      <div className="max-w-5xl">
        <StageHeader stage={2} kicker="EVIDENCE" title="Section 63 BSA Evidence Locker" />
        <EmptyState
          title="Open a case first"
          body="Evidence is sealed against a case. Create or open one, then come back to ingest files."
          actionLabel="Go to case intake"
          onAction={() => onNavigate(1)}
        />
      </div>
    );
  }

  return (
    <div className="max-w-6xl space-y-6">
      <StageHeader
        stage={2}
        kicker="EVIDENCE"
        title="Section 63 BSA Evidence Locker"
        description="Each file is copied read-only into the vault and sealed with a SHA-256 digest before parsing."
        actions={
          <Button variant="ghost" size="sm" onClick={() => setPathsText(DEMO_FIXTURE_PATHS)}>
            Fill with demo fixtures
          </Button>
        }
      />

      <Panel>
        <form onSubmit={handleSubmit} className="space-y-4 p-4">
          <Field label="File paths" hint="One absolute path per line. CSV, JSON, vector PDF and scanned PDF are routed automatically.">
            <Textarea
              mono
              rows={5}
              value={pathsText}
              onChange={(e) => setPathsText(e.target.value)}
              placeholder={"/path/to/statement.csv\n/path/to/passbook_scan.pdf"}
            />
          </Field>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="PDF password" hint="Held in memory only. Leave blank if unlocked." className="min-w-56 flex-1">
              <Input type="password" autoComplete="off" value={password} onChange={(e) => setPassword(e.target.value)} />
            </Field>
            <Button
              type="submit"
              variant="primary"
              loading={busy}
              disabled={!pathsText.trim()}
              icon={<UploadCloud className="h-4 w-4" aria-hidden />}
            >
              Ingest files
            </Button>
          </div>
        </form>
      </Panel>

      {summaries.length > 0 && (
        <SuccessNote>
          <ul className="space-y-0.5">
            {summaries.map((s) => (
              <li key={s.evidence_file_id}>
                <span className="num font-semibold">{s.profile_id}</span>: {s.rows_ingested} rows, {s.balance_breaks} balance breaks,{" "}
                {s.ocr_flagged_rows} flagged for OCR review
              </li>
            ))}
          </ul>
        </SuccessNote>
      )}

      <DataTable
        label="Sealed evidence files"
        columns={COLUMNS}
        rows={evidenceFiles}
        getKey={(e) => e.evidence_file_id}
        loading={loading}
        empty={<p className="text-sm text-text-2">Nothing sealed yet. Ingested files and their digests will be listed here.</p>}
        footer={`${evidenceFiles.length} file${evidenceFiles.length === 1 ? "" : "s"} sealed`}
      />
    </div>
  );
}
