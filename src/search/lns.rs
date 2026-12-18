use super::qd;
use crate::{model::*, worker::*};
use rand::{
    distributions::{Distribution, WeightedIndex},
    seq::SliceRandom,
    Rng,
};
use std::time::Instant;

fn remove(w: &mut Worker, a: &[Assignment], kind: usize) -> Vec<usize> {
    let weights: Vec<_> = a
        .iter()
        .enumerate()
        .map(|(i, x)| (x.exit - w.p.meta[i].d).max(0) as u64)
        .collect();
    let k = match kind {
        0 => w.rng.gen_range(4..=10),
        1 => w.rng.gen_range(14..=28),
        2 => 12,
        _ => w.rng.gen_range(5..=14),
    };
    let mut ids: Vec<_> = (0..a.len()).collect();
    if let Ok(dist) = WeightedIndex::new(weights) {
        let i = dist.sample(&mut w.rng);
        let b = a[i];
        if kind <= 1 {
            ids.retain(|&j| a[j].bay == b.bay && a[j].entry < b.exit && a[j].exit > b.entry);
            ids.sort_by_key(|&j| (j != i, (b.x - a[j].x).abs()));
            ids.truncate(k);
            return ids;
        }
        if kind == 2 {
            let mid = (b.entry + b.exit) / 2;
            ids.retain(|&j| a[j].bay == b.bay && a[j].entry <= mid && mid < a[j].exit);
            if ids.len() > 45 {
                ids.shuffle(&mut w.rng);
                ids.truncate(45);
            }
            return ids;
        }
    }
    ids.shuffle(&mut w.rng);
    ids.truncate(k);
    ids
}

pub fn run(w: &mut Worker, l: Limit, quality_diversity: bool) {
    let mut cur = w.best.clone();
    let mut archive = qd::Archive::new(&cur);
    let start = Instant::now();
    let total = l.remaining();
    let mut weights = [3., 1., 1., 1.];
    if quality_diversity {
        weights = [1.; 4];
        weights[w.trace.config.id % 4] = 6.;
    }
    let step0 = w.trace.steps;
    let mut iter = 0;
    let stage = if quality_diversity { "qd_lns" } else { "lns" };
    while w.available(l) {
        if quality_diversity && iter % 4 == 0 {
            cur = archive.select(&mut w.rng);
        }
        let op = if quality_diversity && iter < 4 {
            (iter + w.trace.config.id) % 4
        } else {
            WeightedIndex::new(weights).unwrap().sample(&mut w.rng)
        };
        let mut ids = remove(w, &cur.layout, op);
        ids.sort_by_key(|&i| {
            let b = &w.p.meta[i];
            (b.d, b.r, b.p)
        });
        iter += 1;
        let Some(next) = w.reinsert(l, &ids, &cur.layout, &[]) else {
            continue;
        };
        let delta = next.score.objective - cur.score.objective;
        let f = if l.until.is_some() {
            start.elapsed().as_secs_f64() / total.max(1e-6)
        } else {
            (w.trace.steps - step0) as f64 / (l.steps - step0).max(1) as f64
        };
        let t = w.p.weights.w1.max(1.) * 0.01f64.powf(f);
        let mut reward = 0.;
        if quality_diversity {
            archive.offer(w.p, &next);
        }
        if delta <= 0. || w.rng.gen::<f64>() < (-delta / t).exp() {
            reward = if delta < 0. { 1. } else { 0.3 };
            cur = next;
            if cur.score.objective < w.best.score.objective {
                w.offer(&cur, stage);
                reward = 3.;
            }
        }
        weights[op] = 0.9 * weights[op] + 0.1 * (1. + reward);
    }
    w.progress(stage);
}
