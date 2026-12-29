use crate::prepare::Prepared;
use crate::{
    geometry::{CollisionCache, Pose, Relation},
    model::*,
};
use anyhow::{ensure, Result};
pub(super) struct Network {
    pub(super) edges: Vec<(usize, usize, i64)>,
    pub(super) nested: Vec<(usize, usize)>,
}

pub(super) fn graph(p: &Prepared, cache: &mut CollisionCache, a: &[Assignment]) -> Result<Network> {
    let n = p.blocks.len();
    ensure!(n == a.len(), "missing blocks");
    let mut net = Network {
        edges: vec![],
        nested: vec![],
    };
    let mut groups = vec![vec![]; p.bays.len()];
    for (i, x) in a.iter().enumerate() {
        let b = &p.blocks[i];
        ensure!(
            x.bay < p.bays.len() && x.orientation < b.shape.len(),
            "bad index for block {i}"
        );
        ensure!(
            x.entry >= b.release_time && x.exit - x.entry >= b.processing_time,
            "bad interval for block {i}"
        );
        let g = p.shapes.id(i, x.orientation);
        let [l, t, r, d] = p.shapes.items[g].bbox;
        let (xs, ys) = (x.x as f64, x.y as f64);
        ensure!(
            l + xs >= -1e-8
                && t + ys >= -1e-8
                && r + xs <= p.bays[x.bay].width as f64 + 1e-8
                && d + ys <= p.bays[x.bay].height as f64 + 1e-8,
            "outside bay: block {i}"
        );
        net.edges.push((i, i + n, b.processing_time));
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
                let kind =
                    cache.relation(&p.shapes, Pose::new(g, x.x, x.y), Pose::new(h, y.x, y.y));
                if kind == Relation::Free {
                    continue;
                }
                if x.exit <= y.entry {
                    net.edges.push((i + n, j, 0));
                } else if y.exit <= x.entry {
                    net.edges.push((j + n, i, 0));
                } else {
                    let (u, o) = if kind == Relation::SecondBelow {
                        (j, i)
                    } else {
                        (i, j)
                    };
                    ensure!(
                        kind != Relation::Exclusive
                            && a[u].entry <= a[o].entry
                            && a[o].exit <= a[u].exit,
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
