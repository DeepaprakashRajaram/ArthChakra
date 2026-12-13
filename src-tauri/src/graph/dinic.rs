use std::collections::VecDeque;

#[derive(Clone, Debug)]
struct Edge {
    to: usize,
    rev: usize,
    cap: i64,
    orig_cap: i64,
}

pub struct Dinic {
    adj: Vec<Vec<Edge>>,
    level: Vec<i32>,
    ptr: Vec<usize>,
}

impl Dinic {
    pub fn new(n: usize) -> Self {
        Self {
            adj: vec![Vec::new(); n],
            level: vec![-1; n],
            ptr: vec![0; n],
        }
    }

    /// Adds a directed edge `from -> to` with capacity `cap` and returns `(from, edge_idx)`.
    pub fn add_edge(&mut self, from: usize, to: usize, cap: i64) -> (usize, usize) {
        let fwd_idx = self.adj[from].len();
        let rev_idx = self.adj[to].len();
        self.adj[from].push(Edge {
            to,
            rev: rev_idx,
            cap,
            orig_cap: cap,
        });
        self.adj[to].push(Edge {
            to: from,
            rev: fwd_idx,
            cap: 0,
            orig_cap: 0,
        });
        (from, fwd_idx)
    }

    pub fn edge_flow(&self, handle: (usize, usize)) -> i64 {
        let e = &self.adj[handle.0][handle.1];
        (e.orig_cap - e.cap).max(0)
    }

    fn bfs(&mut self, s: usize, t: usize) -> bool {
        self.level.fill(-1);
        self.level[s] = 0;
        let mut q = VecDeque::new();
        q.push_back(s);
        while let Some(u) = q.pop_front() {
            for e in &self.adj[u] {
                if e.cap > 0 && self.level[e.to] < 0 {
                    self.level[e.to] = self.level[u] + 1;
                    if e.to == t {
                        return true;
                    }
                    q.push_back(e.to);
                }
            }
        }
        self.level[t] >= 0
    }

    fn dfs(&mut self, u: usize, t: usize, pushed: i64) -> i64 {
        if pushed == 0 || u == t {
            return pushed;
        }
        while self.ptr[u] < self.adj[u].len() {
            let idx = self.ptr[u];
            let to = self.adj[u][idx].to;
            let cap = self.adj[u][idx].cap;
            if cap > 0 && self.level[to] == self.level[u] + 1 {
                let tr = self.dfs(to, t, pushed.min(cap));
                if tr > 0 {
                    let rev = self.adj[u][idx].rev;
                    self.adj[u][idx].cap -= tr;
                    self.adj[to][rev].cap += tr;
                    return tr;
                }
            }
            self.ptr[u] += 1;
        }
        0
    }

    pub fn max_flow(&mut self, s: usize, t: usize) -> i64 {
        let mut flow = 0i64;
        while self.bfs(s, t) {
            self.ptr.fill(0);
            loop {
                let pushed = self.dfs(s, t, i64::MAX / 4);
                if pushed == 0 {
                    break;
                }
                flow = flow.saturating_add(pushed);
            }
        }
        flow
    }
}
