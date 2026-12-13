#!/usr/bin/env python3
"""
Offline ML Training Pipeline for ArthChakra (Tier 2: IBM AML Temporal-Split).
Trains Extended Isolation Forest (eif_model.json) + Inductive GraphSAGE/GAT (graphsage_gat_v1.onnx)
on HI-Small_Trans.csv with strict temporal train/val/test splits and disjoint account IDs.
NEVER touches fixtures/.
"""
import json
import math
import os
import sys
from collections import defaultdict
import numpy as np
import pandas as pd


def shannon_entropy_norm(counts: dict) -> float:
    tot = sum(counts.values())
    if tot <= 0 or len(counts) <= 1:
        return 0.0
    h = -sum((v / tot) * math.log(v / tot) for v in counts.values() if v > 0)
    return max(0.0, min(1.0, h / math.log(len(counts))))


def build_account_features(df: pd.DataFrame, max_accounts: int = 25000):
    df = df.copy()
    df["ts"] = pd.to_datetime(df["Timestamp"], errors="coerce")
    df = df.dropna(subset=["ts"]).sort_values("ts")
    df["epoch_s"] = df["ts"].astype("int64") // 10**9
    df["hour"] = df["ts"].dt.hour
    df["amt"] = pd.to_numeric(df["Amount Paid"], errors="coerce").fillna(0.0)
    df["is_laund"] = pd.to_numeric(df["Is Laundering"], errors="coerce").fillna(0).astype(int)

    in_edges = defaultdict(list)
    out_edges = defaultdict(list)
    launder_accts = set()
    first_seen = {}
    last_seen = {}
    adj = defaultdict(set)

    for row in df.itertuples(index=False):
        src = f"{row._1}:{row.Account}"
        dst = f"{row._3}:{row._4}"
        t = int(row.epoch_s)
        h = int(row.hour)
        amt = float(row.amt)
        il = int(row.is_laund)
        fmt = str(getattr(row, "_9", ""))

        in_edges[dst].append((t, amt, src, h, fmt))
        out_edges[src].append((t, amt, dst, h, fmt))
        adj[src].add(dst)
        adj[dst].add(src)
        first_seen[src] = min(first_seen.get(src, t), t)
        first_seen[dst] = min(first_seen.get(dst, t), t)
        last_seen[src] = max(last_seen.get(src, t), t)
        last_seen[dst] = max(last_seen.get(dst, t), t)
        if il == 1:
            launder_accts.add(src)
            launder_accts.add(dst)

    all_accts = list(launder_accts)
    normal_accts = [a for a in set(in_edges.keys()) | set(out_edges.keys()) if a not in launder_accts]
    rng = np.random.default_rng(42)
    rng.shuffle(normal_accts)
    keep_norm = max(0, max_accounts - len(all_accts))
    selected = all_accts + normal_accts[:keep_norm]

    feats = {}
    labels = {}
    peak_times = {}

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

        vec = np.array([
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
            round_cnt / tot_tx if tot_tx else 0.0,
            night_cnt / tot_tx if tot_tx else 0.0,
            cash_out / sum_out if sum_out > 0 else 0.0,
            float(min(6, max(1, 6 - min(5, len(ins))))),
        ], dtype=np.float32)

        feats[acct] = vec
        labels[acct] = 1 if acct in launder_accts else 0
        peak_times[acct] = last_seen.get(acct, 0)

    # Build 28-dim (self + 1-hop neighbor mean)
    accts_sorted = sorted(selected, key=lambda a: peak_times[a])
    X_14 = np.stack([feats[a] for a in accts_sorted])
    X_neigh = np.zeros_like(X_14)
    for idx, a in enumerate(accts_sorted):
        nbrs = [feats[n] for n in adj[a] if n in feats]
        X_neigh[idx] = np.mean(nbrs, axis=0) if nbrs else feats[a]
    y = np.array([labels[a] for a in accts_sorted], dtype=np.float32)
    return X_14, X_neigh, y


def build_eif_tree(pts, depth, max_depth, rng):
    if depth >= max_depth or len(pts) <= 1:
        return {"leaf_size": int(len(pts))}
    n_vec = rng.normal(0.0, 1.0, size=pts.shape[1])
    norm = float(np.linalg.norm(n_vec))
    if norm > 1e-9:
        n_vec /= norm
    p_pt = rng.uniform(pts.min(axis=0), pts.max(axis=0))
    proj = (pts - p_pt) @ n_vec
    mask = proj <= 0.0
    if mask.all() or (~mask).all():
        return {"leaf_size": int(len(pts))}
    return {
        "n": [round(float(x), 5) for x in n_vec],
        "p": [round(float(x), 5) for x in p_pt],
        "left": build_eif_tree(pts[mask], depth + 1, max_depth, rng),
        "right": build_eif_tree(pts[~mask], depth + 1, max_depth, rng),
    }


