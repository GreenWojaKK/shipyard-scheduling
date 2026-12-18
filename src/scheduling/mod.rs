//! Precedence constraints over two events per block. Edge (u,v,d) means t[v] >= t[u] + d.
use crate::{model::*, placement::engine::Engine};
use anyhow::{bail, ensure, Result};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq)]
pub enum Timing {
    Earliest,
    Latest,
    Keep,
}
struct Network {
    edges: Vec<(usize, usize, i64)>,
    nested: Vec<(usize, usize)>,
}
fn graph(p: &Prepared, e: &mut Engine, a: &[Assignment]) -> Result<Network> {
    let n = p.blocks.len();
    ensure!(n == a.len(), "missing blocks");
    let mut net = Network {
        edges: vec![],
        nested: vec![],
    };
    let mut groups = vec![vec![]; p.bays.len()];
    for (i, x) in a.iter().enumerate() {
        let b = &p.meta[i];
        ensure!(
            x.bay < p.bays.len() && x.orientation < b.n_orient,
            "bad index for block {i}"
        );
        ensure!(
            x.entry >= b.r && x.exit - x.entry >= b.p,
            "bad interval for block {i}"
        );
        let g = e.gidx[&(i as i32, x.orientation as i32)];
        let [l, t, r, d] = e.geos[g].bbox;
        let (xs, ys) = (x.x as f64, x.y as f64);
        ensure!(
            l + xs >= -1e-8
                && t + ys >= -1e-8
                && r + xs <= e.bay_w[x.bay] as f64 + 1e-8
                && d + ys <= e.bay_h[x.bay] as f64 + 1e-8,
            "outside bay: block {i}"
        );
        net.edges.push((i, i + n, b.p));
        groups[x.bay].push((i, g, l + xs, r + xs, t + ys, d + ys));
    }
    for mut group in groups {
        group.sort_by(|a, b| a.2.total_cmp(&b.2));
        for (k, &(i, g, _, right, top, bottom)) in group.iter().enumerate() {
            let x = a[i];
            for &(j, h, l, _, t, d) in &group[k + 1..] {
                if l >= right {
                    break;
                }
                if t >= bottom || d <= top {
                    continue;
                }
                let y = a[j];
                let (kind, under_j) = e.relation(g, x.x, x.y, h, y.x, y.y);
                if kind == 3 {
                    continue;
                }
                if x.exit <= y.entry {
                    net.edges.push((i + n, j, 0));
                } else if y.exit <= x.entry {
                    net.edges.push((j + n, i, 0));
                } else {
                    let (u, o) = if under_j { (j, i) } else { (i, j) };
                    ensure!(
                        kind != 0 && a[u].entry <= a[o].entry && a[o].exit <= a[u].exit,
                        "incompatible blocks {i} and {j}"
                    );
                    net.edges.extend([(u, o, 0), (o + n, u + n, 0)]);
                    net.nested.push((u, o));
                }
            }
        }
    }
    Ok(net)
}
fn times(p: &Prepared, net: &Network, a: &mut [Assignment], mode: Timing) -> Result<()> {
    if mode == Timing::Keep {
        return Ok(());
    }
    let n = a.len();
    let latest = mode == Timing::Latest;
    let mut t = vec![0; n * 2];
    for (i, b) in p.meta.iter().enumerate() {
        (t[i], t[i + n]) = if latest {
            (b.d - b.p, b.d)
        } else {
            (b.r, b.r + b.p)
        };
    }
    for _ in 0..=2 * n {
        let mut changed = false;
        for &(i, j, d) in &net.edges {
            if t[j] < t[i] + d {
                if latest {
                    t[i] = t[j] - d
                } else {
                    t[j] = t[i] + d
                }
                changed = true;
            }
        }
        if !changed {
            for (i, x) in a.iter_mut().enumerate() {
                ensure!(t[i] >= p.meta[i].r, "latest schedule violates release");
                x.entry = t[i];
                x.exit = t[i + n];
            }
            return Ok(());
        }
    }
    bail!("positive cycle in event graph")
}
fn operations(a: &[Assignment], net: &Network) -> Result<Operations> {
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

pub fn retime(
    p: &Prepared,
    e: &mut Engine,
    mut a: Layout,
    mode: Timing,
) -> Result<(Layout, Operations)> {
    let net = graph(p, e, &a)?;
    times(p, &net, &mut a, mode)?;
    let ops = operations(&a, &net)?;
    Ok((a, ops))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_blocks_enter_and_leave_in_reverse_order() {
        let a = vec![
            Assignment {
                entry: 2,
                exit: 8,
                ..Assignment::default()
            };
            2
        ];
        let net = Network {
            edges: vec![],
            nested: vec![(1, 0)],
        };
        let ops = operations(&a, &net).unwrap();
        assert!(matches!(ops[&2][0], Operation::Entry { block_id: 1, .. }));
        assert!(matches!(ops[&8][0], Operation::Exit { block_id: 0, .. }));
    }
    #[test]
    fn constrained_earliest_and_latest_schedules() -> Result<()> {
        let mut data: Instance =
            serde_json::from_str(include_str!("../../instances/train/prob_1.json"))?;
        data.blocks.truncate(2);
        for b in &mut data.blocks {
            b.release_time = 2;
            b.processing_time = 4;
            b.due_date = 12;
        }
        let p = crate::geometry::prepare::prepare(&data)?;
        let mut a = vec![Assignment::default(); 2];
        let mut net = Network {
            edges: vec![(0, 2, 4), (1, 3, 4), (2, 1, 0)],
            nested: vec![],
        };
        times(&p, &net, &mut a, Timing::Earliest)?;
        assert_eq!((a[0].entry, a[1].exit), (2, 10));
        times(&p, &net, &mut a, Timing::Latest)?;
        assert_eq!((a[0].entry, a[1].exit), (4, 12));
        net.edges.push((3, 0, 0));
        assert!(times(&p, &net, &mut a, Timing::Earliest).is_err());
        Ok(())
    }
}
