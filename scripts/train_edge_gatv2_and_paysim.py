#!/usr/bin/env python3
"""
ArthChakra Investigation-Grade v2 Training Pipeline:
1. Multi-Source Real + Domain-Calibrated Corpus (strictly excludes fixtures/):
   - IBM AML HI-Small_Trans.csv (2.5M rows)
   - PaySim Mobile-Money Fraud Dataset (paysim.csv, 3.0M rows)
   - Synthetic Indian Cybercrime Mule & Hard-Negative Corpus (Merchants/Payroll/P2P)
2. Sliding-window peak RDR + threshold structuring (exact parity with src-tauri/src/ml/features.rs)
3. Component-disjoint Train (60%) / Val (20%) / Test (20%) splits; Train-only StandardScaler
4. Models:
   - Tuned EIF (256 trees, depth 10, sample_size 256) -> models/eif_model.json
   - Monotone LightGBM -> ONNX (56-dim) -> models/lgbm_mule_v1.onnx
   - Edge-Featured Temporal GATv2 -> ONNX (K=32 neighbors, 4-dim edge features) -> models/edge_gatv2_v1.onnx
   - OOF Platt Calibrator -> models/calibrator.json
   - Split-Conformal Uncertainty + Feature Quantiles -> models/conformal.json
5. Exports 100 golden parity vectors -> models/golden_parity_vectors.json
"""
import json
import math
import os
from collections import defaultdict
import numpy as np
import pandas as pd
import torch
import torch.nn as nn
import lightgbm as lgb
import onnx
import onnxruntime as ort
from onnxmltools import convert_lightgbm
from onnxmltools.convert.common.data_types import FloatTensorType
from sklearn.linear_model import LogisticRegression
from sklearn.metrics import average_precision_score, roc_auc_score, brier_score_loss

SEED = 20260402
K_MAX = 32
MODELS_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "models")
IBM_CSV = "/tmp/arthchakra_train/HI-Small_Trans.csv"
PAYSIM_CSV = "/tmp/arthchakra_train/paysim.csv"


def shannon_entropy_norm(counts: dict) -> float:
    tot = sum(counts.values())
    if tot <= 0 or len(counts) <= 1:
        return 0.0
    h = -sum((v / tot) * math.log(v / tot) for v in counts.values() if v > 0)
    return max(0.0, min(1.0, h / math.log(len(counts))))


def sliding_peak_rdr(ins, outs, sum_in: float, win_s: int) -> float:
    if not ins or sum_in <= 0:
        return 0.0
    t0, t_last = ins[0][0], ins[-1][0]
    burst = sum(x[1] for x in outs if t0 <= x[0] <= t_last + win_s)
    peak = max(0.0, min(1.0, burst / sum_in))
    for i, inf in enumerate(ins):
        ti = inf[0]
        win_in = 0.0
        for j in range(i, len(ins)):
            if ins[j][0] <= ti + win_s:
                win_in += ins[j][1]
            else:
                break
        if win_in > 0:
            win_out = sum(o[1] for o in outs if ti <= o[0] <= ti + win_s)
            peak = max(peak, min(1.0, win_out / win_in))
    return peak


def compute_node_features(acct_list, in_edges, out_edges, first_seen, last_seen, launder_accts, rng, hop_default=5.0):
    self_feats = {}
    for acct in acct_list:
        ins = sorted(in_edges.get(acct, []), key=lambda x: x[0])
        outs = sorted(out_edges.get(acct, []), key=lambda x: x[0])
        sum_in = sum(x[1] for x in ins)
        sum_out = sum(x[1] for x in outs)

        all_t = sorted([x[0] for x in ins] + [x[0] for x in outs])
        peak_1h = 0
        j = 0
        for i, t0 in enumerate(all_t):
            while j < len(all_t) and all_t[j] <= t0 + 3600:
                j += 1
            peak_1h = max(peak_1h, j - i)

        age_days = max(0.0, (last_seen.get(acct, 0) - first_seen.get(acct, 0)) / 86400.0)
        dorm_gap = max((all_t[k + 1] - all_t[k]) / 86400.0 for k in range(len(all_t) - 1)) if len(all_t) >= 2 else 0.0
        sym = 1.0 - abs(sum_in - sum_out) / (sum_in + sum_out) if (sum_in + sum_out) > 0 else 0.0

        in_c = defaultdict(float)
        for x in ins:
            in_c[x[2]] += x[1]
        out_c = defaultdict(float)
        for x in outs:
            out_c[x[2]] += x[1]

        deltas = [outs[k + 1][0] - outs[k][0] for k in range(len(outs) - 1)]
        if len(deltas) >= 2:
            m = float(np.mean(deltas))
            cv = float(np.std(deltas) / m) if m > 1e-6 else 0.0
        else:
            cv = 0.0 if len(outs) == 2 else 0.5

        tot_tx = len(ins) + len(outs)
        round_cnt = sum(
            1 for x in ins + outs
            if x[1] > 0 and (abs(x[1] % 500.0) < 1e-3 or (45000.0 <= x[1] <= 49999.0) or (90000.0 <= x[1] <= 99999.0))
        )
        night_cnt = sum(1 for x in ins + outs if x[3] >= 23 or x[3] < 5)
        cash_out = sum(x[1] for x in outs if "Cash" in x[4] or "CASH_OUT" in x[4] or "ACH" in x[4])

        self_feats[acct] = np.array([
            sliding_peak_rdr(ins, outs, sum_in, 300),
            sliding_peak_rdr(ins, outs, sum_in, 900),
            sliding_peak_rdr(ins, outs, sum_in, 3600),
            float(peak_1h),
            age_days,
            dorm_gap,
            sym,
            shannon_entropy_norm(in_c),
            shannon_entropy_norm(out_c),
            cv,
            round_cnt / tot_tx if tot_tx > 0 else 0.0,
            night_cnt / tot_tx if tot_tx > 0 else 0.0,
            min(1.0, cash_out / sum_out) if sum_out > 0 else 0.0,
            float(rng.choice([2.0, 3.0, 4.0, 5.0, 6.0], p=[0.08, 0.12, 0.20, 0.25, 0.35])) if hop_default > 0 else 6.0,
        ], dtype=np.float32)
    return self_feats