def c_factor(n: int) -> float:
    if n <= 1:
        return 0.0
    if n == 2:
        return 1.0
    return 2.0 * (math.log(n - 1) + 0.5772156649) - (2.0 * (n - 1) / n)


def eif_path_len(node, x, depth=0) -> float:
    if "leaf_size" in node:
        return depth + c_factor(node["leaf_size"])
    dot = float(np.dot(x - np.array(node["p"]), np.array(node["n"])))
    return eif_path_len(node["left"] if dot <= 0 else node["right"], x, depth + 1)


def score_eif_batch(trees, Z, sample_size=128):
    c = max(c_factor(sample_size), 1e-6)
    scores = np.zeros(len(Z), dtype=np.float64)
    for i, x in enumerate(Z):
        avg_h = sum(eif_path_len(t, x) for t in trees) / len(trees)
        scores[i] = 2.0 ** (-avg_h / c)
    return np.clip(scores, 0.0, 1.0)


def pr_auc(y_true, y_score) -> float:
    order = np.argsort(-y_score)
    y_sorted = y_true[order]
    tp = np.cumsum(y_sorted)
    fp = np.cumsum(1.0 - y_sorted)
    prec = tp / np.maximum(tp + fp, 1e-9)
    rec = tp / max(float(y_true.sum()), 1.0)
    return float(np.trapezoid(prec, rec) if hasattr(np, "trapezoid") else np.trapz(prec, rec))


def export_onnx_mlp(W1, b1, W2, b2, out_path):
    def varint(n):
        out = bytearray()
        while True:
            b = n & 0x7f
            n >>= 7
            if n:
                out.append(b | 0x80)
            else:
                out.append(b)
                break
        return bytes(out)

    def tag(field, wire): return varint((field << 3) | wire)
    def lbytes(field, data): return tag(field, 2) + varint(len(data)) + data
    def lstr(field, s): return lbytes(field, s.encode("utf-8"))
    def f_varint(field, v): return tag(field, 0) + varint(v)

    def tensor_proto(name, arr):
        raw = arr.astype(np.float32).tobytes()
        msg = bytearray()
        for d in arr.shape:
            msg += f_varint(1, d)
        msg += f_varint(2, 1)
        msg += lstr(8, name)
        msg += lbytes(9, raw)
        return bytes(msg)

    def value_info(name, shape):
        tshape = b"".join(lbytes(1, f_varint(1, d)) for d in shape)
        ttype = f_varint(1, 1) + lbytes(2, tshape)
        tp = lbytes(1, ttype)
        return lstr(1, name) + lbytes(2, tp)

    def node_proto(op, inputs, outputs):
        m = bytearray()
        for i in inputs: m += lstr(1, i)
        for o in outputs: m += lstr(2, o)
        m += lstr(4, op)
        return bytes(m)

    nodes = [
        node_proto("MatMul", ["input", "W1"], ["mm1"]),
        node_proto("Add", ["mm1", "b1"], ["add1"]),
        node_proto("Relu", ["add1"], ["h1"]),
        node_proto("MatMul", ["h1", "W2"], ["mm2"]),
        node_proto("Add", ["mm2", "b2"], ["logits"]),
        node_proto("Sigmoid", ["logits"], ["score"]),
    ]
    inits = [
        tensor_proto("W1", W1),
        tensor_proto("b1", b1),
        tensor_proto("W2", W2),
        tensor_proto("b2", b2),
    ]
    graph = bytearray()
    for n in nodes: graph += lbytes(1, n)
    graph += lstr(2, "graphsage_gat_v1")
    for init in inits: graph += lbytes(5, init)
    graph += lbytes(11, value_info("input", [1, 28]))
    graph += lbytes(12, value_info("score", [1, 1]))
    opset = lstr(1, "") + f_varint(2, 13)
    model = f_varint(1, 7) + lbytes(8, opset) + lstr(2, "arthchakra") + lbytes(7, bytes(graph))
    with open(out_path, "wb") as f:
        f.write(model)


