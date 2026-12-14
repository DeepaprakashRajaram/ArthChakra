import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type KeyboardEvent } from "react";
import { Background, Controls, MarkerType, MiniMap, Panel as FlowPanel, ReactFlow, useNodesState, type Edge } from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import dagre from "@dagrejs/dagre";
import { Layers, RotateCcw } from "lucide-react";
import { AccountFlowNode, NODE_H, NODE_W, type AccountFlowNodeType } from "../components/AccountFlowNode";
import { RiskExplainPanel } from "../components/RiskExplainDrawer";
import type { Disposition } from "../components/DispositionButtons";
import { Button, EmptyState, Field, Kbd, Panel, Segmented, Select, StageHeader, cx } from "../ui";
import type { BankAccountRecord, FlowAnalysisResult, MuleScoreRecord, UtrLinkageEdge } from "../types/arthchakra";
import { formatEpochUsIst, formatPaiseInr } from "../types/arthchakra";

const nodeTypes = { accountNode: AccountFlowNode };
type Mode = "CHRONO_MAX_FLOW" | "FIFO" | "PRO_RATA";

const MODE_OPTIONS = [
  { value: "CHRONO_MAX_FLOW" as const, label: "Chronological max-flow" },
  { value: "FIFO" as const, label: "FIFO (Clayton's rule)" },
  { value: "PRO_RATA" as const, label: "Pro-rata co-mingling" },
];

/** Resolved token colours for SVG attributes (which cannot take var()). Re-reads when data-theme flips. */
function useGraphColors() {
  const sub = useCallback((cb: () => void) => {
    const mo = new MutationObserver(cb);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => mo.disconnect();
  }, []);
  const snapshot = () => document.documentElement.getAttribute("data-theme") ?? "dark";
  const theme = useSyncExternalStore(sub, snapshot, () => "dark");
  return useMemo(() => {
    const cs = getComputedStyle(document.documentElement);
    const g = (n: string) => cs.getPropertyValue(n).trim();
    return {
      idle: g("--c-line-strong"),
      trace: g("--c-trace"),
      critical: g("--c-risk-critical"),
      text2: g("--c-text-2"),
      sunken: g("--c-sunken"),
      grid: g("--c-line"),
      mask: theme === "dark" ? "rgba(11,12,14,0.6)" : "rgba(236,233,225,0.6)",
    };
  }, [theme]);
}

interface Props {
  accounts: BankAccountRecord[];
  edges?: UtrLinkageEdge[];
  scores: MuleScoreRecord[];
  result: FlowAnalysisResult | null;
  focusAccountId?: string | null;
  onRun: (args: { sourceAccounts: string[]; targetAccounts: string[]; mode: Mode; maxHops: number }) => Promise<void>;
  onDispose?: (accountId: string, disposition: Disposition) => Promise<void> | void;
}

interface FlowEdgeIn {
  edge_id: string;
  source_account_id: string;
  target_account_id: string;
  attributed_paise: number;
  effective_ts_min_us: number;
}

function layoutPositions(ids: string[], pairs: Array<[string, string]>): Map<string, { x: number; y: number }> {
  const g = new dagre.graphlib.Graph().setDefaultEdgeLabel(() => ({}));
  g.setGraph({
    rankdir: "LR",
    nodesep: 72,
    ranksep: 190,
    edgesep: 32,
    marginx: 32,
    marginy: 32,
    acyclicer: "greedy",
    ranker: "network-simplex",
  });
  for (const id of ids) g.setNode(id, { width: NODE_W, height: NODE_H });
  const seenPairs = new Set<string>();
  for (const [s, t] of pairs) {
    if (s === t) continue;
    const pk = `${s}=>${t}`;
    if (!seenPairs.has(pk)) {
      seenPairs.add(pk);
      g.setEdge(s, t);
    }
  }
  dagre.layout(g);
  const out = new Map<string, { x: number; y: number }>();
  for (const id of ids) {
    const p = g.node(id);
    out.set(id, { x: (p?.x ?? 0) - NODE_W / 2, y: (p?.y ?? 0) - NODE_H / 2 });
  }
  return out;
}

