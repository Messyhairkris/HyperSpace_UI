//! HyperSpace's recalculation order: run formulas after the formulas they read.
//!
//! Crew module `recalc` (wave 1, 2026-12-13): contract, reference and hidden tests by Gordon,
//! written by Hoss from the contract alone (third attempt), tested by Kimi (`tests/recalc.rs`).
//! The mutation run's five survivors were all equivalent (a dead `<` on input order, a loop bound
//! that ends either way, a cycle member that `affected` never returns). Landed with the shared
//! preparation of `order` and `affected`, written twice by the author, folded into [`Graph`];
//! re-judged against the hidden tests after the change.

use std::collections::{BTreeSet, HashMap, HashSet};

/// Every formula that cannot be ordered: on a cycle, or reading (directly or not)
/// one on a cycle. `names` is every such formula, as first written, in input order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    pub names: Vec<String>,
}

/// The order to run the formulas in, or the cycle that prevents one.
pub fn order(formulas: &[(String, Vec<String>)]) -> Result<Vec<String>, Cycle> {
    let g = Graph::new(formulas);
    let (sorted, placed) = g.sort();
    if sorted.len() == g.nodes.len() {
        Ok(sorted.iter().map(|&i| g.nodes[i].name.clone()).collect())
    } else {
        let names = g.nodes.iter().zip(&placed).filter(|(_, p)| !**p).map(|(f, _)| f.name.clone()).collect();
        Err(Cycle { names })
    }
}

/// The formulas that must rerun when the names in `changed` change, in `order`'s order.
pub fn affected(formulas: &[(String, Vec<String>)], changed: &[String]) -> Vec<String> {
    let g = Graph::new(formulas);
    let (sorted, _) = g.sort();
    let mut dirty: HashSet<String> = changed.iter().map(|s| s.to_lowercase()).collect();
    let mut out = Vec::new();
    // In sorted order every formula a formula reads comes first, so one pass reaches them all.
    // Formulas on or behind a cycle are never sorted, so never returned.
    for &i in &sorted {
        let f = &g.nodes[i];
        if f.refs.iter().any(|r| dirty.contains(r)) {
            dirty.insert(f.key.clone());
            out.push(f.name.clone());
        }
    }
    out
}

/// One formula that survived A2 (the first of a duplicated name), in input order.
struct Node {
    name: String,
    /// `name` lower-cased.
    key: String,
    /// Its references lower-cased, without repeats (A3).
    refs: Vec<String>,
    /// Indices of the surviving formulas it reads.
    deps: Vec<usize>,
}

struct Graph {
    nodes: Vec<Node>,
}

impl Graph {
    fn new(formulas: &[(String, Vec<String>)]) -> Self {
        let mut seen = HashSet::new();
        let mut nodes = Vec::new();
        for (name, refs) in formulas {
            let key = name.to_lowercase();
            if !seen.insert(key.clone()) {
                continue;
            }
            let mut seen_refs = HashSet::new();
            let refs = refs.iter().map(|r| r.to_lowercase()).filter(|r| seen_refs.insert(r.clone())).collect();
            nodes.push(Node { name: name.clone(), key, refs, deps: Vec::new() });
        }
        let index: HashMap<String, usize> = nodes.iter().enumerate().map(|(i, n)| (n.key.clone(), i)).collect();
        for n in &mut nodes {
            n.deps = n.refs.iter().filter_map(|r| index.get(r).copied()).collect();
        }
        Self { nodes }
    }

    /// Kahn's sort, always taking the earliest ready formula in input order (A5). Returns the
    /// sorted indices and, per formula, whether it was placed (unplaced: on or behind a cycle).
    fn sort(&self) -> (Vec<usize>, Vec<bool>) {
        let n = self.nodes.len();
        let mut waiting: Vec<usize> = self.nodes.iter().map(|f| f.deps.len()).collect();
        let mut readers: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, f) in self.nodes.iter().enumerate() {
            for &d in &f.deps {
                readers[d].push(i);
            }
        }
        let mut ready: BTreeSet<usize> = (0..n).filter(|&i| waiting[i] == 0).collect();
        let mut sorted = Vec::with_capacity(n);
        let mut placed = vec![false; n];
        while let Some(i) = ready.pop_first() {
            sorted.push(i);
            placed[i] = true;
            for &r in &readers[i] {
                waiting[r] -= 1;
                if waiting[r] == 0 {
                    ready.insert(r);
                }
            }
        }
        (sorted, placed)
    }
}
