use std::collections::{HashMap, HashSet, VecDeque};
use crate::graph::EdgeFlowAttribution;
use crate::models::UtrLinkageEdge;

/// Simulates chronological `FIFO` (Clayton's Rule) or `PRO_RATA` co-mingled taint propagation
/// strictly in integer paise (`i64`/`i128`, zero floating-point arithmetic).
pub fn simulate_fifo_or_prorata(
    edges: &[UtrLinkageEdge],
    source_accounts: &[String],
    target_accounts: &[String],
    mode: &str,
) -> (i64, Vec<EdgeFlowAttribution>) {
    let mut sorted: Vec<&UtrLinkageEdge> = edges.iter().collect();
    sorted.sort_by_key(|e| (e.effective_ts_max_us, e.effective_ts_min_us, e.edge_id.as_str()));

    let src_set: HashSet<&str> = source_accounts.iter().map(String::as_str).collect();
    let tgt_set: HashSet<&str> = target_accounts.iter().map(String::as_str).collect();

    // Per-account FIFO queue of (is_tainted, amount_paise)
    let mut fifo_queues: HashMap<String, VecDeque<(bool, i64)>> = HashMap::new();
    // Per-account (tainted_paise, total_paise) for PRO_RATA
    let mut prorata_bal: HashMap<String, (i64, i64)> = HashMap::new();

    let mut total_reached_targets: i64 = 0;
    let mut attributions = Vec::with_capacity(sorted.len());

    for e in sorted {
        let src_is_seed = src_set.contains(e.source_account_id.as_str());
        let tainted_sent: i64 = if src_is_seed {
            e.transfer_amount_paise
        } else if mode == "FIFO" {
            let q = fifo_queues.entry(e.source_account_id.clone()).or_default();
            let mut rem = e.transfer_amount_paise;
            let mut tainted = 0i64;
            while rem > 0 {
                if let Some((is_t, amt)) = q.front_mut() {
                    let take = rem.min(*amt);
                    if *is_t {
                        tainted += take;
                    }
                    *amt -= take;
                    rem -= take;
                    if *amt == 0 {
                        q.pop_front();
                    }
                } else {
                    break;
                }
            }
            tainted
        } else {
            // PRO_RATA using exact i128 integer ratio
            let (t_bal, tot_bal) = prorata_bal
                .get(&e.source_account_id)
                .copied()
                .unwrap_or((0, 0));
            let tainted = if tot_bal > 0 && t_bal > 0 {
                let take_tot = e.transfer_amount_paise.min(tot_bal);
                ((t_bal as i128 * take_tot as i128) / tot_bal as i128) as i64
            } else {
                0
            };
            let entry = prorata_bal.entry(e.source_account_id.clone()).or_insert((0, 0));
            entry.0 = (entry.0 - tainted).max(0);
            entry.1 = (entry.1 - e.transfer_amount_paise).max(0);
            tainted
        };

        if mode == "FIFO" {
            let q = fifo_queues.entry(e.target_account_id.clone()).or_default();
            if tainted_sent > 0 {
                q.push_back((true, tainted_sent));
            }
            let clean = e.transfer_amount_paise - tainted_sent;
            if clean > 0 {
                q.push_back((false, clean));
            }
        } else {
            let entry = prorata_bal.entry(e.target_account_id.clone()).or_insert((0, 0));
            entry.0 += tainted_sent;
            entry.1 += e.transfer_amount_paise;
        }

        if tgt_set.contains(e.target_account_id.as_str()) {
            total_reached_targets += tainted_sent;
        }

        attributions.push(EdgeFlowAttribution {
            edge_id: e.edge_id.clone(),
            source_account_id: e.source_account_id.clone(),
            target_account_id: e.target_account_id.clone(),
            attributed_paise: tainted_sent,
            effective_ts_min_us: e.effective_ts_min_us,
            ambiguous_same_day: e.effective_ts_max_us > e.effective_ts_min_us,
        });
    }

    (total_reached_targets, attributions)
}
