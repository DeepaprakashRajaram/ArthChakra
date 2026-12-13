import { useDeferredValue, useMemo, useState } from "react";
import { Clock, Link2, Search, TableProperties } from "lucide-react";
import {
  DataTable,
  EmptyState,
  Input,
  Money,
  Panel,
  Segmented,
  Select,
  StageHeader,
  TableSkeleton,
  type Column,
  type SegmentOption,
} from "../ui";
import type { PgSettlementRecord, TransactionRecord, UnifiedLedgerData } from "../types/arthchakra";
import { formatEpochUsIst, formatPaiseInr } from "../types/arthchakra";

type LedgerTab = "ledger" | "timeline" | "linkages";

const TABS: SegmentOption<LedgerTab>[] = [
  { value: "ledger", label: "Ledger", icon: <TableProperties className="h-3.5 w-3.5" aria-hidden /> },
  { value: "timeline", label: "Case Timeline", icon: <Clock className="h-3.5 w-3.5" aria-hidden /> },
  { value: "linkages", label: "UTR & PG Bridges", icon: <Link2 className="h-3.5 w-3.5" aria-hidden /> },
];

const TXN_COLUMNS: Column<TransactionRecord>[] = [
  { key: "acct", header: "Account", width: "minmax(0,1.4fr)", render: (t) => <span className="num">{t.account_id}</span> },
  {
    key: "amt",
    header: "Amount",
    width: "150px",
    align: "right",
    render: (t) => <Money paise={t.amount_paise} direction={t.direction} />,
  },
  {
    key: "prec",
    header: "Time precision",
    width: "110px",
    render: (t) =>
      t.ts_precision === "SECOND" ? (
        <span className="text-text-2">Exact</span>
      ) : (
        <span className="text-high" title="Only the date is known, so order within the day cannot be inferred">
          Date only
        </span>
      ),
  },
  { key: "utr", header: "UTR / RRN", width: "minmax(0,1fr)", render: (t) => <span className="num text-text-2">{t.utr_rrn ?? "—"}</span> },
  {
    key: "nar",
    header: "Narration",
    width: "minmax(0,1.6fr)",
    render: (t) => <span title={t.raw_narration}>{t.raw_narration}</span>,
  },
];

const PG_COLUMNS: Column<PgSettlementRecord>[] = [
  { key: "prov", header: "Provider", width: "120px", render: (p) => <span className="font-semibold">{p.pg_provider}</span> },
  { key: "kind", header: "Kind", width: "minmax(0,1fr)", render: (p) => <span className="num text-text-2">{p.record_kind}</span> },
  { key: "rrn", header: "Acquirer RRN", width: "minmax(0,1fr)", render: (p) => <span className="num">{p.acquirer_rrn ?? "—"}</span> },
  { key: "utr", header: "Settlement UTR", width: "minmax(0,1.2fr)", render: (p) => <span className="num">{p.settlement_utr ?? "—"}</span> },
  { key: "gross", header: "Gross", width: "130px", align: "right", render: (p) => <Money paise={p.gross_amount_paise} /> },
  { key: "fee", header: "Fee + GST", width: "120px", align: "right", render: (p) => <Money paise={p.fee_paise + p.gst_tax_paise} className="text-text-2" /> },
  { key: "net", header: "Net settled", width: "130px", align: "right", render: (p) => <Money paise={p.net_amount_paise} className="font-semibold" /> },
];

interface Props {
  ledger: UnifiedLedgerData | null;
  loading?: boolean;
  onNavigate?: (stage: number) => void;
}

