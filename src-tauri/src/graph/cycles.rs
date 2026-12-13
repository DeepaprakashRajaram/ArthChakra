use std::collections::{HashMap, HashSet};
use crate::graph::{ChronoCycle, RejectedDecoy};
use crate::models::UtrLinkageEdge;

const MAX_CYCLES_PER_PASS: usize = 2_000;
const MAX_DFS_VISITS: usize = 200_000;

fn canonical_edge_key(edge_ids: &[String]) -> Vec<String> {
    if edge_ids.is_empty() {
        return Vec::new();
    }
    let min_pos = edge_ids
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.cmp(b.1))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let mut rotated = Vec::with_capacity(edge_ids.len());
    rotated.extend_from_slice(&edge_ids[min_pos..]);
    rotated.extend_from_slice(&edge_ids[..min_pos]);
    rotated
}

pub fn detect_temporal_cycles_and_decoys(
    edges: &[UtrLinkageEdge],
    max_hops: usize,
    min_window_ts_us: Option<i64>,
) -> (Vec<ChronoCycle>, Vec<RejectedDecoy>) {
    let mut out_adj: HashMap<&str, Vec<&UtrLinkageEdge>> = HashMap::new();
    for e in edges {
        out_adj.entry(e.source_account_id.as_str()).or_default().push(e);
    }
    for list in out_adj.values_mut() {
        list.sort_by_key(|e| (e.effective_ts_min_us, e.edge_id.as_str()));
    }

    let mut chrono_cycles = Vec::new();
    let mut chrono_keys: HashSet<Vec<String>> = HashSet::new();
    let mut visits = 0usize;

    for seed in edges {
        if chrono_cycles.len() >= MAX_CYCLES_PER_PASS || visits >= MAX_DFS_VISITS {
            break;
        }
        if let Some(min_ts) = min_window_ts_us {
            if seed.effective_ts_max_us < min_ts {
                continue;
            }
        }
        let start_node = seed.source_account_id.as_str();
        let mut path_nodes = vec![start_node.to_string(), seed.target_account_id.clone()];
        let mut path_edges = vec![seed];
        let mut visited: HashSet<&str> = HashSet::new();
        visited.insert(start_node);
        visited.insert(seed.target_account_id.as_str());

        dfs_chrono(
            start_node,
            seed.target_account_id.as_str(),
            seed.effective_ts_min_us,
            max_hops,
            &out_adj,
            &mut visited,
            &mut path_nodes,
            &mut path_edges,
            &mut chrono_keys,
            &mut chrono_cycles,
            &mut visits,
        );
    }

    // Static DFS to surface rejected t_out < t_in decoys
    let mut static_keys: HashSet<Vec<String>> = HashSet::new();
    let mut rejected_decoys = Vec::new();
    let mut static_visits = 0usize;

    for seed in edges {
        if rejected_decoys.len() >= MAX_CYCLES_PER_PASS || static_visits >= MAX_DFS_VISITS {
            break;
        }
        let start_node = seed.source_account_id.as_str();
        let mut path_nodes = vec![start_node.to_string(), seed.target_account_id.clone()];
        let mut path_edges = vec![seed];
        let mut visited: HashSet<&str> = HashSet::new();
        visited.insert(start_node);
        visited.insert(seed.target_account_id.as_str());

        dfs_static(
            start_node,
            seed.target_account_id.as_str(),
            max_hops,
            &out_adj,
            &mut visited,
            &mut path_nodes,
            &mut path_edges,
            &chrono_keys,
            &mut static_keys,
            &mut rejected_decoys,
            &mut static_visits,
        );
    }

    (chrono_cycles, rejected_decoys)
}

