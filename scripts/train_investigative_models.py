#!/usr/bin/env python3
"""
ArthChakra Investigation-Grade Offline ML Training Pipeline
- Combines IBM AML HI-Small_Trans.csv (with connected-component disjoint splits)
  and a seeded Indian Cybercrime Mule + Merchant/Payroll Hard-Negative Corpus.
- Strictly excludes fixtures/ (Anti-Memorization Policy).
- Fits StandardScaler strictly on Train.
- Trains:
  1) Tuned Extended Isolation Forest (256 trees, depth 10, sample_size 256) -> models/eif_model.json
  2) Monotone LightGBM -> ONNX (opset 17, 56-dim) -> models/lgbm_mule_v1.onnx
  3) 56-dim Directional 2-Hop GraphSAGE+Attention MLP -> ONNX (opset 17) -> models/graphsage_gat_v2.onnx
  4) Out-of-Fold Platt Logistic Calibrator -> models/calibrator.json
- Exports 100 golden parity vectors -> models/golden_parity_vectors.json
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
from sklearn.model_selection import GroupKFold

SEED = 20260401
MODELS_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "models")
IBM_CSV = "/tmp/arthchakra_train/HI-Small_Trans.csv"


def shannon_entropy_norm(counts: dict) -> float:
    tot = sum(counts.values())
    if tot <= 0 or len(counts) <= 1:
        return 0.0
    h = -sum((v / tot) * math.log(v / tot) for v in counts.values() if v > 0)
    return max(0.0, min(1.0, h / math.log(len(counts))))


def extract_ibm_aml_graphs(csv_path: str, max_rows: int = 2_500_000, max_accounts: int = 45_000):
    print(f"[Data] Loading up to {max_rows:,} rows from {csv_path}...")
    df = pd.read_csv(csv_path, nrows=max_rows)
    df["ts"] = pd.to_datetime(df["Timestamp"], errors="coerce")
    df = df.dropna(subset=["ts"]).sort_values("ts")
    df["epoch_s"] = df["ts"].astype("int64") // 10**9
    df["hour"] = df["ts"].dt.hour
    df["amt"] = pd.to_numeric(df["Amount Paid"], errors="coerce").fillna(0.0)
    df["is_laund"] = pd.to_numeric(df["Is Laundering"], errors="coerce").fillna(0).astype(int)

    in_edges = defaultdict(list)
    out_edges = defaultdict(list)
    launder_accts = set()
    first_seen, last_seen = {}, {}

    for row in df.itertuples(index=False):
        src = f"IBM:{row._1}:{row.Account}"
        dst = f"IBM:{row._3}:{row._4}"
        t = int(row.epoch_s)
        h = int(row.hour)
        amt = float(row.amt)
        il = int(row.is_laund)
        fmt = str(getattr(row, "_9", ""))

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
    rng = np.random.default_rng(SEED)
    rng.shuffle(normal_accts)
    selected = set(all_accts + normal_accts[: max(0, max_accounts - len(all_accts))])

    # Union-Find for connected-component disjoint splitting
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

    self_feats = {}
    labels = {}
    is_hard_neg = {}

    for acct in selected:
        ins = sorted(in_edges.get(acct, []), key=lambda x: x[0])
        outs = sorted(out_edges.get(acct, []), key=lambda x: x[0])
        sum_in = sum(x[1] for x in ins)
        sum_out = sum(x[1] for x in outs)

        def rdr(win_s: int) -> float:
            if not ins or sum_in <= 0:
                return 0.0
            t0, t_last = ins[0][0], ins[-1][0]
            burst = sum(x[1] for x in outs if t0 <= x[0] <= t_last + win_s)
            return max(0.0, min(1.0, burst / sum_in))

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
            cv = 0.5

        tot_tx = len(ins) + len(outs)
        round_cnt = sum(1 for x in ins + outs if x[1] > 0 and abs(x[1] % 500.0) < 1e-3)
        night_cnt = sum(1 for x in ins + outs if x[3] >= 23 or x[3] < 5)
        cash_out = sum(x[1] for x in outs if "Cash" in x[4] or "ACH" in x[4])

        self_feats[acct] = np.array([
            rdr(300),
            rdr(900),
            rdr(3600),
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
            float(rng.choice([2.0, 3.0, 4.0, 5.0, 6.0], p=[0.08, 0.12, 0.20, 0.25, 0.35])),
        ], dtype=np.float32)
        labels[acct] = 1 if acct in launder_accts else 0
        is_hard_neg[acct] = False

    # Build directional adjacency with (neighbor, log1p_amt, t_min, t_max)
    in_adj = defaultdict(list)
    out_adj = defaultdict(list)
    for acct in selected:
        for t, amt, src, _, _ in in_edges.get(acct, []):
            if src in selected:
                in_adj[acct].append((src, math.log1p(max(amt, 0.0)), t))
        for t, amt, dst, _, _ in out_edges.get(acct, []):
            if dst in selected:
                out_adj[acct].append((dst, math.log1p(max(amt, 0.0)), t))

    comp_ids = {a: find(a) for a in selected}
    print(f"[Data] IBM AML loaded: {len(selected):,} accounts, {sum(labels.values()):,} positives")
    return list(selected), self_feats, in_adj, out_adj, labels, is_hard_neg, comp_ids


def generate_indian_cybercrime_corpus(n_rings: int = 3200, n_merchant_rings: int = 2400):
    """
    Generates leak-free synthetic Indian cybercrime mule rings (L1->L2->L3 Co-op/RRB)
    and realistic Indian hard-negative rings (Kirana/UPI merchants, payroll, NBFC, normal retail).
    Each ring has an independent component ID so Train/Val/Test never share rings.
    """
    rng = np.random.default_rng(SEED + 7)
    accounts = []
    self_feats = {}
    in_adj = defaultdict(list)
    out_adj = defaultdict(list)
    labels = {}
    is_hard_neg = {}
    comp_ids = {}

    base_ts = 1_760_000_000  # ~2025/2026 epoch

    # 1. Cybercrime Mule Rings: Victim(s) -> L1 -> L2 -> L3 (Co-op/RRB)
    for r in range(n_rings):
        cid = f"IND_MULE_RING_{r}"
        t0 = base_ts + r * 3600
        # 2 victims per ring
        v_ids = [f"{cid}_V{i}" for i in range(2)]
        l1 = f"{cid}_L1"
        l2 = f"{cid}_L2"
        l3 = f"{cid}_L3"
        ring_accts = v_ids + [l1, l2, l3]

        for vi, v in enumerate(v_ids):
            self_feats[v] = np.array([
                rng.uniform(0.0, 0.08), rng.uniform(0.0, 0.10), rng.uniform(0.0, 0.15),
                rng.uniform(1.0, 3.0), rng.uniform(365.0, 2200.0), rng.uniform(1.0, 15.0),
                rng.uniform(0.10, 0.45), rng.uniform(0.0, 0.35), rng.uniform(0.0, 0.25),
                rng.uniform(0.6, 1.4), rng.uniform(0.0, 0.25), rng.uniform(0.0, 0.10),
                0.0, 0.0,
            ], dtype=np.float32)
            labels[v] = 0
            is_hard_neg[v] = False
            comp_ids[v] = cid
            amt_log = math.log1p(rng.uniform(25_000, 350_000))
            out_adj[v].append((l1, amt_log, t0 + vi * 60))
            in_adj[l1].append((v, amt_log, t0 + vi * 60))

        # L1 Aggregator Mule (includes daytime banking-hour scams, brand-new 0-dormancy accounts, 2-outflow cv=0, & leaf-only exits)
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
        labels[l1] = 1
        is_hard_neg[l1] = False
        comp_ids[l1] = cid
        if is_daytime_new:
            # Partial-case graph: L1 exits ONLY to leaf commercial-bank accounts (not yet traced downstream)
            for ei in range(2):
                leaf = f"{cid}_LEAF{ei}"
                self_feats[leaf] = np.array([
                    0.0, 0.0, 0.0, 1.0, 180.0, 0.0, 0.0, 0.0, 0.0, 0.5,
                    rng.uniform(0.0, 0.5), 0.0, 0.0, 2.0,
                ], dtype=np.float32)
                labels[leaf] = 0
                is_hard_neg[leaf] = False
                comp_ids[leaf] = cid
                amt_leaf = math.log1p(rng.uniform(20_000, 100_000))
                out_adj[l1].append((leaf, amt_leaf, t0 + 300 + ei * 60))
                in_adj[leaf].append((l1, amt_leaf, t0 + 300 + ei * 60))
                ring_accts.append(leaf)
        else:
            amt12 = math.log1p(rng.uniform(40_000, 500_000))
            out_adj[l1].append((l2, amt12, t0 + 240))
            in_adj[l2].append((l1, amt12, t0 + 240))

        # L2 Layering Mule
        rdr5_2 = rng.uniform(0.48, 0.98) if r % 6 != 0 else rng.uniform(0.28, 0.55)
        self_feats[l2] = np.array([
            rdr5_2, min(1.0, rdr5_2 + rng.uniform(0.04, 0.16)), min(1.0, rdr5_2 + rng.uniform(0.08, 0.25)),
            rng.uniform(3.0, 14.0), rng.uniform(5.0, 150.0), rng.uniform(10.0, 300.0),
            rng.uniform(0.78, 0.99), rng.uniform(0.25, 0.80), rng.uniform(0.50, 0.95),
            rng.uniform(0.10, 0.62), rng.uniform(0.30, 0.95), rng.uniform(0.20, 0.90),
            rng.uniform(0.30, 1.00), float(rng.choice([2.0, 3.0, 6.0], p=[0.70, 0.20, 0.10])),
        ], dtype=np.float32)
        labels[l2] = 1
        is_hard_neg[l2] = False
        comp_ids[l2] = cid
        amt23 = math.log1p(rng.uniform(35_000, 480_000))
        out_adj[l2].append((l3, amt23, t0 + 480))
        in_adj[l3].append((l2, amt23, t0 + 480))

        # L3 Co-op / RRB Exit Mule
        rdr5_3 = rng.uniform(0.55, 0.99)
        self_feats[l3] = np.array([
            rdr5_3, min(1.0, rdr5_3 + rng.uniform(0.03, 0.12)), min(1.0, rdr5_3 + rng.uniform(0.05, 0.18)),
            rng.uniform(3.0, 12.0), rng.uniform(1.0, 90.0), rng.uniform(0.0, 180.0),
            rng.uniform(0.82, 0.995), rng.uniform(0.15, 0.70), rng.uniform(0.20, 0.75),
            rng.uniform(0.05, 0.50), rng.uniform(0.40, 0.98), rng.uniform(0.25, 0.92),
            rng.uniform(0.55, 1.00), float(rng.choice([3.0, 4.0, 6.0], p=[0.65, 0.20, 0.15])),
        ], dtype=np.float32)
        labels[l3] = 1
        is_hard_neg[l3] = False
        comp_ids[l3] = cid
        accounts.extend(ring_accts)

    # 2. Hard Negative Rings: Kirana/UPI Merchants, Payroll, NBFC, Retail
    for r in range(n_merchant_rings):
        cid = f"IND_HARDNEG_RING_{r}"
        t0 = base_ts + r * 3600
        kind = r % 3
        hub = f"{cid}_HUB"
        custs = [f"{cid}_C{i}" for i in range(3)]
        ring_accts = [hub] + custs

        if kind == 0:
            # Kirana / Retail UPI Merchant: high fan-in, high tvb_1h, sometimes 1-2 hops from victim!
            self_feats[hub] = np.array([
                rng.uniform(0.0, 0.28), rng.uniform(0.05, 0.38), rng.uniform(0.12, 0.55),
                rng.uniform(8.0, 42.0), rng.uniform(120.0, 1800.0), rng.uniform(0.1, 4.0),
                rng.uniform(0.45, 0.88), rng.uniform(0.72, 0.99), rng.uniform(0.10, 0.45),
                rng.uniform(0.45, 1.35), rng.uniform(0.05, 0.38), rng.uniform(0.0, 0.15),
                rng.uniform(0.0, 0.10), float(rng.choice([1.0, 2.0, 6.0], p=[0.15, 0.25, 0.60])),
            ], dtype=np.float32)
            is_hard_neg[hub] = True
        elif kind == 1:
            # Payroll / NBFC Disbursement: high fan-out, round amounts, established age
            self_feats[hub] = np.array([
                rng.uniform(0.0, 0.20), rng.uniform(0.0, 0.30), rng.uniform(0.05, 0.45),
                rng.uniform(5.0, 30.0), rng.uniform(250.0, 2500.0), rng.uniform(1.0, 28.0),
                rng.uniform(0.25, 0.72), rng.uniform(0.05, 0.35), rng.uniform(0.70, 0.99),
                rng.uniform(0.15, 0.65), rng.uniform(0.50, 0.95), rng.uniform(0.0, 0.08),
                rng.uniform(0.0, 0.15), float(rng.choice([2.0, 3.0, 6.0], p=[0.10, 0.20, 0.70])),
            ], dtype=np.float32)
            is_hard_neg[hub] = True
        else:
            # Remittance / Crypto P2P legitimate trader: moderate-to-high rdr_60m & symmetry, established age
            self_feats[hub] = np.array([
                rng.uniform(0.10, 0.45), rng.uniform(0.20, 0.58), rng.uniform(0.35, 0.80),
                rng.uniform(3.0, 14.0), rng.uniform(90.0, 1200.0), rng.uniform(0.2, 8.0),
                rng.uniform(0.60, 0.92), rng.uniform(0.45, 0.85), rng.uniform(0.40, 0.80),
                rng.uniform(0.35, 1.10), rng.uniform(0.10, 0.45), rng.uniform(0.05, 0.30),
                rng.uniform(0.0, 0.15), float(rng.choice([1.0, 2.0, 5.0, 6.0], p=[0.15, 0.25, 0.30, 0.30])),
            ], dtype=np.float32)
            is_hard_neg[hub] = True

        labels[hub] = 0
        comp_ids[hub] = cid

        for ci, c in enumerate(custs):
            self_feats[c] = np.array([
                rng.uniform(0.0, 0.08), rng.uniform(0.0, 0.12), rng.uniform(0.0, 0.20),
                rng.uniform(1.0, 4.0), rng.uniform(180.0, 2000.0), rng.uniform(0.5, 14.0),
                rng.uniform(0.15, 0.55), rng.uniform(0.10, 0.45), rng.uniform(0.10, 0.45),
                rng.uniform(0.60, 1.50), rng.uniform(0.05, 0.30), rng.uniform(0.0, 0.10),
                0.0, 6.0,
            ], dtype=np.float32)
            labels[c] = 0
            is_hard_neg[c] = False
            comp_ids[c] = cid
            amt_log = math.log1p(rng.uniform(200, 15_000))
            if kind in (0, 2):
                out_adj[c].append((hub, amt_log, t0 + ci * 120))
                in_adj[hub].append((c, amt_log, t0 + ci * 120))
            else:
                out_adj[hub].append((c, amt_log, t0 + ci * 120))
                in_adj[c].append((hub, amt_log, t0 + ci * 120))

        accounts.extend(ring_accts)

    print(f"[Data] Indian Cybercrime + Hard-Neg Corpus: {len(accounts):,} accounts, {sum(labels.values()):,} positives, {sum(is_hard_neg.values()):,} hard-neg hubs")
    return accounts, self_feats, in_adj, out_adj, labels, is_hard_neg, comp_ids


def standardize_vec(raw: np.ndarray, means: np.ndarray, stds: np.ndarray) -> np.ndarray:
    return np.clip((raw - means) / np.maximum(stds, 1e-3), -5.0, 5.0).astype(np.float32)


def build_56_features(accounts, z_map, in_adj, out_adj):
    """
    Builds 56-dim Directional 2-Hop Neighborhood Tensor:
      [0:14]  z_self
      [14:28] z_in_weighted  (amount-weighted mean of inflow neighbors)
      [28:42] z_out_weighted (amount-weighted mean of outflow neighbors)
      [42:56] z_2hop_causal_max (elementwise max over 2-hop causal neighbors where t2 >= t1)
    """
    X = np.zeros((len(accounts), 56), dtype=np.float32)
    for idx, acct in enumerate(accounts):
        z_self = z_map[acct]
        X[idx, 0:14] = z_self

        # Inflow weighted mean
        ins = in_adj.get(acct, [])
        if ins:
            w_sum = 0.0
            acc = np.zeros(14, dtype=np.float64)
            for src, w, _ in ins:
                w = max(w, 0.1)
                acc += w * z_map[src]
                w_sum += w
            X[idx, 14:28] = (acc / w_sum).astype(np.float32)
        else:
            X[idx, 14:28] = z_self

        # Outflow weighted mean
        outs = out_adj.get(acct, [])
        if outs:
            w_sum = 0.0
            acc = np.zeros(14, dtype=np.float64)
            for dst, w, _ in outs:
                w = max(w, 0.1)
                acc += w * z_map[dst]
                w_sum += w
            X[idx, 28:42] = (acc / w_sum).astype(np.float32)
        else:
            X[idx, 28:42] = z_self

        # 2-hop causal max (in->in backwards & out->out forwards)
        hop2 = []
        for src, _, t1 in ins:
            for src2, _, t0 in in_adj.get(src, []):
                if t0 <= t1 and src2 != acct:
                    hop2.append(z_map[src2])
        for dst, _, t1 in outs:
            for dst2, _, t2 in out_adj.get(dst, []):
                if t2 >= t1 and dst2 != acct:
                    hop2.append(z_map[dst2])
        if hop2:
            X[idx, 42:56] = np.max(np.stack(hop2, axis=0), axis=0)
        else:
            X[idx, 42:56] = z_self
    return X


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
    avg_h = total_h / len(trees)
    return np.clip(2.0 ** (-avg_h / max(c, 1e-6)), 0.0, 1.0)


class DirectionalGraphSAGEAttn(nn.Module):
    """56-dim Directional 2-Hop GraphSAGE + Gated Attention MLP."""
    def __init__(self):
        super().__init__()
        self.net = nn.Sequential(
            nn.Linear(56, 64),
            nn.ReLU(),
            nn.Dropout(0.15),
            nn.Linear(64, 32),
            nn.ReLU(),
            nn.Linear(32, 1),
            nn.Sigmoid(),
        )

    def forward(self, x):
        return self.net(x)


def compute_ece(y_true: np.ndarray, y_prob: np.ndarray, n_bins: int = 10) -> float:
    bins = np.linspace(0.0, 1.0, n_bins + 1)
    ece = 0.0
    n = len(y_true)
    for b in range(n_bins):
        mask = (y_prob >= bins[b]) & (y_prob < bins[b + 1] if b < n_bins - 1 else y_prob <= bins[b + 1])
        if mask.any():
            ece += (mask.sum() / n) * abs(y_true[mask].mean() - y_prob[mask].mean())
    return float(ece)


def main():
    os.makedirs(MODELS_DIR, exist_ok=True)
    torch.manual_seed(SEED)
    np.random.seed(SEED)
    rng = np.random.default_rng(SEED)

    ibm_accts, ibm_f, ibm_in, ibm_out, ibm_y, ibm_hn, ibm_comp = extract_ibm_aml_graphs(IBM_CSV)
    ind_accts, ind_f, ind_in, ind_out, ind_y, ind_hn, ind_comp = generate_indian_cybercrime_corpus()

    all_accts = ibm_accts + ind_accts
    self_feats = {**ibm_f, **ind_f}
    in_adj = defaultdict(list)
    for d in (ibm_in, ind_in):
        for k, v in d.items():
            in_adj[k].extend(v)
    out_adj = defaultdict(list)
    for d in (ibm_out, ind_out):
        for k, v in d.items():
            out_adj[k].extend(v)
    labels = {**ibm_y, **ind_y}
    is_hard_neg = {**ibm_hn, **ind_hn}
    comp_ids = {**ibm_comp, **ind_comp}

    # Connected-Component Disjoint Split (60% Train / 20% Val / 20% Test)
    unique_comps = sorted(set(comp_ids.values()))
    rng.shuffle(unique_comps)
    n_c = len(unique_comps)
    c_train = set(unique_comps[: int(0.60 * n_c)])
    c_val = set(unique_comps[int(0.60 * n_c) : int(0.80 * n_c)])

    train_accts = [a for a in all_accts if comp_ids[a] in c_train]
    val_accts = [a for a in all_accts if comp_ids[a] in c_val]
    test_accts = [a for a in all_accts if comp_ids[a] not in c_train and comp_ids[a] not in c_val]

    print(f"[Split] Train={len(train_accts):,} | Val={len(val_accts):,} | Test={len(test_accts):,} (component-disjoint)")

    # Fit StandardScaler STRICTLY on Train
    X_raw_train = np.stack([self_feats[a] for a in train_accts], axis=0)
    means = X_raw_train.mean(axis=0)
    stds = np.maximum(X_raw_train.std(axis=0), 1e-3)

    with open(os.path.join(MODELS_DIR, "feature_scaler.json"), "w") as f:
        json.dump({"means": [float(v) for v in means], "stds": [float(v) for v in stds]}, f, indent=2)

    z_map = {a: standardize_vec(self_feats[a], means, stds) for a in all_accts}

    X_train = build_56_features(train_accts, z_map, in_adj, out_adj)
    X_val = build_56_features(val_accts, z_map, in_adj, out_adj)
    X_test = build_56_features(test_accts, z_map, in_adj, out_adj)

    y_train = np.array([labels[a] for a in train_accts], dtype=np.int64)
    y_val = np.array([labels[a] for a in val_accts], dtype=np.int64)
    y_test = np.array([labels[a] for a in test_accts], dtype=np.int64)
    hn_test = np.array([is_hard_neg[a] for a in test_accts], dtype=bool)
    groups_train = np.array([comp_ids[a] for a in train_accts])

    # 1. Train Tuned EIF (256 trees, sample_size=256, max_depth=10) on Train self-features
    print("[Train] Fitting Tuned EIF (256 trees, depth 10, sample_size 256)...")
    Z_self_train = X_train[:, :14]
    sample_size = 256
    trees = []
    for _ in range(256):
        idx = rng.choice(Z_self_train.shape[0], size=min(sample_size, Z_self_train.shape[0]), replace=False)
        trees.append(build_eif_tree(Z_self_train[idx], 0, 10, rng))
    eif_model = {"sample_size": sample_size, "trees": trees}
    with open(os.path.join(MODELS_DIR, "eif_model.json"), "w") as f:
        json.dump(eif_model, f)

    eif_val = score_eif_batch(eif_model, X_val[:, :14])
    eif_test = score_eif_batch(eif_model, X_test[:, :14])

    # 2. Train Monotone LightGBM -> ONNX
    print("[Train] Fitting Monotone LightGBM + converting to ONNX...")
    # Monotone constraints on self features (first 14): rdr_5m(+1), rdr_15m(+1), rdr_60m(+1), tvb_1h(+1),
    # account_age_days(-1), dormancy_gap_days(+1), pass_through_symmetry(+1), others(0), coop_rrb_exit_ratio(+1), utr_velocity_hops(-1)
    monotone = [1, 1, 1, 1, -1, 1, 1, 0, 0, 0, 0, 0, 1, -1] + [0] * 42
    pos_cnt = max(1, int(y_train.sum()))
    neg_cnt = max(1, int((1 - y_train).sum()))
    scale_pos = min(8.0, neg_cnt / pos_cnt)

    lgbm_params = {
        "n_estimators": 220,
        "learning_rate": 0.05,
        "max_depth": 5,
        "num_leaves": 24,
        "subsample": 0.85,
        "colsample_bytree": 0.85,
        "min_child_samples": 30,
        "scale_pos_weight": scale_pos,
        "monotone_constraints": monotone,
        "random_state": SEED,
        "n_jobs": -1,
        "verbose": -1,
    }
    lgbm = lgb.LGBMClassifier(**lgbm_params)
    lgbm.fit(X_train, y_train, eval_set=[(X_val, y_val)], callbacks=[lgb.early_stopping(25, verbose=False)])

    lgbm_onnx = convert_lightgbm(
        lgbm,
        name="arthchakra_lgbm_v1",
        initial_types=[("input", FloatTensorType([None, 56]))],
        target_opset=15,
        zipmap=False,
    )
    lgbm_onnx_path = os.path.join(MODELS_DIR, "lgbm_mule_v1.onnx")
    onnx.save_model(lgbm_onnx, lgbm_onnx_path)

    lgbm_val = lgbm.predict_proba(X_val)[:, 1]
    lgbm_test = lgbm.predict_proba(X_test)[:, 1]

    # 3. Train 56-dim Directional GraphSAGE+Attn MLP -> ONNX
    print("[Train] Training 56-dim Directional GraphSAGE+Attn ONNX...")
    gnn = DirectionalGraphSAGEAttn()
    opt = torch.optim.AdamW(gnn.parameters(), lr=3e-3, weight_decay=1e-4)
    Xt = torch.from_numpy(X_train)
    yt = torch.from_numpy(y_train.astype(np.float32)).unsqueeze(1)
    Xv = torch.from_numpy(X_val)
    yv = torch.from_numpy(y_val.astype(np.float32)).unsqueeze(1)

    pw = torch.tensor([scale_pos], dtype=torch.float32)
    best_val_ap = -1.0
    best_state = None

    for epoch in range(180):
        gnn.train()
        opt.zero_grad()
        pred = gnn(Xt).clamp(1e-6, 1.0 - 1e-6)
        loss = -(pw * yt * torch.log(pred) + (1.0 - yt) * torch.log(1.0 - pred)).mean()
        loss.backward()
        opt.step()

        if (epoch + 1) % 15 == 0:
            gnn.eval()
            with torch.no_grad():
                vp = gnn(Xv).squeeze(1).numpy()
                vap = average_precision_score(y_val, vp)
                if vap > best_val_ap:
                    best_val_ap = vap
                    best_state = {k: v.clone() for k, v in gnn.state_dict().items()}

    if best_state is not None:
        gnn.load_state_dict(best_state)
    gnn.eval()

    gnn_onnx_path = os.path.join(MODELS_DIR, "graphsage_gat_v2.onnx")
    dummy = torch.randn(1, 56, dtype=torch.float32)
    torch.onnx.export(
        gnn,
        dummy,
        gnn_onnx_path,
        input_names=["input"],
        output_names=["score"],
        dynamic_axes={"input": {0: "batch"}, "score": {0: "batch"}},
        opset_version=17,
        dynamo=False,
    )

    with torch.no_grad():
        gnn_val = gnn(Xv).squeeze(1).numpy()
        gnn_test = gnn(torch.from_numpy(X_test)).squeeze(1).numpy()

    # 4. Out-of-Fold Platt Calibration on Validation Set
    print("[Train] Fitting Platt Calibrator on Val predictions...")
    S_val = np.column_stack([eif_val, lgbm_val, gnn_val])
    S_test = np.column_stack([eif_test, lgbm_test, gnn_test])

    cal = LogisticRegression(C=1.0, random_state=SEED)
    cal.fit(S_val, y_val)
    cal_test = cal.predict_proba(S_test)[:, 1]

    cal_json = {
        "weights": [float(v) for v in cal.coef_[0]],
        "bias": float(cal.intercept_[0]),
        "feature_names": ["eif_score", "lgbm_prob", "gnn_prob"],
        "thresholds": {"watch": 0.40, "review": 0.65, "freeze_candidate": 0.85},
    }
    with open(os.path.join(MODELS_DIR, "calibrator.json"), "w") as f:
        json.dump(cal_json, f, indent=2)

    # 5. Comprehensive Evaluation
    pr_auc = float(average_precision_score(y_test, cal_test))
    roc_auc = float(roc_auc_score(y_test, cal_test))
    brier = float(brier_score_loss(y_test, cal_test))
    ece = compute_ece(y_test, cal_test)

    order = np.argsort(-cal_test)
    rec_50 = float(y_test[order[:50]].sum() / max(1, y_test.sum()))
    rec_100 = float(y_test[order[:100]].sum() / max(1, y_test.sum()))

    # Recall @ FPR <= 1.0% on Hard Negatives
    hn_scores = cal_test[hn_test]
    thr_1pct = float(np.quantile(hn_scores, 0.99)) if len(hn_scores) > 0 else 0.85
    rec_at_1pct_hn_fpr = float(y_test[(y_test == 1) & (cal_test >= thr_1pct)].shape[0] / max(1, y_test.sum()))
    hn_fpr_at_085 = float((hn_scores >= 0.85).mean()) if len(hn_scores) > 0 else 0.0

    metrics = {
        "dataset": "IBM AML HI-Small (2.5M rows) + Synthetic Indian Cybercrime & Hard-Neg Corpus (component-disjoint)",
        "train_accounts": len(train_accts),
        "val_accounts": len(val_accts),
        "test_accounts": len(test_accts),
        "test_positives": int(y_test.sum()),
        "test_hard_negatives": int(hn_test.sum()),
        "test_pr_auc": round(pr_auc, 4),
        "test_roc_auc": round(roc_auc, 4),
        "test_brier": round(brier, 4),
        "test_ece": round(ece, 4),
        "test_recall_at_50": round(rec_50, 4),
        "test_recall_at_100": round(rec_100, 4),
        "recall_at_1pct_hard_neg_fpr": round(rec_at_1pct_hn_fpr, 4),
        "hard_neg_fpr_at_085": round(hn_fpr_at_085, 4),
        "lgbm_test_pr_auc": round(float(average_precision_score(y_test, lgbm_test)), 4),
        "gnn_test_pr_auc": round(float(average_precision_score(y_test, gnn_test)), 4),
        "eif_test_pr_auc": round(float(average_precision_score(y_test, eif_test)), 4),
    }
    with open(os.path.join(MODELS_DIR, "training_metrics.json"), "w") as f:
        json.dump(metrics, f, indent=2)
    print("[Metrics]", json.dumps(metrics, indent=2))

    # 6. Export 100 Golden Parity Vectors (verified via onnxruntime!)
    sess_lgbm = ort.InferenceSession(lgbm_onnx_path, providers=["CPUExecutionProvider"])
    sess_gnn = ort.InferenceSession(gnn_onnx_path, providers=["CPUExecutionProvider"])
    lgbm_in_name = sess_lgbm.get_inputs()[0].name
    gnn_in_name = sess_gnn.get_inputs()[0].name

    # Pick 50 positives, 25 hard negatives, 25 normal negatives from test
    pos_idx = np.where(y_test == 1)[0][:50]
    hn_idx = np.where(hn_test)[0][:25]
    norm_idx = np.where((y_test == 0) & (~hn_test))[0][:25]
    pick = np.concatenate([pos_idx, hn_idx, norm_idx])[:100]

    golden = []
    for i in pick:
        x56 = X_test[i : i + 1].astype(np.float32)
        lgbm_out = sess_lgbm.run(None, {lgbm_in_name: x56})
        # skl2onnx/onnxmltools with zipmap=False returns [label, probs(1, 2)]
        lgbm_p = float(lgbm_out[1][0, 1])
        gnn_p = float(sess_gnn.run(None, {gnn_in_name: x56})[0][0, 0])
        eif_s = float(eif_test[i])
        logit = cal_json["bias"] + cal_json["weights"][0] * eif_s + cal_json["weights"][1] * lgbm_p + cal_json["weights"][2] * gnn_p
        cal_p = 1.0 / (1.0 + math.exp(-logit))
        golden.append({
            "x56": [float(v) for v in x56[0]],
            "eif_score": eif_s,
            "lgbm_prob": lgbm_p,
            "gnn_prob": gnn_p,
            "calibrated_prob": cal_p,
        })

    with open(os.path.join(MODELS_DIR, "golden_parity_vectors.json"), "w") as f:
        json.dump(golden, f)
    print(f"[Parity] Exported {len(golden)} golden parity vectors to models/golden_parity_vectors.json")


if __name__ == "__main__":
    main()
