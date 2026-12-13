import { memo } from "react";
import {
  Check,
  FileCheck2,
  FolderLock,
  GitBranch,
  Landmark,
  ScanEye,
  ShieldAlert,
  TableProperties,
  WifiOff,
} from "lucide-react";
import { cx } from "../ui";

export const STAGES = [
  { id: 1, label: "Case intake", kicker: "INTAKE", icon: Landmark },
  { id: 2, label: "Evidence locker", kicker: "EVIDENCE", icon: FolderLock },
  { id: 3, label: "OCR review", kicker: "OCR REVIEW", icon: ScanEye },
  { id: 4, label: "Unified ledger", kicker: "LEDGER", icon: TableProperties },
  { id: 5, label: "Flow graph", kicker: "FLOW", icon: GitBranch },
  { id: 6, label: "Mule triage", kicker: "TRIAGE", icon: ShieldAlert },
  { id: 7, label: "Export bundle", kicker: "EXPORT", icon: FileCheck2 },
] as const;

export type StageStatus = "done" | "attention" | "todo";

interface Props {
  activeStage: number;
  onSelect: (stage: number) => void;
  status: Partial<Record<number, StageStatus>>;
  /** Count of items needing the officer's attention in that stage. */
  counts: Partial<Record<number, number>>;
  /** Short hint shown when a stage has nothing to work on yet. */
  hints: Partial<Record<number, string>>;
  auditVerified: number | null;
}

function Marker({ status, current }: { status: StageStatus; current: boolean }) {
  if (status === "done")
    return (
      <span className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-low text-canvas" aria-hidden>
        <Check className="h-2.5 w-2.5" strokeWidth={3} />
      </span>
    );
  if (status === "attention")
    return (
      <span
        className="h-4 w-4 shrink-0 rounded-full border-2 border-high"
        style={{ background: "linear-gradient(90deg, var(--c-risk-high) 50%, transparent 50%)" }}
        aria-hidden
      />
    );
  return (
    <span
      className={cx("h-4 w-4 shrink-0 rounded-full border-2", current ? "border-text" : "border-line-strong")}
      aria-hidden
    />
  );
}

const STATUS_WORD: Record<StageStatus, string> = { done: "complete", attention: "needs attention", todo: "not started" };

export const StageNav = memo(function StageNav({ activeStage, onSelect, status, counts, hints, auditVerified }: Props) {
  return (
    <aside className="flex w-14 shrink-0 flex-col glass border-0 border-r border-line min-[1280px]:w-[220px]">
      <div className="flex h-12 items-center gap-2.5 border-b border-line px-3.5">
        <span
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-sm border border-line-strong text-base font-semibold text-text"
          aria-hidden
        >
          अ
        </span>
        <div className="hidden min-w-0 min-[1280px]:block">
          <h1 className="text-sm font-semibold leading-4 tracking-tight text-text">ArthChakra</h1>
          <p className="text-xs leading-4 text-text-3">Financial forensics</p>
        </div>
      </div>

      <nav aria-label="Investigation pipeline" className="flex-1 py-3">
        <ol className="relative">
          {STAGES.map((s, i) => {
            const st = status[s.id] ?? "todo";
            const current = s.id === activeStage;
            const count = counts[s.id];
            const hint = st === "todo" ? hints[s.id] : undefined;
            const Icon = s.icon;
            return (
              <li key={s.id} className="relative">
                {i < STAGES.length - 1 && (
                  <span
                    aria-hidden
                    className="absolute left-[21px] top-[26px] h-[calc(100%-8px)] w-px bg-line min-[1280px]:left-[21px]"
                  />
                )}
                <button
                  type="button"
                  onClick={() => onSelect(s.id)}
                  aria-current={current ? "step" : undefined}
                  title={`${s.id}. ${s.label}`}
                  className={cx(
                    "relative flex w-full items-center gap-3 px-3.5 py-2 text-left transition-colors duration-100",
                    current ? "bg-raised text-text" : "text-text-2 hover:bg-raised/60 hover:text-text"
                  )}
                >
                  {current && <span aria-hidden className="absolute inset-y-0 left-0 w-0.5 bg-trace" />}
                  <Marker status={st} current={current} />
                  <span className="hidden min-w-0 flex-1 min-[1280px]:block">
                    <span className={cx("block truncate text-sm", current && "font-semibold")}>
                      <span className="num mr-1.5 text-text-3">{s.id}</span>
                      {s.label}
                    </span>
                    {hint && <span className="block truncate text-xs text-text-3">{hint}</span>}
                  </span>
                  <Icon className="h-4 w-4 shrink-0 text-text-3 min-[1280px]:hidden" aria-hidden />
                  {count !== undefined && count > 0 && (
                    <span className="num hidden shrink-0 rounded-xs bg-sunken px-1.5 text-xs text-text-2 min-[1280px]:inline">
                      {count}
                    </span>
                  )}
                  <span className="sr-only">
                    {STATUS_WORD[st]}
                    {count ? `, ${count} items` : ""}
                  </span>
                </button>
              </li>
            );
          })}
        </ol>
      </nav>

      <div className="hidden border-t border-line px-3.5 py-3 text-xs text-text-3 min-[1280px]:block">
        <p className="flex items-center gap-1.5">
          <WifiOff className="h-3 w-3" aria-hidden /> Offline · local models
        </p>
        <p className="mt-1 flex items-center gap-1.5">
          <Check className={cx("h-3 w-3", auditVerified !== null && "text-low")} aria-hidden />
          {auditVerified !== null ? `Audit chain verified (${auditVerified})` : "Audit chain not yet verified"}
        </p>
      </div>
    </aside>
  );
});