export function UnifiedLedger({ ledger, loading, onNavigate }: Props) {
  const [tab, setTab] = useState<LedgerTab>("ledger");
  const [query, setQuery] = useState("");
  const [channel, setChannel] = useState("ALL");
  const [precision, setPrecision] = useState("ALL");
  const [direction, setDirection] = useState("ALL");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const deferredQuery = useDeferredValue(query);

  const filteredTxns = useMemo(() => {
    if (!ledger) return [];
    const q = deferredQuery.trim().toLowerCase();
    return ledger.transactions.filter((t) => {
      if (channel !== "ALL" && t.channel !== channel) return false;
      if (precision !== "ALL" && t.ts_precision !== precision) return false;
      if (direction !== "ALL" && t.direction !== direction) return false;
      if (!q) return true;
      return (
        t.raw_narration.toLowerCase().includes(q) ||
        (t.utr_rrn ?? "").toLowerCase().includes(q) ||
        t.account_id.toLowerCase().includes(q) ||
        (t.counterparty_vpa ?? "").toLowerCase().includes(q)
      );
    });
  }, [ledger, deferredQuery, channel, precision, direction]);

  const header = (
    <StageHeader
      stage={4}
      kicker="LEDGER"
      title="Unified Ledger, Case Timeline & UTR Linkages"
      description={
        ledger
          ? `${ledger.accounts.length} accounts · ${ledger.transactions.length} rows · ${ledger.utr_linkages.length} linked transfers · ${ledger.pg_settlements.length} gateway records`
          : "Every ingested source merged into one chronological record."
      }
      actions={ledger && <Segmented role="tabs" label="Ledger view" idPrefix="ledger-tab" options={TABS} value={tab} onChange={setTab} />}
    />
  );

  if (loading)
    return (
      <div>
        {header}
        <Panel><TableSkeleton rows={10} /></Panel>
      </div>
    );

  if (!ledger)
    return (
      <div>
        {header}
        <EmptyState
          title="No ledger yet"
          body="The ledger is built from ingested statements, UPI logs and gateway exports. Ingest evidence to populate it."
          actionLabel={onNavigate ? "Go to evidence locker" : undefined}
          onAction={onNavigate ? () => onNavigate(2) : undefined}
        />
      </div>
    );

  return (
    <div className="space-y-4">
      {header}

      {tab === "ledger" && (
        <div role="tabpanel" aria-labelledby="ledger-tab-ledger" className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <div className="relative min-w-64 flex-1">
              <Search className="pointer-events-none absolute left-2.5 top-2 h-4 w-4 text-text-3" aria-hidden />
              <Input
                aria-label="Search ledger"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setSelectedId(null);
                }}
                placeholder="Search UTR, RRN, VPA, account or narration"
                className="pl-8"
              />
            </div>
            <Select aria-label="Filter by channel" value={channel} onChange={(e) => setChannel(e.target.value)} fit>
              <option value="ALL">All channels</option>
              <option value="UPI">UPI</option>
              <option value="IMPS">IMPS</option>
              <option value="NEFT">NEFT</option>
              <option value="PG_SETTLEMENT">PG settlement</option>
              <option value="ATM">ATM / cash</option>
            </Select>
            <Select aria-label="Filter by timestamp precision" value={precision} onChange={(e) => setPrecision(e.target.value)} fit>
              <option value="ALL">Any precision</option>
              <option value="SECOND">Exact time</option>
              <option value="DATE_ONLY">Date only</option>
            </Select>
            <Select aria-label="Filter by direction" value={direction} onChange={(e) => setDirection(e.target.value)} fit>
              <option value="ALL">Credits and debits</option>
              <option value="CREDIT">Credits</option>
              <option value="DEBIT">Debits</option>
            </Select>
          </div>
          <DataTable
            label="Transaction ledger"
            columns={TXN_COLUMNS}
            rows={filteredTxns}
            getKey={(t) => t.txn_id}
            selectedKey={selectedId}
            onRowClick={(t) => setSelectedId(t.txn_id)}
            maxHeight="calc(100vh - 20rem)"
            empty={<p className="text-sm text-text-2">No rows match these filters.</p>}
            footer={`Showing ${filteredTxns.length} of ${ledger.transactions.length} · ↑/↓ to move between rows`}
          />
        </div>
      )}

      {tab === "timeline" && (
        <Panel className="max-h-[calc(100vh-16rem)] overflow-y-auto" as="div">
          <div role="tabpanel" aria-labelledby="ledger-tab-timeline">
            {ledger.utr_linkages.length === 0 ? (
              <div className="p-4"><p className="text-sm text-text-2">No UTR-linked transfers were found.</p></div>
            ) : (
              <ol className="divide-y divide-line">
                {ledger.utr_linkages.map((e) => (
                  <li key={e.edge_id} className="grid grid-cols-[170px_minmax(0,1fr)_auto] items-start gap-4 px-4 py-2.5 text-sm">
                    <span className="num text-text-2">{formatEpochUsIst(e.effective_ts_min_us)}</span>
                    <div className="min-w-0 space-y-0.5">
                      <div className="num truncate">
                        {e.source_account_id} <span className="text-text-3">→</span> {e.target_account_id}
                      </div>
                      <div className="num text-xs text-text-2">
                        UTR: {e.utr_rrn ?? "—"} · {e.linkage_method} (confidence {(e.linkage_confidence * 100).toFixed(0)}%)
                      </div>
                    </div>
                    <span className="num font-semibold" aria-label={formatPaiseInr(e.transfer_amount_paise)}>
                      {formatPaiseInr(e.transfer_amount_paise)}
                    </span>
                  </li>
                ))}
              </ol>
            )}
          </div>
        </Panel>
      )}

      {tab === "linkages" && (
        <div role="tabpanel" aria-labelledby="ledger-tab-linkages">
          <DataTable
            label="Payment gateway settlements"
            columns={PG_COLUMNS}
            rows={ledger.pg_settlements}
            getKey={(p) => p.pg_record_id}
            maxHeight="calc(100vh - 16rem)"
            empty={<p className="text-sm text-text-2">No gateway settlement records were ingested.</p>}
          />
        </div>
      )}
    </div>
  );
}
