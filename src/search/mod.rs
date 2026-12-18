pub mod alap;
pub mod bay_move_chain;
pub mod lns;
pub mod lr_feedback;
pub mod multi_start;
mod qd;
pub mod repair;
use crate::{model::*, worker::*};

fn ranked_moves(p: &Prepared, a: &[Assignment], seed: u64) -> Vec<(usize, usize)> {
    let mut cur = a.to_vec();
    let mut options = vec![];
    for (i, x) in a.iter().enumerate() {
        for &j in &p.fits[i] {
            if x.bay == j {
                continue;
            }
            cur[i].bay = j;
            let gain = p.meta[i].prefs[j] - p.meta[i].prefs[x.bay];
            let tie = (i * 37 + j * 17 + (seed as usize % a.len()) * 13) % a.len();
            options.push((p.score(&cur).objective, -gain, tie, i, j));
        }
        cur[i] = *x;
    }
    options.sort_by(|a, b| a.partial_cmp(b).unwrap());
    options.into_iter().map(|t| (t.3, t.4)).collect()
}

fn neighbors(p: &Prepared, a: &[Assignment], moves: &[(usize, usize)], limit: usize) -> Vec<usize> {
    let mut members = moves.iter().map(|v| v.0).collect::<Vec<_>>();
    let mut rows = vec![];
    for &(id, bay) in moves {
        let b = &p.meta[id];
        for (i, x) in a.iter().enumerate() {
            if x.bay != bay || members.contains(&i) {
                continue;
            }
            let overlap = b.d.min(x.exit) - b.r.max(x.entry);
            if overlap > 0 {
                rows.push((-overlap, i));
            }
        }
    }
    rows.sort_unstable();
    for (_, i) in rows {
        if members.len() >= limit {
            break;
        }
        if !members.contains(&i) {
            members.push(i)
        }
    }
    members
}

pub fn reinsertion_sweep(w: &mut Worker, l: Limit) {
    let mut ids: Vec<_> = (0..w.p.blocks.len()).collect();
    ids.sort_by_key(|&i| std::cmp::Reverse(w.best.layout[i].exit - w.p.meta[i].d));
    for i in ids {
        if !w.available(l) {
            break;
        }
        let a = w.best.layout.clone();
        if a[i].exit <= w.p.meta[i].d && w.p.blocks[i].penalty(a[i].bay) == 0. {
            continue;
        }
        if let Some(next) = w.reinsert(l, &[i], &a, &[]) {
            w.offer(&next, "reinsertion_sweep");
        }
    }
    w.progress("reinsertion_sweep")
}
