import { memo, useMemo } from "react";
import { GitFork } from "lucide-react";
import type { MuleScoreRecord } from "../types/arthchakra";
import { getRiskSeverity } from "../types/arthchakra";
import { Button, DetailPanel, RiskBadge, RiskMeter } from "../ui";
import { DispositionButtons, type Disposition } from "./DispositionButtons";

interface Props {
  score: MuleScoreRecord | null;
  onClose: () => void;
  onDispose?: (accountId: string, disposition: Disposition) => Promise<void> | void;
  onInspectGraph?: (accountId: string) => void;
}

function featureRows(f: NonNullable<MuleScoreRecord["features"]>) {
  const pct = (v: number) => `${(v * 100).toFixed(0)}%`;
  return [
    { label: "RDR (5 min)", val: `${(f.rdr_5m * 100).toFixed(1)}%`, v: f.rdr_5m, hint: "Outflow within 5m of inflow" },
    { label: "RDR (15 min)", val: `${(f.rdr_15m * 100).toFixed(1)}%`, v: f.rdr_15m, hint: "Outflow within 15m of inflow" },
    { label: "RDR (60 min)", val: `${(f.rdr_60m * 100).toFixed(1)}%`, v: f.rdr_60m, hint: "Outflow within 60m of inflow" },
    { label: "Pass-Through Symmetry", val: f.pass_through_symmetry.toFixed(2), v: f.pass_through_symmetry, hint: "1.0 = pure conduit, zero savings" },
    { label: "Account Age", val: `${f.account_age_days.toFixed(0)} days`, v: Math.max(0.05, 1 - Math.min(1, f.account_age_days / 100)), hint: "Newer accounts carry higher mule prior" },
    { label: "TVB (Peak 1h Tx)", val: f.tvb_1h.toFixed(1), v: Math.min(1, f.tvb_1h * 0.12), hint: "Transaction velocity burst in peak hour" },
    { label: "Fan-In Entropy", val: f.fan_in_entropy.toFixed(2), v: f.fan_in_entropy, hint: "Many-to-one victim collector diversity" },
    { label: "Fan-Out Entropy", val: f.fan_out_entropy.toFixed(2), v: f.fan_out_entropy, hint: "One-to-many dispersion diversity" },
    { label: "Co-op / RRB Exit", val: pct(f.coop_rrb_exit_ratio), v: f.coop_rrb_exit_ratio, hint: "Share routed to Tier-3 Co-op/RRB" },
    { label: "Round Amount Ratio", val: pct(f.round_amount_ratio), v: f.round_amount_ratio, hint: "Transfers divisible by ₹500/₹1,000" },
    { label: "Night Activity", val: pct(f.night_activity_ratio), v: f.night_activity_ratio, hint: "23:00–05:00 IST transfers" },
    { label: "Inter-Arrival CV", val: f.inter_arrival_cv.toFixed(2), v: Math.min(1, f.inter_arrival_cv * 0.5), hint: "Low CV indicates scripted payouts" },
    { label: "Dormancy Gap", val: `${f.dormancy_gap_days.toFixed(1)} d`, v: Math.min(1, f.dormancy_gap_days * 0.03), hint: "Max quiet gap before burst" },
    { label: "UTR Velocity Hops", val: f.utr_velocity_hops.toFixed(0), v: Math.max(0.1, 1 - f.utr_velocity_hops * 0.15), hint: "Min chronological hops from victim" },
  ];
}

export const RiskExplainPanel = memo(function RiskExplainPanel({ score, onClose, onDispose, onInspectGraph }: Props) {
  const rows = useMemo(() => (score?.features ? featureRows(score.features) : []), [score]);
  const sev = score ? getRiskSeverity(score.fused_risk_score) : "LOW";

  return (
    <DetailPanel
      open={!!score}
      title="Risk explanation"
      subtitle={score?.account_id}
      onClose={onClose}
      footer={
        score && (
          <div className="space-y-2.5">
            {onInspectGraph && (
              <Button
                size="sm"
                className="w-full"
                icon={<GitFork className="h-3.5 w-3.5" aria-hidden />}
                onClick={() => onInspectGraph(score.account_id)}
              >
                Show in flow graph
              </Button>
            )}
            {onDispose && <DispositionButtons fill accountId={score.account_id} current={score.io_disposition} onDispose={onDispose} />}
          </div>
        )
      }
    >
      {score && (
        <div className="space-y-6">
          <section className="space-y-3">
            <div className="flex items-center justify-between">
              <h4 className="kicker">Fused risk</h4>
              <RiskBadge score={score.fused_risk_score} />
            </div>
            <dl className="grid grid-cols-2 gap-3">
              <div className="rounded-sm bg-sunken p-3">
                <dt className="text-xs text-text-2">Isolation forest · 45%</dt>
                <dd className="num mt-1 text-lg font-semibold">{score.eif_anomaly_score.toFixed(3)}</dd>
              </div>
              <div className="rounded-sm bg-sunken p-3">
                <dt className="text-xs text-text-2">GraphSAGE/GAT · 55%</dt>
                <dd className="num mt-1 text-lg font-semibold">{score.gnn_structural_score.toFixed(3)}</dd>
              </div>
            </dl>
            <p className="num text-xs text-text-3">Model {score.model_version}</p>
          </section>

          <section className="space-y-2">
            <h4 className="kicker">Reason codes</h4>
            <ul className="space-y-1.5">
              {score.reason_codes.map((r, i) => (
                <li key={i} className="border-l-2 border-line-strong pl-3 text-sm text-text">
                  {r}
                </li>
              ))}
            </ul>
          </section>

          {rows.length > 0 && (
            <section className="space-y-3">
              <h4 className="kicker">14-Feature Attribution</h4>
              <ul className="space-y-2.5">
                {rows.map((row) => (
                  <li key={row.label} title={row.hint} className="space-y-1 text-xs">
                    <div className="flex justify-between gap-2 text-text-2">
                      <span>{row.label}</span>
                      <span className="num text-text">{row.val}</span>
                    </div>
                    <RiskMeter value={row.v} severity={sev} />
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
      )}
    </DetailPanel>
  );
});
