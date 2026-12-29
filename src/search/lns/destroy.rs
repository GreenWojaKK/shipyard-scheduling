use crate::{model::Assignment, worker::Worker};
use rand::{
    distributions::{Distribution, WeightedIndex},
    seq::SliceRandom,
    Rng,
};
pub(super) fn remove(w: &mut Worker, a: &[Assignment], kind: usize) -> Vec<usize> {
    let weights: Vec<_> = a
        .iter()
        .enumerate()
        .map(|(i, x)| (x.exit - w.problem.blocks[i].due_date).max(0) as u64)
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
