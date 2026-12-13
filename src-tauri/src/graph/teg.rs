use std::collections::{BTreeSet, HashMap, HashSet};
use crate::graph::dinic::Dinic;
use crate::graph::EdgeFlowAttribution;
use crate::models::UtrLinkageEdge;

const INF_CAP: i64 = i64::MAX / 8;

pub fn solve_teg_max_flow(
    edges: &[UtrLinkageEdge],
    source_accounts: &[String],
    target_accounts: &[String],
) -> (i64, Vec<EdgeFlowAttribution>) {
    if source_accounts.is_empty() || target_accounts.is_empty() || edges.is_empty() {
        return (0, Vec::new());
    }

    let mut epochs_by_acct: HashMap<String, BTreeSet<i64>> = HashMap::new();
    for e in edges {
        epochs_by_acct
            .entry(e.source_account_id.clone())
            .or_default()
            .insert(e.effective_ts_min_us);
        epochs_by_acct
            .entry(e.target_account_id.clone())
            .or_default()
            .insert(e.effective_ts_min_us);
        if e.effective_ts_max_us > e.effective_ts_min_us {
            epochs_by_acct
                .entry(e.source_account_id.clone())
                .or_default()
                .insert(e.effective_ts_max_us);
        }
    }

    // Assign node IDs: 0 = super-source, 1 = super-sink, 2.. = (acct, epoch)
    let mut node_map: HashMap<(String, i64), usize> = HashMap::new();
    let mut next_id = 2usize;
    for (acct, epochs) in &epochs_by_acct {
        for &t in epochs {
            node_map.insert((acct.clone(), t), next_id);
            next_id += 1;
        }
    }

    let mut dinic = Dinic::new(next_id);
    let super_s = 0usize;
    let super_t = 1usize;

    // Temporal holdover arcs (u, tau_j) -> (u, tau_{j+1})
    for (acct, epochs) in &epochs_by_acct {
        let sorted: Vec<i64> = epochs.iter().copied().collect();
        for w in sorted.windows(2) {
            let u = node_map[&(acct.clone(), w[0])];
            let v = node_map[&(acct.clone(), w[1])];
            dinic.add_edge(u, v, INF_CAP);
        }
    }

    let src_set: HashSet<&str> = source_accounts.iter().map(String::as_str).collect();
    let tgt_set: HashSet<&str> = target_accounts.iter().map(String::as_str).collect();

    for acct in &src_set {
        if let Some(epochs) = epochs_by_acct.get(*acct) {
            if let Some(&first_t) = epochs.iter().next() {
                let n = node_map[&((*acct).to_string(), first_t)];
                dinic.add_edge(super_s, n, INF_CAP);
            }
        }
    }
    for acct in &tgt_set {
        if let Some(epochs) = epochs_by_acct.get(*acct) {
            if let Some(&last_t) = epochs.iter().next_back() {
                let n = node_map[&((*acct).to_string(), last_t)];
                dinic.add_edge(n, super_t, INF_CAP);
            }
        }
    }

    // Transfer arcs
    let mut handles = Vec::with_capacity(edges.len());
    for e in edges {
        let src_t = e.effective_ts_max_us.max(e.effective_ts_min_us);
        let dst_t = e.effective_ts_min_us;
        if let (Some(&u), Some(&v)) = (
            node_map.get(&(e.source_account_id.clone(), src_t)),
            node_map.get(&(e.target_account_id.clone(), dst_t)),
        ) {
            let h = dinic.add_edge(u, v, e.transfer_amount_paise);
            handles.push((e, h));
        }
    }

    let total_flow = dinic.max_flow(super_s, super_t);

    let attributions = handles
        .into_iter()
        .map(|(e, h)| EdgeFlowAttribution {
            edge_id: e.edge_id.clone(),
            source_account_id: e.source_account_id.clone(),
            target_account_id: e.target_account_id.clone(),
            attributed_paise: dinic.edge_flow(h),
            effective_ts_min_us: e.effective_ts_min_us,
            ambiguous_same_day: e.effective_ts_max_us > e.effective_ts_min_us,
        })
        .collect();

    (total_flow, attributions)
}
