mod archive;
mod destroy;
use crate::worker::*;
use rand::{
    distributions::{Distribution, WeightedIndex},
    Rng,
};
use std::time::Instant;

pub enum Mode {
    Standard,
    QualityDiversity { first_operator: usize },
}

pub fn run(w: &mut Worker, l: Budget, mode: Mode) {
    let (quality_diversity, first_operator) = match mode {
        Mode::Standard => (false, 0),
        Mode::QualityDiversity { first_operator } => (true, first_operator),
    };
    let mut cur = w.best.clone();
    let mut archive = archive::Archive::new(&cur);
    let start = Instant::now();
    let total = l.remaining();
    let mut weights = [3., 1., 1., 1.];
    if quality_diversity {
        weights = [1.; 4];
        weights[first_operator % 4] = 6.;
    }
    let step0 = w.steps;
    let mut iter = 0;
    let stage = if quality_diversity { "qd_lns" } else { "lns" };
    while w.available(l) {
        if quality_diversity && iter % 4 == 0 {
            cur = archive.select(&mut w.rng);
        }
        let op = if quality_diversity && iter < 4 {
            (iter + first_operator) % 4
        } else {
            WeightedIndex::new(weights).unwrap().sample(&mut w.rng)
        };
        let mut ids = destroy::remove(w, &cur.layout, op);
        ids.sort_by_key(|&i| {
            let b = &w.problem.blocks[i];
            (b.due_date, b.release_time, b.processing_time)
        });
        iter += 1;
        let Some(next) = w.reinsert(l, &ids, &cur.layout, &[]) else {
            continue;
        };
        let delta = next.score.objective - cur.score.objective;
        let f = if l.until.is_some() {
            start.elapsed().as_secs_f64() / total.max(1e-6)
        } else {
            (w.steps - step0) as f64 / (l.steps - step0).max(1) as f64
        };
        let t = w.problem.weights.w1.max(1.) * 0.01f64.powf(f);
        let mut reward = 0.;
        if quality_diversity {
            archive.offer(w.problem, &next);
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