#[allow(clippy::too_many_arguments)]
fn dfs_chrono<'a>(
    start_node: &'a str,
    curr_node: &'a str,
    last_ts_min: i64,
    max_hops: usize,
    out_adj: &HashMap<&'a str, Vec<&'a UtrLinkageEdge>>,
    visited: &mut HashSet<&'a str>,
    path_nodes: &mut Vec<String>,
    path_edges: &mut Vec<&'a UtrLinkageEdge>,
    seen_keys: &mut HashSet<Vec<String>>,
    out: &mut Vec<ChronoCycle>,
    visits: &mut usize,
) {
    *visits += 1;
    if path_edges.len() >= max_hops || out.len() >= MAX_CYCLES_PER_PASS || *visits >= MAX_DFS_VISITS {
        return;
    }
    let Some(next_edges) = out_adj.get(curr_node) else {
        return;
    };
    for &e in next_edges {
        if e.effective_ts_max_us < last_ts_min {
            continue;
        }
        let nxt = e.target_account_id.as_str();
        if nxt == start_node && path_edges.len() + 1 >= 2 {
            let mut eids: Vec<String> = path_edges.iter().map(|x| x.edge_id.clone()).collect();
            eids.push(e.edge_id.clone());
            let key = canonical_edge_key(&eids);
            if seen_keys.insert(key) {
                let mut nodes = path_nodes.clone();
                nodes.push(start_node.to_string());
                let bottleneck = path_edges
                    .iter()
                    .map(|x| x.transfer_amount_paise)
                    .chain(std::iter::once(e.transfer_amount_paise))
                    .min()
                    .unwrap_or(0);
                let dur_sec = (e.effective_ts_min_us - path_edges[0].effective_ts_min_us).max(0) / 1_000_000;
                out.push(ChronoCycle {
                    cycle_id: format!("CHRONO_CYCLE_{}", out.len() + 1),
                    node_sequence: nodes,
                    edge_ids: eids,
                    bottleneck_paise: bottleneck,
                    duration_seconds: dur_sec,
                });
            }
        } else if !visited.contains(nxt) {
            visited.insert(nxt);
            path_nodes.push(nxt.to_string());
            path_edges.push(e);
            dfs_chrono(
                start_node,
                nxt,
                e.effective_ts_min_us.max(last_ts_min),
                max_hops,
                out_adj,
                visited,
                path_nodes,
                path_edges,
                seen_keys,
                out,
                visits,
            );
            path_edges.pop();
            path_nodes.pop();
            visited.remove(nxt);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dfs_static<'a>(
    start_node: &'a str,
    curr_node: &'a str,
    max_hops: usize,
    out_adj: &HashMap<&'a str, Vec<&'a UtrLinkageEdge>>,
    visited: &mut HashSet<&'a str>,
    path_nodes: &mut Vec<String>,
    path_edges: &mut Vec<&'a UtrLinkageEdge>,
    chrono_keys: &HashSet<Vec<String>>,
    seen_static: &mut HashSet<Vec<String>>,
    out: &mut Vec<RejectedDecoy>,
    visits: &mut usize,
) {
    *visits += 1;
    if path_edges.len() >= max_hops || out.len() >= MAX_CYCLES_PER_PASS || *visits >= MAX_DFS_VISITS {
        return;
    }
    let Some(next_edges) = out_adj.get(curr_node) else {
        return;
    };
    for &e in next_edges {
        let nxt = e.target_account_id.as_str();
        if nxt == start_node && path_edges.len() + 1 >= 2 {
            let mut full_edges: Vec<&UtrLinkageEdge> = path_edges.clone();
            full_edges.push(e);
            let eids: Vec<String> = full_edges.iter().map(|x| x.edge_id.clone()).collect();
            let key = canonical_edge_key(&eids);
            if !chrono_keys.contains(&key) && seen_static.insert(key) {
                // Find the earliest chronological violation in this static loop
                let mut reason = "Non-chronological cycle rejected".to_string();
                for w in full_edges.windows(2) {
                    if w[1].effective_ts_max_us < w[0].effective_ts_min_us {
                        reason = format!(
                            "t_out ({} < t_in {}) at edge {} -> {}; prior transfer cannot launder subsequent proceeds.",
                            w[1].effective_ts_max_us, w[0].effective_ts_min_us, w[1].edge_id, w[0].edge_id
                        );
                        break;
                    }
                }
                let mut nodes = path_nodes.clone();
                nodes.push(start_node.to_string());
                out.push(RejectedDecoy {
                    decoy_id: format!("DECOY_CYCLE_{}", out.len() + 1),
                    node_sequence: nodes,
                    edge_ids: eids,
                    reason,
                });
            }
        } else if !visited.contains(nxt) {
            visited.insert(nxt);
            path_nodes.push(nxt.to_string());
            path_edges.push(e);
            dfs_static(
                start_node,
                nxt,
                max_hops,
                out_adj,
                visited,
                path_nodes,
                path_edges,
                chrono_keys,
                seen_static,
                out,
                visits,
            );
            path_edges.pop();
            path_nodes.pop();
            visited.remove(nxt);
        }
    }
}
