import { AlertOctagon, AlertTriangle, CircleDot, ShieldCheck } from "lucide-react";
import { getRiskSeverity, type RiskSeverity } from "../types/arthchakra";
import { cx } from "./cx";

export const SEVERITY_META: Record<RiskSeverity, { tint: string; bar: string; stripe: string; Icon: typeof AlertOctagon }> = {
  CRITICAL: { tint: "tint-critical", bar: "bg-critical", stripe: "border-l-critical", Icon: AlertOctagon },
  HIGH: { tint: "tint-high", bar: "bg-high", stripe: "border-l-high", Icon: AlertTriangle },
  MEDIUM: { tint: "tint-medium", bar: "bg-medium", stripe: "border-l-medium", Icon: CircleDot },
  LOW: { tint: "tint-low", bar: "bg-low", stripe: "border-l-low", Icon: ShieldCheck },
};

/** Glyph + word + score: colour is never the only cue. */
export function RiskBadge({ score, className }: { score: number; className?: string }) {
  const sev = getRiskSeverity(score);
  const { tint, Icon } = SEVERITY_META[sev];
  return (
    <span
      className={cx("inline-flex items-center gap-1 rounded-xs border px-1.5 py-px text-xs font-semibold", tint, className)}
    >
      <Icon className="h-3 w-3" aria-hidden />
      <span>{sev}</span>
      <span className="num font-medium">{Math.round(score * 100)}</span>
    </span>
  );
}

export function RiskMeter({ value, severity }: { value: number; severity?: RiskSeverity }) {
  const pct = Math.max(2, Math.min(100, value * 100));
  const bar = severity ? SEVERITY_META[severity].bar : "bg-trace";
  return (
    <div className="h-1 w-full rounded-xs bg-line" role="presentation">
      <div className={cx("h-full rounded-xs", bar)} style={{ width: `${pct}%` }} />
    </div>
  );
}