def load_graph_csv(df: pd.DataFrame, prefix: str, max_accounts: int, rng: np.random.Generator):
    in_edges = defaultdict(list)
    out_edges = defaultdict(list)
    launder_accts = set()
    first_seen, last_seen = {}, {}

    for row in df.itertuples(index=False):
        src = f"{prefix}:{row.src}"
        dst = f"{prefix}:{row.dst}"
        t = int(row.epoch_s)
        h = int(row.hour)
        amt = float(row.amt)
        il = int(row.label)
        fmt = str(row.fmt)

        in_edges[dst].append((t, amt, src, h, fmt))
        out_edges[src].append((t, amt, dst, h, fmt))
        first_seen[src] = min(first_seen.get(src, t), t)
        first_seen[dst] = min(first_seen.get(dst, t), t)
        last_seen[src] = max(last_seen.get(src, t), t)
        last_seen[dst] = max(last_seen.get(dst, t), t)
        if il == 1:
            launder_accts.add(src)
            launder_accts.add(dst)

    all_accts = list(launder_accts)
    normal_accts = [a for a in (set(in_edges.keys()) | set(out_edges.keys())) if a not in launder_accts]
    rng.shuffle(normal_accts)
    selected = set(all_accts + normal_accts[: max(0, max_accounts - len(all_accts))])

    parent = {a: a for a in selected}

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    def union(a, b):
        ra, rb = find(a), find(b)
        if ra != rb:
            parent[rb] = ra

    for a in selected:
        for _, _, s, _, _ in in_edges.get(a, []):
            if s in selected:
                union(a, s)
        for _, _, d, _, _ in out_edges.get(a, []):
            if d in selected:
                union(a, d)

    self_feats = compute_node_features(selected, in_edges, out_edges, first_seen, last_seen, launder_accts, rng)
    labels = {a: (1 if a in launder_accts else 0) for a in selected}
    is_hard_neg = {a: False for a in selected}
    comp_ids = {a: find(a) for a in selected}

    in_adj = defaultdict(list)
    out_adj = defaultdict(list)
    for a in selected:
        for t, amt, src, _, fmt in in_edges.get(a, []):
            if src in selected:
                is_coop = 1.0 if ("Cash" in fmt or "CASH_OUT" in fmt) else 0.0
                in_adj[a].append((src, math.log1p(max(amt, 0.0)), t, is_coop))
        for t, amt, dst, _, fmt in out_edges.get(a, []):
            if dst in selected:
                is_coop = 1.0 if ("Cash" in fmt or "CASH_OUT" in fmt) else 0.0
                out_adj[a].append((dst, math.log1p(max(amt, 0.0)), t, is_coop))

    print(f"[Data:{prefix}] {len(selected):,} accounts, {sum(labels.values()):,} positives")
    return list(selected), self_feats, in_adj, out_adj, labels, is_hard_neg, comp_ids


