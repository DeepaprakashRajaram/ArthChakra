import { memo } from "react";
import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { getRiskSeverity } from "../types/arthchakra";
import { Money, RiskBadge, SEVERITY_META, cx } from "../ui";

export interface AccountNodeData extends Record<string, unknown> {
  label: string;
  bankTier: string;
  roleTag: string;
  inflowPaise: number;
  riskScore: number | null;
  highlighted: boolean;
  dimmed: boolean;
  isCluster: boolean;
  memberCount?: number;
}

export type AccountFlowNodeType = Node<AccountNodeData, "accountNode">;

export const NODE_W = 232;
export const NODE_H = 72;

const TIER_LABEL: Record<string, string> = {
  PSU: "Public bank",
  PRIVATE: "Private bank",
  COOP_RRB: "Co-op / RRB",
  PG_NODAL: "Payment gateway",
  CASH_EXIT: "Cash exit",
  UNKNOWN: "Unknown tier",
};

export const AccountFlowNode = memo(function AccountFlowNode({ data }: NodeProps<AccountFlowNodeType>) {
  const sev = data.riskScore !== null ? getRiskSeverity(data.riskScore) : null;
  const tier = TIER_LABEL[data.bankTier] ?? data.bankTier;

  return (
    <div
      style={{ width: NODE_W, height: NODE_H }}
      className={cx(
        "flex flex-col justify-between rounded-sm border border-line-strong border-l-[3px] bg-solid px-2.5 py-2 transition-opacity duration-150",
        sev ? SEVERITY_META[sev].stripe : "border-l-line-strong",
        data.highlighted && "outline outline-2 outline-offset-1 outline-trace",
        data.dimmed ? "opacity-45" : "opacity-100"
      )}
    >
      <Handle type="target" position={Position.Left} />
      <div className="flex items-center justify-between gap-2">
        <span className="num truncate text-xs font-medium text-text" title={data.label}>
          {data.label}
        </span>
        {data.riskScore !== null && <RiskBadge score={data.riskScore} className="shrink-0" />}
      </div>
      <div className="flex items-end justify-between gap-2 text-xs">
        <span className="truncate text-text-2">
          {tier}
          {data.isCluster ? ` · ${data.memberCount} accounts` : ` · ${data.roleTag.toLowerCase()}`}
        </span>
        <Money paise={data.inflowPaise} className="shrink-0 text-xs" />
      </div>
      <Handle type="source" position={Position.Right} />
    </div>
  );
});
