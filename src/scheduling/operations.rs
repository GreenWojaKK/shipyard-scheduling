use super::precedence::Network;
use crate::model::*;
use anyhow::{ensure, Result};
use std::collections::{BTreeMap, BTreeSet};
pub(super) fn operations(a: &[Assignment], net: &Network) -> Result<Operations> {
    // Day, false = exit first, bay. Lower block enters first and leaves last.
    let mut groups = BTreeMap::<_, Vec<usize>>::new();
    let n = a.len();
    let mut adj = vec![vec![]; 2 * n];
    let mut degree = vec![0; 2 * n];
    for (i, x) in a.iter().enumerate() {
        groups.entry((x.entry, true, x.bay)).or_default().push(i);
        groups
            .entry((x.exit, false, x.bay))
            .or_default()
            .push(i + n);
    }
    for &(u, o) in &net.nested {
        if a[u].entry == a[o].entry {
            adj[u].push(o);
            degree[o] += 1;
        }
        if a[u].exit == a[o].exit {
            adj[o + n].push(u + n);
            degree[u + n] += 1;
        }
    }
    let mut ops = Operations::new();
    for ((day, entry, bay_id), nodes) in groups {
        let mut ready: BTreeSet<_> = nodes.iter().copied().filter(|&i| degree[i] == 0).collect();
        let day_ops = ops.entry(day).or_default();
        let before = day_ops.len();
        while let Some(i) = ready.pop_first() {
            let block_id = i % n;
            let x = a[block_id];
            day_ops.push(if entry {
                Operation::Entry {
                    block_id,
                    bay_id,
                    x: x.x,
                    y: x.y,
                    orient_idx: x.orientation,
                }
            } else {
                Operation::Exit { block_id, bay_id }
            });
            for &j in &adj[i] {
                degree[j] -= 1;
                if degree[j] == 0 {
                    ready.insert(j);
                }
            }
        }
        ensure!(
            day_ops.len() == before + nodes.len(),
            "cyclic crane ordering on day {day}"
        );
    }
    Ok(ops)
}
