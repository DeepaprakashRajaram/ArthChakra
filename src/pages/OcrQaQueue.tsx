import { useState } from "react";
import { Button, EmptyState, Field, Input, Money, Panel, StageHeader, TableSkeleton, cx } from "../ui";
import type { OcrQaRow } from "../types/arthchakra";

type Patch = {
  txn_id: string;
  direction: string;
  amount_paise: number;
  balance_after_paise: number | null;
  raw_narration: string;
  utr_rrn: string | null;
};

interface Props {
  rows: OcrQaRow[];
  loading?: boolean;
  onVerify: (patch: Patch) => Promise<void>;
}

/** Keyed by txn_id by the parent so its draft state can never leak between rows. */
function OcrEditor({ row, onVerify }: { row: OcrQaRow; onVerify: (p: Patch) => Promise<void> }) {
  const t = row.transaction;
  const [narration, setNarration] = useState(t.raw_narration);
  const [utr, setUtr] = useState(t.utr_rrn ?? "");
  const [amount, setAmount] = useState(String(t.amount_paise));
  const [busy, setBusy] = useState(false);

  const amountNum = Number(amount);
  const amountErr = !/^\d+$/.test(amount.trim()) || amountNum <= 0 ? "Enter whole paise, e.g. 1250000 for ₹12,500.00." : null;

  const submit = async () => {
    if (amountErr) return;
    setBusy(true);
    try {
      await onVerify({
        txn_id: t.txn_id,
        direction: t.direction,
        amount_paise: amountNum,
        balance_after_paise: t.balance_after_paise,
        raw_narration: narration,
        utr_rrn: utr || null,
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Panel className="space-y-4 p-4">
      {row.crop_data_url ? (
        <div className="overflow-x-auto rounded-sm border border-line bg-white p-2">
          <img src={row.crop_data_url} alt={`Scanned crop of row ${t.row_index}`} className="max-h-32 object-contain" />
        </div>
      ) : (
        <p className="rounded-sm bg-sunken px-3 py-2 text-sm text-text-3">No scanned crop is attached to this row.</p>
      )}
      <div className="grid grid-cols-2 gap-4">
        <Field label="UTR / RRN">
          <Input mono value={utr} onChange={(e) => setUtr(e.target.value)} />
        </Field>
        <Field
          label="Amount (paise)"
          error={amountErr}
          hint={!amountErr ? `Reads as ${(amountNum / 100).toLocaleString("en-IN", { style: "currency", currency: "INR" })}` : undefined}
        >
          <Input mono inputMode="numeric" value={amount} onChange={(e) => setAmount(e.target.value)} />
        </Field>
        <Field label="Narration" className="col-span-2">
          <Input value={narration} onChange={(e) => setNarration(e.target.value)} />
        </Field>
      </div>
      <div className="flex justify-end">
        <Button variant="primary" loading={busy} disabled={!!amountErr} onClick={submit}>
          Confirm and log to audit chain
        </Button>
      </div>
    </Panel>
  );
}

export function OcrQaQueue({ rows, loading, onVerify }: Props) {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const current = rows.find((r) => r.transaction.txn_id === selectedId) ?? rows[0];

  const header = (
    <StageHeader
      stage={3}
      kicker="OCR REVIEW"
      title="Side-by-Side OCR & Balance-Continuity QA Queue"
      description="Compare each extracted row with its scanned crop. Every confirmed edit is hash-chained in the audit log."
    />
  );

  if (loading)
    return (
      <div className="max-w-6xl">
        {header}
        <Panel><TableSkeleton rows={8} rowHeight={52} /></Panel>
      </div>
    );

  if (rows.length === 0)
    return (
      <div className="max-w-6xl">
        {header}
        <EmptyState
          title="Nothing to review"
          body="No scanned rows or balance breaks were flagged. They appear here after you ingest scanned PDFs or statements whose running balance does not reconcile."
        />
      </div>
    );

  return (
    <div className="max-w-6xl">
      {header}
      <div className="grid grid-cols-[minmax(0,340px)_minmax(0,1fr)] gap-5 max-[1100px]:grid-cols-1">
        <Panel>
          <ul aria-label="Rows to review" className="max-h-[560px] divide-y divide-line overflow-y-auto">
            {rows.map((r) => {
              const t = r.transaction;
              const sel = t.txn_id === current?.transaction.txn_id;
              const state = t.io_verified ? "Verified by IO" : t.balance_verified ? "Balance OK" : "Balance break";
              return (
                <li key={t.txn_id}>
                  <button
                    type="button"
                    aria-current={sel || undefined}
                    onClick={() => setSelectedId(t.txn_id)}
                    className={cx(
                      "w-full space-y-1 px-3 py-2.5 text-left text-sm",
                      sel ? "bg-raised shadow-[inset_2px_0_0_var(--c-trace)]" : "hover:bg-raised/60"
                    )}
                  >
                    <span className="flex items-center justify-between gap-2">
                      <span className="font-medium">
                        Row <span className="num">{t.row_index}</span>
                      </span>
                      <Money paise={t.amount_paise} direction={t.direction} />
                    </span>
                    <span className="flex items-center justify-between gap-2 text-xs text-text-2">
                      <span>
                        OCR confidence <span className="num">{Math.round(t.ocr_confidence * 100)}%</span>
                      </span>
                      <span className={cx("font-medium", t.io_verified || t.balance_verified ? "text-low" : "text-high")}>
                        {state}
                      </span>
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </Panel>
        {current && <OcrEditor key={current.transaction.txn_id} row={current} onVerify={onVerify} />}
      </div>
    </div>
  );
}