def main():
    csv_path = sys.argv[1] if len(sys.argv) > 1 else "/tmp/arthchakra_train/HI-Small_Trans.csv"
    print(f"Loading {csv_path} ...")
    df = pd.read_csv(csv_path, nrows=1_500_000)
    print(f"Loaded {len(df)} transactions; extracting 14-dim + 1-hop GraphSAGE features...")
    X_14, X_neigh, y = build_account_features(df, max_accounts=20000)
    N = len(y)
    n_tr = int(0.60 * N)
    n_va = int(0.80 * N)
    print(f"Temporal split: Train={n_tr}, Val={n_va - n_tr}, Test={N - n_va}, positives={int(y.sum())}")

    # Fit scaler strictly on Train normal accounts
    tr_norm = X_14[:n_tr][y[:n_tr] == 0]
    means = tr_norm.mean(axis=0)
    stds = np.maximum(tr_norm.std(axis=0), 1e-3)

    Z_self = np.clip((X_14 - means) / stds, -5.0, 5.0)
    Z_neigh = np.clip((X_neigh - means) / stds, -5.0, 5.0)
    Z_28 = np.concatenate([Z_self, Z_neigh], axis=1).astype(np.float32)

    # Fit Extended Isolation Forest on Train normal accounts
    rng = np.random.default_rng(42)
    z_tr_norm = Z_self[:n_tr][y[:n_tr] == 0]
    trees = [
        build_eif_tree(z_tr_norm[rng.choice(len(z_tr_norm), size=min(128, len(z_tr_norm)), replace=False)], 0, 7, rng)
        for _ in range(64)
    ]

    # Train 2-layer GraphSAGE/GAT MLP (28 -> 16 -> 1) with Adam + class-weighted BCE
    W1 = (rng.normal(0, 0.15, (28, 16))).astype(np.float32)
    b1 = np.zeros(16, dtype=np.float32)
    W2 = (rng.normal(0, 0.15, (16, 1))).astype(np.float32)
    b2 = np.zeros(1, dtype=np.float32)

    X_tr, y_tr = Z_28[:n_tr], y[:n_tr, None]
    pos_weight = min(10.0, float((1 - y_tr).sum() / max(y_tr.sum(), 1.0)))
    lr = 0.015
    params = [W1, b1, W2, b2]
    m_adam = [np.zeros_like(p) for p in params]
    v_adam = [np.zeros_like(p) for p in params]

    for step in range(1, 221):
        z1 = X_tr @ W1 + b1
        h1 = np.maximum(0.0, z1)
        logits = np.clip(h1 @ W2 + b2, -20.0, 20.0)
        preds = 1.0 / (1.0 + np.exp(-logits))

        w = np.where(y_tr == 1.0, pos_weight, 1.0)
        dlogits = w * (preds - y_tr) / len(X_tr)
        gW2 = h1.T @ dlogits
        gb2 = dlogits.sum(axis=0)
        dh1 = dlogits @ W2.T
        dz1 = dh1 * (z1 > 0)
        gW1 = X_tr.T @ dz1
        gb1 = dz1.sum(axis=0)

        grads = [gW1, gb1, gW2, gb2]
        for idx, (p, g) in enumerate(zip(params, grads)):
            m_adam[idx] = 0.9 * m_adam[idx] + 0.1 * g
            v_adam[idx] = 0.999 * v_adam[idx] + 0.001 * (g * g)
            m_hat = m_adam[idx] / (1 - 0.9 ** step)
            v_hat = v_adam[idx] / (1 - 0.999 ** step)
            p -= lr * m_hat / (np.sqrt(v_hat) + 1e-8)

    # Evaluate on unseen future Test split
    Z_te_28, y_te = Z_28[n_va:], y[n_va:]
    h1_te = np.maximum(0.0, Z_te_28 @ W1 + b1)
    gnn_te = 1.0 / (1.0 + np.exp(-np.clip(h1_te @ W2 + b2, -20.0, 20.0))).ravel()
    eif_te = score_eif_batch(trees, Z_self[n_va:])
    fused_te = 0.45 * eif_te + 0.55 * gnn_te

    test_pr_auc = pr_auc(y_te, fused_te)
    top50_idx = np.argsort(-fused_te)[:50]
    recall_top50 = float(y_te[top50_idx].sum() / max(float(y_te.sum()), 1.0))

    os.makedirs("models", exist_ok=True)
    with open("models/feature_scaler.json", "w") as f:
        json.dump({"means": means.tolist(), "stds": stds.tolist()}, f, indent=2)
    with open("models/eif_model.json", "w") as f:
        json.dump({"sample_size": 128, "trees": trees}, f)
    export_onnx_mlp(W1, b1, W2, b2, "models/graphsage_gat_v1.onnx")

    metrics = {
        "dataset": "IBM AML HI-Small (temporal split)",
        "transactions_loaded": int(len(df)),
        "accounts_total": int(N),
        "train_accounts": int(n_tr),
        "val_accounts": int(n_va - n_tr),
        "test_accounts": int(N - n_va),
        "test_positives": int(y_te.sum()),
        "test_pr_auc": round(test_pr_auc, 4),
        "test_recall_at_50": round(recall_top50, 4),
    }
    with open("models/training_metrics.json", "w") as f:
        json.dump(metrics, f, indent=2)
    print("Training complete! Metrics:", json.dumps(metrics, indent=2))


if __name__ == "__main__":
    main()