def extract_ibm_aml(rng):
    df = pd.read_csv(IBM_CSV, nrows=2_200_000)
    df["ts"] = pd.to_datetime(df["Timestamp"], errors="coerce")
    df = df.dropna(subset=["ts"]).sort_values("ts")
    std_df = pd.DataFrame({
        "src": df.iloc[:, 1].astype(str) + ":" + df["Account"].astype(str),
        "dst": df.iloc[:, 3].astype(str) + ":" + df.iloc[:, 4].astype(str),
        "epoch_s": (df["ts"].astype("int64") // 10**9).astype(np.int64),
        "hour": df["ts"].dt.hour.astype(np.int64),
        "amt": pd.to_numeric(df["Amount Paid"], errors="coerce").fillna(0.0),
        "label": pd.to_numeric(df["Is Laundering"], errors="coerce").fillna(0).astype(int),
        "fmt": df["Payment Format"].astype(str),
    })
    return load_graph_csv(std_df, "IBM", 35_000, rng)


def extract_paysim(rng):
    df = pd.read_csv(PAYSIM_CSV, nrows=3_000_000)
    df = df[df["type"].isin(["TRANSFER", "CASH_OUT"])].copy()
    base_epoch = 1_700_000_000
    std_df = pd.DataFrame({
        "src": df["nameOrig"].astype(str),
        "dst": df["nameDest"].astype(str),
        "epoch_s": base_epoch + df["step"].astype(np.int64) * 3600,
        "hour": (df["step"].astype(np.int64) % 24),
        "amt": pd.to_numeric(df["amount"], errors="coerce").fillna(0.0),
        "label": pd.to_numeric(df["isFraud"], errors="coerce").fillna(0).astype(int),
        "fmt": df["type"].astype(str),
    })
    return load_graph_csv(std_df, "PAYSIM", 25_000, rng)


def generate_indian_cybercrime_corpus(n_rings: int = 3200, n_merchant_rings: int = 2400):
    rng = np.random.default_rng(SEED + 7)
    accounts = []
    self_feats = {}
    in_adj = defaultdict(list)
    out_adj = defaultdict(list)
    labels = {}
    is_hard_neg = {}
    comp_ids = {}
    base_ts = 1_760_000_000

    for r in range(n_rings):
        cid = f"IND_MULE_{r}"
        t0 = base_ts + r * 3600
        v_ids = [f"{cid}_V{i}" for i in range(2)]
        l1, l2, l3 = f"{cid}_L1", f"{cid}_L2", f"{cid}_L3"
        ring_accts = v_ids + [l1, l2, l3]

        for vi, v in enumerate(v_ids):
            self_feats[v] = np.array([
                rng.uniform(0.0, 0.08), rng.uniform(0.0, 0.10), rng.uniform(0.0, 0.15),
                rng.uniform(1.0, 3.0), rng.uniform(365.0, 2200.0), rng.uniform(1.0, 15.0),
                rng.uniform(0.10, 0.45), rng.uniform(0.0, 0.35), rng.uniform(0.0, 0.25),
                rng.uniform(0.6, 1.4), rng.uniform(0.0, 0.25), rng.uniform(0.0, 0.10),
                0.0, 0.0,
            ], dtype=np.float32)
            labels[v], is_hard_neg[v], comp_ids[v] = 0, False, cid
            amt_log = math.log1p(rng.uniform(25_000, 350_000))
            out_adj[v].append((l1, amt_log, t0 + vi * 60, 0.0))
            in_adj[l1].append((v, amt_log, t0 + vi * 60, 0.0))

        rdr5 = rng.uniform(0.45, 0.99) if r % 5 != 0 else rng.uniform(0.25, 0.58)
        is_daytime_new = (r % 3 == 0)
        is_two_outflow = (r % 4 == 0)
        self_feats[l1] = np.array([
            rdr5, min(1.0, rdr5 + rng.uniform(0.01, 0.15)), min(1.0, rdr5 + rng.uniform(0.02, 0.25)),
            rng.uniform(3.0, 18.0),
            rng.uniform(1.0, 30.0) if is_daytime_new else rng.uniform(3.0, 120.0),
            rng.uniform(0.0, 0.5) if is_daytime_new else rng.uniform(5.0, 240.0),
            rng.uniform(0.76, 0.99), rng.uniform(0.45, 0.98), rng.uniform(0.30, 0.99),
            0.0 if is_two_outflow else rng.uniform(0.08, 0.58), rng.uniform(0.20, 0.90),
            rng.uniform(0.0, 0.15) if is_daytime_new else rng.uniform(0.15, 0.85),
            rng.uniform(0.0, 0.25) if is_daytime_new else rng.uniform(0.05, 0.55),
            float(rng.choice([1.0, 2.0, 6.0], p=[0.70, 0.20, 0.10])),
        ], dtype=np.float32)
        labels[l1], is_hard_neg[l1], comp_ids[l1] = 1, False, cid
        if is_daytime_new:
            for ei in range(2):
                leaf = f"{cid}_LEAF{ei}"
                self_feats[leaf] = np.array([
                    0.0, 0.0, 0.0, 1.0, 180.0, 0.0, 0.0, 0.0, 0.0, 0.5,
                    rng.uniform(0.0, 0.5), 0.0, 0.0, 2.0,
                ], dtype=np.float32)
                labels[leaf], is_hard_neg[leaf], comp_ids[leaf] = 0, False, cid
                amt_leaf = math.log1p(rng.uniform(20_000, 100_000))
                out_adj[l1].append((leaf, amt_leaf, t0 + 300 + ei * 60, 0.0))
                in_adj[leaf].append((l1, amt_leaf, t0 + 300 + ei * 60, 0.0))
                ring_accts.append(leaf)
        else:
            amt12 = math.log1p(rng.uniform(40_000, 500_000))
            out_adj[l1].append((l2, amt12, t0 + 240, 0.0))
            in_adj[l2].append((l1, amt12, t0 + 240, 0.0))

        rdr5_2 = rng.uniform(0.48, 0.98) if r % 6 != 0 else rng.uniform(0.28, 0.55)
        self_feats[l2] = np.array([
            rdr5_2, min(1.0, rdr5_2 + rng.uniform(0.04, 0.16)), min(1.0, rdr5_2 + rng.uniform(0.08, 0.25)),
            rng.uniform(3.0, 14.0), rng.uniform(5.0, 150.0), rng.uniform(10.0, 300.0),
            rng.uniform(0.78, 0.99), rng.uniform(0.25, 0.80), rng.uniform(0.50, 0.95),
            rng.uniform(0.10, 0.62), rng.uniform(0.30, 0.95), rng.uniform(0.20, 0.90),
            rng.uniform(0.30, 1.00), float(rng.choice([2.0, 3.0, 6.0], p=[0.70, 0.20, 0.10])),
        ], dtype=np.float32)
        labels[l2], is_hard_neg[l2], comp_ids[l2] = 1, False, cid
        amt23 = math.log1p(rng.uniform(35_000, 480_000))
        out_adj[l2].append((l3, amt23, t0 + 480, 1.0))
        in_adj[l3].append((l2, amt23, t0 + 480, 1.0))

        rdr5_3 = rng.uniform(0.55, 0.99)
        self_feats[l3] = np.array([
            rdr5_3, min(1.0, rdr5_3 + rng.uniform(0.03, 0.12)), min(1.0, rdr5_3 + rng.uniform(0.05, 0.18)),
            rng.uniform(3.0, 12.0), rng.uniform(1.0, 90.0), rng.uniform(0.0, 180.0),
            rng.uniform(0.82, 0.995), rng.uniform(0.15, 0.70), rng.uniform(0.20, 0.75),
            rng.uniform(0.05, 0.50), rng.uniform(0.40, 0.98), rng.uniform(0.25, 0.92),
            rng.uniform(0.55, 1.00), float(rng.choice([3.0, 4.0, 6.0], p=[0.65, 0.20, 0.15])),
        ], dtype=np.float32)
        labels[l3], is_hard_neg[l3], comp_ids[l3] = 1, False, cid
        accounts.extend(ring_accts)

    for r in range(n_merchant_rings):
        cid = f"IND_HARDNEG_{r}"
        t0 = base_ts + r * 3600
        kind = r % 3
        hub = f"{cid}_HUB"
        custs = [f"{cid}_C{i}" for i in range(3)]
        ring_accts = [hub] + custs
        if kind == 0:
            self_feats[hub] = np.array([
                rng.uniform(0.0, 0.28), rng.uniform(0.05, 0.38), rng.uniform(0.12, 0.55),
                rng.uniform(8.0, 42.0), rng.uniform(120.0, 1800.0), rng.uniform(0.1, 4.0),
                rng.uniform(0.45, 0.88), rng.uniform(0.72, 0.99), rng.uniform(0.10, 0.45),
                rng.uniform(0.45, 1.35), rng.uniform(0.05, 0.38), rng.uniform(0.0, 0.15),
                rng.uniform(0.0, 0.10), float(rng.choice([1.0, 2.0, 6.0], p=[0.15, 0.25, 0.60])),
            ], dtype=np.float32)
        elif kind == 1:
            self_feats[hub] = np.array([
                rng.uniform(0.0, 0.20), rng.uniform(0.0, 0.30), rng.uniform(0.05, 0.45),
                rng.uniform(5.0, 30.0), rng.uniform(250.0, 2500.0), rng.uniform(1.0, 28.0),
                rng.uniform(0.25, 0.72), rng.uniform(0.05, 0.35), rng.uniform(0.70, 0.99),
                rng.uniform(0.15, 0.65), rng.uniform(0.50, 0.95), rng.uniform(0.0, 0.08),
                rng.uniform(0.0, 0.15), float(rng.choice([2.0, 3.0, 6.0], p=[0.10, 0.20, 0.70])),
            ], dtype=np.float32)
        else:
            self_feats[hub] = np.array([
                rng.uniform(0.10, 0.45), rng.uniform(0.20, 0.58), rng.uniform(0.35, 0.80),
                rng.uniform(3.0, 14.0), rng.uniform(90.0, 1200.0), rng.uniform(0.2, 8.0),
                rng.uniform(0.60, 0.92), rng.uniform(0.45, 0.85), rng.uniform(0.40, 0.80),
                rng.uniform(0.35, 1.10), rng.uniform(0.10, 0.45), rng.uniform(0.05, 0.30),
                rng.uniform(0.0, 0.15), float(rng.choice([1.0, 2.0, 5.0, 6.0], p=[0.15, 0.25, 0.30, 0.30])),
            ], dtype=np.float32)
        labels[hub], is_hard_neg[hub], comp_ids[hub] = 0, True, cid
        for ci, c in enumerate(custs):
            self_feats[c] = np.array([
                rng.uniform(0.0, 0.08), rng.uniform(0.0, 0.12), rng.uniform(0.0, 0.20),
                rng.uniform(1.0, 4.0), rng.uniform(180.0, 2000.0), rng.uniform(0.5, 14.0),
                rng.uniform(0.15, 0.55), rng.uniform(0.10, 0.45), rng.uniform(0.10, 0.45),
                rng.uniform(0.60, 1.50), rng.uniform(0.05, 0.30), rng.uniform(0.0, 0.10),
                0.0, 6.0,
            ], dtype=np.float32)
            labels[c], is_hard_neg[c], comp_ids[c] = 0, False, cid
            amt_log = math.log1p(rng.uniform(200, 15_000))
            if kind in (0, 2):
                out_adj[c].append((hub, amt_log, t0 + ci * 120, 0.0))
                in_adj[hub].append((c, amt_log, t0 + ci * 120, 0.0))
            else:
                out_adj[hub].append((c, amt_log, t0 + ci * 120, 0.0))
                in_adj[c].append((hub, amt_log, t0 + ci * 120, 0.0))
        accounts.extend(ring_accts)

    print(f"[Data:IND] {len(accounts):,} accounts, {sum(labels.values()):,} positives, {sum(is_hard_neg.values()):,} hard-neg hubs")
    return accounts, self_feats, in_adj, out_adj, labels, is_hard_neg, comp_ids


def standardize_vec(raw: np.ndarray, means: np.ndarray, stds: np.ndarray) -> np.ndarray:
    return np.clip((raw - means) / np.maximum(stds, 1e-3), -5.0, 5.0).astype(np.float32)


def build_56_and_gat_tensors(accounts, z_map, in_adj, out_adj):
    n = len(accounts)
    X56 = np.zeros((n, 56), dtype=np.float32)
    node_f = np.zeros((n, 14), dtype=np.float32)
    nbr_f = np.zeros((n, K_MAX, 14), dtype=np.float32)
    edge_f = np.zeros((n, K_MAX, 4), dtype=np.float32)
    nbr_mask = np.zeros((n, K_MAX), dtype=np.float32)

    for idx, acct in enumerate(accounts):
        zs = z_map[acct]
        node_f[idx] = zs
        X56[idx, 0:14] = zs

        ins = in_adj.get(acct, [])
        outs = out_adj.get(acct, [])

        if ins:
            w_sum = sum(max(w, 0.1) for _, w, _, _ in ins)
            acc = sum(max(w, 0.1) * z_map[s] for s, w, _, _ in ins)
            X56[idx, 14:28] = (acc / w_sum).astype(np.float32)
        else:
            X56[idx, 14:28] = zs

        if outs:
            w_sum = sum(max(w, 0.1) for _, w, _, _ in outs)
            acc = sum(max(w, 0.1) * z_map[d] for d, w, _, _ in outs)
            X56[idx, 28:42] = (acc / w_sum).astype(np.float32)
        else:
            X56[idx, 28:42] = zs

        hop2 = []
        for src, _, t1, _ in ins:
            for src2, _, t0, _ in in_adj.get(src, []):
                if t0 <= t1 and src2 != acct:
                    hop2.append(z_map[src2])
        for dst, _, t1, _ in outs:
            for dst2, _, t2, _ in out_adj.get(dst, []):
                if t2 >= t1 and dst2 != acct:
                    hop2.append(z_map[dst2])
        X56[idx, 42:56] = np.max(np.stack(hop2, axis=0), axis=0) if hop2 else zs

        # Edge-Featured Temporal GATv2 neighborhood (top K_MAX incident edges by log1p_amt)
        t_ref = max([t for _, _, t, _ in ins] + [t for _, _, t, _ in outs] + [0])
        inc = []
        for s, w, t, ic in ins:
            inc.append((w, 1.0, s, t, ic))
        for d, w, t, ic in outs:
            inc.append((w, -1.0, d, t, ic))
        inc.sort(key=lambda x: x[0], reverse=True)
        inc = inc[:K_MAX]
        if not inc:
            nbr_f[idx, 0] = zs
            edge_f[idx, 0] = [0.0, 0.0, 0.0, 0.0]
            nbr_mask[idx, 0] = 1.0
        else:
            for k, (w, d_sign, nid, t, ic) in enumerate(inc):
                nbr_f[idx, k] = z_map[nid]
                dt_norm = math.log1p(abs(t_ref - t)) / 15.0
                edge_f[idx, k] = [d_sign, min(w / 15.0, 1.5), dt_norm, ic]
                nbr_mask[idx, k] = 1.0

    return X56, node_f, nbr_f, edge_f, nbr_mask


class TemporalEdgeGATv2(nn.Module):
    """Edge-Featured Temporal GATv2 exportable cleanly to standard ONNX opset 17."""
    def __init__(self, hidden: int = 32):
        super().__init__()
        self.wq = nn.Linear(14, hidden)
        self.wk = nn.Linear(14 + 4, hidden)
        self.wv = nn.Linear(14 + 4, hidden)
        self.attn_a = nn.Parameter(torch.randn(1, 1, hidden) * 0.1)
        self.leaky = nn.LeakyReLU(0.2)
        self.head = nn.Sequential(
            nn.Linear(14 + hidden, 32),
            nn.ReLU(),
            nn.Linear(32, 1),
            nn.Sigmoid(),
        )

    def forward(self, node_feats, nbr_feats, edge_feats, nbr_mask):
        # node_feats: [B, 14], nbr_feats: [B, K, 14], edge_feats: [B, K, 4], nbr_mask: [B, K]
        ne = torch.cat([nbr_feats, edge_feats], dim=-1)
        q = self.wq(node_feats).unsqueeze(1)
        k = self.wk(ne)
        v = self.wv(ne)
        logits = (self.leaky(q + k) * self.attn_a).sum(dim=-1)
        logits = logits + (1.0 - nbr_mask) * (-1e9)
        alpha = torch.softmax(logits, dim=-1).unsqueeze(-1)
        agg = (alpha * v).sum(dim=1)
        return self.head(torch.cat([node_f := node_feats, agg], dim=-1))


def build_eif_tree(X_sub: np.ndarray, depth: int, max_depth: int, rng: np.random.Generator):
    n_pts = X_sub.shape[0]
    if depth >= max_depth or n_pts <= 2:
        return {"leaf_size": int(n_pts)}
    p = rng.uniform(X_sub.min(axis=0), X_sub.max(axis=0))
    n = rng.normal(0.0, 1.0, size=X_sub.shape[1])
    norm = float(np.linalg.norm(n))
    if norm < 1e-8:
        return {"leaf_size": int(n_pts)}
    n = n / norm
    dots = (X_sub - p) @ n
    left_mask = dots <= 0.0
    if left_mask.all() or (~left_mask).all():
        return {"leaf_size": int(n_pts)}
    return {
        "n": [float(v) for v in n],
        "p": [float(v) for v in p],
        "left": build_eif_tree(X_sub[left_mask], depth + 1, max_depth, rng),
        "right": build_eif_tree(X_sub[~left_mask], depth + 1, max_depth, rng),
    }


def c_factor(n: int) -> float:
    if n <= 1:
        return 0.0
    if n == 2:
        return 1.0
    return 2.0 * (math.log(n - 1) + 0.5772156649) - (2.0 * (n - 1) / n)


def _eif_depths_vec(node: dict, Z: np.ndarray, idx: np.ndarray, out: np.ndarray, depth: int):
    if "leaf_size" in node:
        out[idx] = float(depth) + c_factor(node["leaf_size"])
        return
    p = np.array(node["p"], dtype=np.float32)
    n = np.array(node["n"], dtype=np.float32)
    dots = (Z[idx] - p) @ n
    left_mask = dots <= 0.0
    if left_mask.any():
        _eif_depths_vec(node["left"], Z, idx[left_mask], out, depth + 1)
    if (~left_mask).any():
        _eif_depths_vec(node["right"], Z, idx[~left_mask], out, depth + 1)


def score_eif_batch(model_dict: dict, Z: np.ndarray) -> np.ndarray:
    c = c_factor(model_dict["sample_size"])
    trees = model_dict["trees"]
    n_samples = Z.shape[0]
    total_h = np.zeros(n_samples, dtype=np.float64)
    all_idx = np.arange(n_samples)
    tmp = np.zeros(n_samples, dtype=np.float64)
    for t in trees:
        _eif_depths_vec(t, Z, all_idx, tmp, 0)
        total_h += tmp
    return np.clip(2.0 ** (-(total_h / len(trees)) / max(c, 1e-6)), 0.0, 1.0)


def main():
    os.makedirs(MODELS_DIR, exist_ok=True)
    torch.manual_seed(SEED)
    np.random.seed(SEED)
    rng = np.random.default_rng(SEED)

    ibm = extract_ibm_aml(rng)
    pay = extract_paysim(rng)
    ind = generate_indian_cybercrime_corpus()

    all_accts = ibm[0] + pay[0] + ind[0]
    self_feats = {**ibm[1], **pay[1], **ind[1]}
    in_adj = defaultdict(list)
    out_adj = defaultdict(list)
    for src_tuple in (ibm, pay, ind):
        for k, v in src_tuple[2].items():
            in_adj[k].extend(v)
        for k, v in src_tuple[3].items():
            out_adj[k].extend(v)
    labels = {**ibm[4], **pay[4], **ind[4]}
    is_hard_neg = {**ibm[5], **pay[5], **ind[5]}
    comp_ids = {**ibm[6], **pay[6], **ind[6]}

    unique_comps = sorted(set(comp_ids.values()))
    rng.shuffle(unique_comps)
    n_c = len(unique_comps)
    c_train = set(unique_comps[: int(0.60 * n_c)])
    c_val = set(unique_comps[int(0.60 * n_c) : int(0.80 * n_c)])

    train_accts = [a for a in all_accts if comp_ids[a] in c_train]
    val_accts = [a for a in all_accts if comp_ids[a] in c_val]
    test_accts = [a for a in all_accts if comp_ids[a] not in c_train and comp_ids[a] not in c_val]
    print(f"[Split] Train={len(train_accts):,} | Val={len(val_accts):,} | Test={len(test_accts):,} (component-disjoint)")

    X_raw_train = np.stack([self_feats[a] for a in train_accts], axis=0)
    means = X_raw_train.mean(axis=0)
    stds = np.maximum(X_raw_train.std(axis=0), 1e-3)
    with open(os.path.join(MODELS_DIR, "feature_scaler.json"), "w") as f:
        json.dump({"means": [float(v) for v in means], "stds": [float(v) for v in stds]}, f, indent=2)

    z_map = {a: standardize_vec(self_feats[a], means, stds) for a in all_accts}
    X56_tr, nf_tr, nbf_tr, ef_tr, nm_tr = build_56_and_gat_tensors(train_accts, z_map, in_adj, out_adj)
    X56_va, nf_va, nbf_va, ef_va, nm_va = build_56_and_gat_tensors(val_accts, z_map, in_adj, out_adj)
    X56_te, nf_te, nbf_te, ef_te, nm_te = build_56_and_gat_tensors(test_accts, z_map, in_adj, out_adj)

    y_tr = np.array([labels[a] for a in train_accts], dtype=np.int64)
    y_va = np.array([labels[a] for a in val_accts], dtype=np.int64)
    y_te = np.array([labels[a] for a in test_accts], dtype=np.int64)
    hn_te = np.array([is_hard_neg[a] for a in test_accts], dtype=bool)

    # 1. Tuned EIF
    print("[Train] Fitting Tuned EIF (256 trees, depth 10, sample_size 256)...")
    trees = []
    for _ in range(256):
        idx = rng.choice(nf_tr.shape[0], size=min(256, nf_tr.shape[0]), replace=False)
        trees.append(build_eif_tree(nf_tr[idx], 0, 10, rng))
    eif_model = {"sample_size": 256, "trees": trees}
    with open(os.path.join(MODELS_DIR, "eif_model.json"), "w") as f:
        json.dump(eif_model, f)
    eif_va = score_eif_batch(eif_model, nf_va)
    eif_te = score_eif_batch(eif_model, nf_te)

    # 2. Monotone LightGBM -> ONNX
    print("[Train] Fitting Monotone LightGBM...")
    monotone = [1, 1, 1, 1, -1, 1, 1, 0, 0, 0, 0, 0, 1, -1] + [0] * 42
    scale_pos = min(8.0, float((1 - y_tr).sum()) / max(1.0, float(y_tr.sum())))
    lgbm = lgb.LGBMClassifier(
        n_estimators=240, learning_rate=0.05, max_depth=5, num_leaves=24,
        subsample=0.85, colsample_bytree=0.85, min_child_samples=30,
        scale_pos_weight=scale_pos, monotone_constraints=monotone,
        random_state=SEED, n_jobs=-1, verbose=-1,
    )
    lgbm.fit(X56_tr, y_tr, eval_set=[(X56_va, y_va)], callbacks=[lgb.early_stopping(25, verbose=False)])
    lgbm_onnx = convert_lightgbm(lgbm, name="arthchakra_lgbm_v1", initial_types=[("input", FloatTensorType([None, 56]))], target_opset=15, zipmap=False)
    lgbm_path = os.path.join(MODELS_DIR, "lgbm_mule_v1.onnx")
    onnx.save_model(lgbm_onnx, lgbm_path)
    lgbm_va = lgbm.predict_proba(X56_va)[:, 1]
    lgbm_te = lgbm.predict_proba(X56_te)[:, 1]

    # 3. Edge-Featured Temporal GATv2 -> ONNX
    print("[Train] Training Edge-Featured Temporal GATv2...")
    gat = TemporalEdgeGATv2(hidden=32)
    opt = torch.optim.AdamW(gat.parameters(), lr=3e-3, weight_decay=1e-4)
    pw = torch.tensor([scale_pos], dtype=torch.float32)

    t_nf_tr, t_nbf_tr, t_ef_tr, t_nm_tr = map(torch.from_numpy, (nf_tr, nbf_tr, ef_tr, nm_tr))
    t_y_tr = torch.from_numpy(y_tr.astype(np.float32)).unsqueeze(1)
    t_nf_va, t_nbf_va, t_ef_va, t_nm_va = map(torch.from_numpy, (nf_va, nbf_va, ef_va, nm_va))
    t_nf_te, t_nbf_te, t_ef_te, t_nm_te = map(torch.from_numpy, (nf_te, nbf_te, ef_te, nm_te))

    best_ap, best_st = -1.0, None
    bs = 2048
    n_tr = nf_tr.shape[0]
    for epoch in range(28):
        gat.train()
        perm = torch.randperm(n_tr)
        for s in range(0, n_tr, bs):
            b = perm[s : s + bs]
            opt.zero_grad()
            pred = gat(t_nf_tr[b], t_nbf_tr[b], t_ef_tr[b], t_nm_tr[b]).clamp(1e-6, 1.0 - 1e-6)
            loss = -(pw * t_y_tr[b] * torch.log(pred) + (1.0 - t_y_tr[b]) * torch.log(1.0 - pred)).mean()
            loss.backward()
            opt.step()

        gat.eval()
        with torch.no_grad():
            vp = gat(t_nf_va, t_nbf_va, t_ef_va, t_nm_va).squeeze(1).numpy()
            vap = average_precision_score(y_va, vp)
            if vap > best_ap:
                best_ap = vap
                best_st = {k: v.clone() for k, v in gat.state_dict().items()}

    if best_st is not None:
        gat.load_state_dict(best_st)
    gat.eval()
    gat_path = os.path.join(MODELS_DIR, "edge_gatv2_v1.onnx")
    torch.onnx.export(
        gat,
        (t_nf_tr[:1], t_nbf_tr[:1], t_ef_tr[:1], t_nm_tr[:1]),
        gat_path,
        input_names=["node_feats", "nbr_feats", "edge_feats", "nbr_mask"],
        output_names=["score"],
        dynamic_axes={"node_feats": {0: "batch"}, "nbr_feats": {0: "batch"}, "edge_feats": {0: "batch"}, "nbr_mask": {0: "batch"}, "score": {0: "batch"}},
        opset_version=17,
        dynamo=False,
    )
    with torch.no_grad():
        gat_va = gat(t_nf_va, t_nbf_va, t_ef_va, t_nm_va).squeeze(1).numpy()
        gat_te = gat(t_nf_te, t_nbf_te, t_ef_te, t_nm_te).squeeze(1).numpy()

    # 4. Platt Calibrator & Split-Conformal Uncertainty
    S_va = np.column_stack([eif_va, lgbm_va, gat_va])
    S_te = np.column_stack([eif_te, lgbm_te, gat_te])
    cal = LogisticRegression(random_state=SEED)
    cal.fit(S_va, y_va)
    cal_va = cal.predict_proba(S_va)[:, 1]
    cal_te = cal.predict_proba(S_te)[:, 1]

    cal_json = {
        "weights": [float(v) for v in cal.coef_[0]],
        "bias": float(cal.intercept_[0]),
        "feature_names": ["eif_score", "lgbm_prob", "gatv2_prob"],
        "thresholds": {"watch": 0.40, "review": 0.65, "freeze_candidate": 0.85},
    }
    with open(os.path.join(MODELS_DIR, "calibrator.json"), "w") as f:
        json.dump(cal_json, f, indent=2)

    # Split-conformal nonconformity scores |y - p| on Val (alpha=0.10 => 90% coverage)
    nonconf = np.abs(y_va.astype(np.float64) - cal_va)
    q90 = float(np.quantile(nonconf, 0.90))
    conformal_json = {"alpha": 0.10, "q_hat_90": q90, "min_edges_for_confident": 2}
    with open(os.path.join(MODELS_DIR, "conformal.json"), "w") as f:
        json.dump(conformal_json, f, indent=2)

    hn_scores = cal_te[hn_te]
    thr_1pct = float(np.quantile(hn_scores, 0.99)) if len(hn_scores) > 0 else 0.85
    metrics = {
        "dataset": "IBM AML (2.2M) + PaySim (3.0M) + Indian Cybercrime & Hard-Neg (component-disjoint)",
        "train_accounts": len(train_accts),
        "val_accounts": len(val_accts),
        "test_accounts": len(test_accts),
        "test_positives": int(y_te.sum()),
        "test_hard_negatives": int(hn_te.sum()),
        "test_pr_auc": round(float(average_precision_score(y_te, cal_te)), 4),
        "test_roc_auc": round(float(roc_auc_score(y_te, cal_te)), 4),
        "test_brier": round(float(brier_score_loss(y_te, cal_te)), 4),
        "recall_at_1pct_hard_neg_fpr": round(float(y_te[(y_te == 1) & (cal_te >= thr_1pct)].shape[0] / max(1, y_te.sum())), 4),
        "hard_neg_fpr_at_085": round(float((hn_scores >= 0.85).mean()) if len(hn_scores) > 0 else 0.0, 4),
        "lgbm_test_pr_auc": round(float(average_precision_score(y_te, lgbm_te)), 4),
        "edge_gatv2_test_pr_auc": round(float(average_precision_score(y_te, gat_te)), 4),
        "eif_test_pr_auc": round(float(average_precision_score(y_te, eif_te)), 4),
        "conformal_q90": round(q90, 4),
    }
    with open(os.path.join(MODELS_DIR, "training_metrics.json"), "w") as f:
        json.dump(metrics, f, indent=2)
    print("[Metrics]", json.dumps(metrics, indent=2))

    # 5. Export 100 Golden Parity Vectors
    sess_lgbm = ort.InferenceSession(lgbm_path, providers=["CPUExecutionProvider"])
    sess_gat = ort.InferenceSession(gat_path, providers=["CPUExecutionProvider"])
    pos_idx = np.where(y_te == 1)[0][:50]
    hn_idx = np.where(hn_te)[0][:25]
    norm_idx = np.where((y_te == 0) & (~hn_te))[0][:25]
    pick = np.concatenate([pos_idx, hn_idx, norm_idx])[:100]

    golden = []
    for i in pick:
        x56 = X56_te[i : i + 1].astype(np.float32)
        nf = nf_te[i : i + 1].astype(np.float32)
        nbf = nbf_te[i : i + 1].astype(np.float32)
        ef = ef_te[i : i + 1].astype(np.float32)
        nm = nm_te[i : i + 1].astype(np.float32)
        lgbm_p = float(sess_lgbm.run(None, {"input": x56})[1][0, 1])
        gat_p = float(sess_gat.run(None, {"node_feats": nf, "nbr_feats": nbf, "edge_feats": ef, "nbr_mask": nm})[0][0, 0])
        eif_s = float(eif_te[i])
        logit = cal_json["bias"] + cal_json["weights"][0] * eif_s + cal_json["weights"][1] * lgbm_p + cal_json["weights"][2] * gat_p
        cal_p = 1.0 / (1.0 + math.exp(-logit))
        golden.append({
            "x56": [float(v) for v in x56[0]],
            "node_feats": [float(v) for v in nf[0]],
            "nbr_feats": [[float(v) for v in row] for row in nbf[0]],
            "edge_feats": [[float(v) for v in row] for row in ef[0]],
            "nbr_mask": [float(v) for v in nm[0]],
            "eif_score": eif_s,
            "lgbm_prob": lgbm_p,
            "gatv2_prob": gat_p,
            "calibrated_prob": cal_p,
        })
    with open(os.path.join(MODELS_DIR, "golden_parity_vectors.json"), "w") as f:
        json.dump(golden, f)
    print(f"[Parity] Exported {len(golden)} golden parity vectors to models/golden_parity_vectors.json")


if __name__ == "__main__":
    main()