export function FlowGraphExplorer({ accounts, edges = [], scores, result, focusAccountId, onRun, onDispose }: Props) {
  const accountOptions = useMemo(() => {
    const set = new Set<string>();
    for (const a of accounts) set.add(a.account_id);
    for (const e of edges) {
      set.add(e.source_account_id);
      set.add(e.target_account_id);
    }
    for (const ef of result?.edge_flows ?? []) {
      set.add(ef.source_account_id);
      set.add(ef.target_account_id);
    }
    return Array.from(set);
  }, [accounts, edges, result]);

  const [sourceId, setSourceId] = useState(accountOptions[0] ?? "");
  const [targetId, setTargetId] = useState(accountOptions[accountOptions.length - 1] ?? "");
  const [mode, setMode] = useState<Mode>("CHRONO_MAX_FLOW");
  const [scrubPct, setScrubPct] = useState(100);
  const [clusterByTier, setClusterByTier] = useState(false);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(focusAccountId ?? null);
  const [showDecoys, setShowDecoys] = useState(false);
  const [hideZeroFlow, setHideZeroFlow] = useState(false);
  const [hasCustomLayout, setHasCustomLayout] = useState(false);
  const [busy, setBusy] = useState<"one" | "all" | null>(null);
  const colors = useGraphColors();
  const [nodes, setNodes, onNodesChangeBase] = useNodesState<AccountFlowNodeType>([]);
  const lastLayoutKeyRef = useRef<string>("");

  useEffect(() => {
    if (focusAccountId) setSelectedNodeId(focusAccountId);
  }, [focusAccountId]);

  useEffect(() => {
    if ((!sourceId || !accountOptions.includes(sourceId)) && accountOptions[0]) setSourceId(accountOptions[0]);
    if ((!targetId || !accountOptions.includes(targetId)) && accountOptions.length > 0) setTargetId(accountOptions[accountOptions.length - 1]);
  }, [accountOptions, sourceId, targetId]);

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape") setSelectedNodeId(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const visibleEdgeFlows = useMemo<FlowEdgeIn[]>(() => {
    if (!result) return [];
    const sorted = [...result.edge_flows].sort((a, b) => a.effective_ts_min_us - b.effective_ts_min_us);
    return sorted.slice(0, Math.ceil((sorted.length * scrubPct) / 100));
  }, [result, scrubPct]);

  const cycleEdgeIds = useMemo(() => {
    const set = new Set<string>();
    for (const c of result?.detected_cycles ?? []) for (const eid of c.edge_ids) set.add(eid);
    return set;
  }, [result]);

  const acctMap = useMemo(() => new Map(accounts.map((a) => [a.account_id, a])), [accounts]);
  const scoreMap = useMemo(() => new Map(scores.map((s) => [s.account_id, s])), [scores]);

  /** Topology only: changes with scrub/cluster/result/hideZeroFlow, NOT with selection. Aggregates parallel (s,t) edges to eliminate overlapping lines. */
  const topology = useMemo(() => {
    const key = (id: string) => (clusterByTier ? acctMap.get(id)?.bank_tier ?? "UNKNOWN" : id);
    const inflow = new Map<string, number>();
    const members = new Map<string, Set<string>>();
    const ids = new Set<string>();
    const aggMap = new Map<
      string,
      { s: string; t: string; attributed_paise: number; txCount: number; isCycle: boolean }
    >();
    for (const ef of visibleEdgeFlows) {
      const s = key(ef.source_account_id);
      const t = key(ef.target_account_id);
      if (s === t) continue;
      const isCycle = cycleEdgeIds.has(ef.edge_id);
      if (hideZeroFlow && ef.attributed_paise === 0 && !isCycle) continue;
      ids.add(s);
      ids.add(t);
      inflow.set(t, (inflow.get(t) ?? 0) + ef.attributed_paise);
      if (clusterByTier) {
        for (const [k, raw] of [[s, ef.source_account_id], [t, ef.target_account_id]] as const) {
          let m = members.get(k);
          if (!m) members.set(k, (m = new Set()));
          m.add(raw);
        }
      }
      const pk = `${s}=>${t}`;
      const cur = aggMap.get(pk);
      if (cur) {
        cur.attributed_paise += ef.attributed_paise;
        cur.txCount += 1;
        cur.isCycle = cur.isCycle || isCycle;
      } else {
        aggMap.set(pk, { s, t, attributed_paise: ef.attributed_paise, txCount: 1, isCycle });
      }
    }
    const links = Array.from(aggMap.values());
    const idList = Array.from(ids);
    const positions = layoutPositions(idList, links.map((l) => [l.s, l.t] as [string, string]));
    return { idList, links, inflow, members, positions };
  }, [visibleEdgeFlows, clusterByTier, acctMap, cycleEdgeIds, hideZeroFlow]);

  const reachable = useMemo(() => {
    if (!selectedNodeId) return null;
    const fwd = new Map<string, string[]>();
    const rev = new Map<string, string[]>();
    const push = (m: Map<string, string[]>, k: string, v: string) => {
      const a = m.get(k);
      if (a) a.push(v);
      else m.set(k, [v]);
    };
    for (const { s, t } of topology.links) {
      push(fwd, s, t);
      push(rev, t, s);
    }
    const seen = new Set([selectedNodeId]);
    for (const adj of [fwd, rev]) {
      const queue = [selectedNodeId];
      for (let i = 0; i < queue.length; i++) {
        for (const v of adj.get(queue[i]) ?? []) {
          if (!seen.has(v)) {
            seen.add(v);
            queue.push(v);
          }
        }
      }
    }
    return seen;
  }, [selectedNodeId, topology.links]);

  const flowNodes = useMemo<AccountFlowNodeType[]>(
    () =>
      topology.idList.map((id) => {
        const acct = acctMap.get(id);
        const sc = scoreMap.get(id);
        return {
          id,
          type: "accountNode",
          position: topology.positions.get(id) ?? { x: 0, y: 0 },
          data: {
            label: id,
            bankTier: clusterByTier ? id : acct?.bank_tier ?? "UNKNOWN",
            roleTag: clusterByTier ? "CLUSTER" : acct?.role_tag ?? "UNCLASSIFIED",
            inflowPaise: topology.inflow.get(id) ?? 0,
            riskScore: sc ? sc.fused_risk_score : null,
            highlighted: selectedNodeId === id,
            dimmed: reachable !== null && !reachable.has(id),
            isCluster: clusterByTier,
            memberCount: topology.members.get(id)?.size,
          },
        };
      }),
    [topology, acctMap, scoreMap, clusterByTier, selectedNodeId, reachable]
  );

  const flowEdges = useMemo<Edge[]>(
    () =>
      topology.links.map(({ s, t, attributed_paise, txCount, isCycle }) => {
        const active = attributed_paise > 0;
        const inReach = reachable === null || (reachable.has(s) && reachable.has(t));
        const stroke = isCycle ? colors.critical : active ? colors.trace : colors.idle;
        const rupees = attributed_paise / 100;
        const width = isCycle ? 2.5 : active ? Math.min(4, Math.max(1.75, Math.log10(rupees + 1) * 0.7)) : 1;
        const label =
          active && inReach
            ? txCount > 1
              ? `${formatPaiseInr(attributed_paise)} (${txCount} tx)`
              : formatPaiseInr(attributed_paise)
            : undefined;
        return {
          id: `${s}=>${t}`,
          source: s,
          target: t,
          type: "smoothstep",
          pathOptions: { borderRadius: 12, offset: 24 },
          animated: isCycle,
          label,
          labelStyle: { fill: colors.text2, fontSize: 11, fontFamily: "IBM Plex Mono, monospace" },
          labelBgStyle: { fill: colors.sunken, fillOpacity: 0.92 },
          labelBgPadding: [5, 3] as [number, number],
          labelBgBorderRadius: 4,
          style: {
            stroke,
            strokeWidth: width,
            strokeDasharray: isCycle ? "6 4" : undefined,
            opacity: inReach ? (active || isCycle ? 1 : 0.45) : 0.16,
          },
          markerEnd: { type: MarkerType.ArrowClosed, color: stroke, width: 14, height: 14 },
        };
      }),
    [topology.links, reachable, colors]
  );

  const layoutKey = `${result?.analysis_id ?? "none"}:${clusterByTier}:${scrubPct}:${hideZeroFlow}`;
  useEffect(() => {
    const layoutReset = lastLayoutKeyRef.current !== layoutKey;
    lastLayoutKeyRef.current = layoutKey;
    if (layoutReset) setHasCustomLayout(false);
    setNodes((prev) => {
      const prevMap = new Map(prev.map((n) => [n.id, n]));
      return flowNodes.map((n) => {
        const old = prevMap.get(n.id);
        return {
          ...n,
          position: !layoutReset && old ? old.position : n.position,
          measured: old?.measured,
        };
      });
    });
  }, [flowNodes, layoutKey, setNodes]);

  const handleNodeClick = useCallback((_: unknown, node: { id: string }) => {
    setSelectedNodeId((prev) => (prev === node.id ? null : node.id));
  }, []);
  const handleNodesChange: typeof onNodesChangeBase = useCallback(
    (changes) => {
      for (const ch of changes) {
        if (ch.type === "position" && ch.dragging) {
          setHasCustomLayout(true);
          break;
        }
      }
      onNodesChangeBase(changes);
    },
    [onNodesChangeBase]
  );
  const resetLayout = useCallback(() => {
    setHasCustomLayout(false);
    setNodes((prev) => {
      const prevMap = new Map(prev.map((n) => [n.id, n]));
      return flowNodes.map((n) => ({ ...n, measured: prevMap.get(n.id)?.measured }));
    });
  }, [flowNodes, setNodes]);
  const clearSelection = useCallback(() => setSelectedNodeId(null), []);

  const inspectedScore = useMemo(
    () => (selectedNodeId && !clusterByTier ? scoreMap.get(selectedNodeId) ?? null : null),
    [selectedNodeId, clusterByTier, scoreMap]
  );

  const minTs = visibleEdgeFlows[0]?.effective_ts_min_us ?? 0;
  const scrubTs = visibleEdgeFlows[visibleEdgeFlows.length - 1]?.effective_ts_min_us ?? 0;

  const runOne = async () => {
    setBusy("one");
    try {
      await onRun({
        sourceAccounts: sourceId ? [sourceId] : [],
        targetAccounts: targetId ? [targetId] : [],
        mode,
        maxHops: 6,
      });
    } finally {
      setBusy(null);
    }
  };

  const runAuto = async () => {
    setBusy("all");
    try {
      const inDeg = new Map<string, number>();
      const outDeg = new Map<string, number>();
      for (const e of edges) {
        outDeg.set(e.source_account_id, (outDeg.get(e.source_account_id) ?? 0) + 1);
        inDeg.set(e.target_account_id, (inDeg.get(e.target_account_id) ?? 0) + 1);
      }
      const ids = accountOptions;
      const autoSources = ids.filter((id) => (outDeg.get(id) ?? 0) > 0 && (inDeg.get(id) ?? 0) === 0);
      const autoTargets = ids.filter((id) => (inDeg.get(id) ?? 0) > 0 && (outDeg.get(id) ?? 0) === 0);
      await onRun({
        sourceAccounts: autoSources.length > 0 ? autoSources : sourceId ? [sourceId] : [],
        targetAccounts: autoTargets.length > 0 ? autoTargets : targetId ? [targetId] : [],
        mode,
        maxHops: 6,
      });
    } finally {
      setBusy(null);
    }
  };

  const onScrubKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (!e.shiftKey || (e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
    e.preventDefault();
    setScrubPct((v) => Math.max(10, Math.min(100, v + (e.key === "ArrowRight" ? 10 : -10))));
  };

  return (
    <div className="space-y-4">
      <StageHeader
        stage={5}
        kicker="FLOW"
        title="Chronological Fund Flow Explorer"
        description={
          <>
            Money may only move forward in time (t_out ≥ t_in). Click an account to isolate its upstream and downstream hops; press{" "}
            <Kbd>Esc</Kbd> to clear.
          </>
        }
      />

      <Panel as="div" className="flex flex-wrap items-end gap-3 p-3">
        <Field label="From (victim)" className="min-w-48 flex-1">
          <Select value={sourceId} onChange={(e) => setSourceId(e.target.value)} className="num text-sm">
            {accountOptions.map((id) => (
              <option key={id} value={id}>
                {id}
              </option>
            ))}
          </Select>
        </Field>
        <Field label="To (exit)" className="min-w-48 flex-1">
          <Select value={targetId} onChange={(e) => setTargetId(e.target.value)} className="num text-sm">
            {accountOptions.map((id) => (
              <option key={id} value={id}>
                {id}
              </option>
            ))}
          </Select>
        </Field>
        <Field label="Attribution" className="min-w-44">
          <Select value={mode} onChange={(e) => setMode(e.target.value as Mode)}>
            {MODE_OPTIONS.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </Select>
        </Field>
        <Button variant="primary" loading={busy === "one"} disabled={busy !== null || !sourceId || !targetId} onClick={runOne}>
          Trace flow
        </Button>
        <Button
          loading={busy === "all"}
          disabled={busy !== null || accountOptions.length === 0}
          onClick={runAuto}
          title="Use every account with no inflow as a source and every account with no outflow as an exit"
        >
          Trace all ends
        </Button>
      </Panel>

      {!result ? (
        <EmptyState
          title="No trace yet"
          body="Choose a victim and an exit account, or trace all detected ends. The graph shows only transfers that respect time order."
        />
      ) : (
        <>
          <Panel as="div" className="flex flex-wrap items-end gap-x-10 gap-y-3 px-4 py-3">
            <div>
              <p className="kicker">Traced amount · {MODE_OPTIONS.find((m) => m.value === result.attribution_mode)?.label ?? result.attribution_mode}</p>
              <p className="num text-display font-medium text-trace">{formatPaiseInr(result.total_tainted_paise)}</p>
            </div>
            <div>
              <p className="kicker">Cycles</p>
              <p className="num text-lg font-semibold text-critical">{result.detected_cycles.length}</p>
            </div>
            <div>
              <p className="kicker">Rejected (t_out &lt; t_in)</p>
              <p className="num text-lg font-semibold">{result.rejected_decoys.length}</p>
            </div>
          </Panel>

          <div className="flex items-start gap-5">
            <div className="min-w-0 flex-1 space-y-2">
              <div
                role="application"
                aria-label="Fund flow graph"
                className="h-[calc(100vh-24rem)] min-h-[360px] w-full overflow-hidden rounded-md glass"
              >
                <ReactFlow
                  nodes={nodes}
                  edges={flowEdges}
                  nodeTypes={nodeTypes}
                  onNodesChange={handleNodesChange}
                  onNodeClick={handleNodeClick}
                  onPaneClick={clearSelection}
                  fitView
                  minZoom={0.25}
                  maxZoom={1.75}
                  nodesDraggable
                  nodesConnectable={false}
                  proOptions={{ hideAttribution: true }}
                >
                  <Background color={colors.grid} gap={20} />
                  <Controls position="top-right" showInteractive={false} />
                  <MiniMap
                    pannable
                    nodeColor={(n) => (((n.data as { riskScore?: number | null })?.riskScore ?? 0) >= 0.7 ? colors.critical : colors.idle)}
                    maskColor={colors.mask}
                  />
                  <FlowPanel position="bottom-left">
                    <ul className="space-y-1 rounded-sm border border-line bg-solid/95 px-2.5 py-2 text-xs text-text-2">
                      <li className="flex items-center gap-2"><span className="h-3 w-[3px] bg-critical" aria-hidden />Left stripe = risk level</li>
                      <li className="flex items-center gap-2"><span className="h-0.5 w-5 bg-trace" aria-hidden />Traced flow</li>
                      <li className="flex items-center gap-2"><span className="w-5 border-t-2 border-dashed border-critical" aria-hidden />Cycle</li>
                      <li className="flex items-center gap-2"><span className="h-px w-5 bg-line-strong" aria-hidden />No attributed flow</li>
                    </ul>
                  </FlowPanel>
                </ReactFlow>
              </div>

              <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-xs text-text-2">
                <label htmlFor="scrub" className="font-medium">
                  Golden-hour scrubber
                </label>
                <span className="num text-text-3">{formatEpochUsIst(minTs)}</span>
                <input
                  id="scrub"
                  type="range"
                  min={10}
                  max={100}
                  value={scrubPct}
                  onChange={(e) => setScrubPct(Number(e.target.value))}
                  onKeyDown={onScrubKey}
                  aria-valuetext={`${scrubPct}% of transfers, up to ${formatEpochUsIst(scrubTs)}`}
                  className="h-1 min-w-48 flex-1 accent-[var(--c-trace)]"
                />
                <span className="num text-text">{formatEpochUsIst(scrubTs)}</span>
                <span className="text-text-3">
                  <Kbd>Shift</Kbd> + <Kbd>←</Kbd>/<Kbd>→</Kbd> steps 10%
                </span>
                <Segmented
                  label="Grouping"
                  value={clusterByTier ? "tier" : "account"}
                  onChange={(v) => setClusterByTier(v === "tier")}
                  options={[
                    { value: "account", label: "Accounts" },
                    { value: "tier", label: "By bank tier", icon: <Layers className="h-3.5 w-3.5" aria-hidden /> },
                  ]}
                />
                <Button
                  size="sm"
                  variant={hideZeroFlow ? "primary" : "ghost"}
                  onClick={() => setHideZeroFlow((v) => !v)}
                  title="Hide background edges with zero attributed tainted flow"
                >
                  {hideZeroFlow ? "Active trail only" : "Hide zero-flow"}
                </Button>
                {hasCustomLayout && (
                  <Button size="sm" variant="ghost" icon={<RotateCcw className="h-3 w-3" aria-hidden />} onClick={resetLayout}>
                    Reset layout
                  </Button>
                )}
                {selectedNodeId && (
                  <Button size="sm" variant="ghost" icon={<RotateCcw className="h-3 w-3" aria-hidden />} onClick={clearSelection}>
                    Clear isolation
                  </Button>
                )}
              </div>
            </div>
            <RiskExplainPanel score={inspectedScore} onClose={clearSelection} onDispose={onDispose} />
          </div>

          <Panel as="div" className="px-4 py-3">
            <button
              type="button"
              aria-expanded={showDecoys}
              onClick={() => setShowDecoys((v) => !v)}
              className="text-sm font-medium text-text underline-offset-2 hover:underline"
            >
              {showDecoys ? "Hide" : "Show"} rejected transfers ({result.rejected_decoys.length})
            </button>
            <p className="mt-0.5 text-xs text-text-3">Paths excluded because money would have left an account before it arrived.</p>
            {showDecoys && (
              <ul className="mt-3 space-y-2">
                {result.rejected_decoys.map((d) => (
                  <li key={d.decoy_id} className={cx("rounded-sm bg-sunken p-2.5 text-xs")}>
                    <span className="num text-text">{d.node_sequence.join(" → ")}</span>
                    <p className="mt-1 text-text-2">{d.reason}</p>
                  </li>
                ))}
              </ul>
            )}
          </Panel>
        </>
      )}
    </div>
  );
}
