use crate::model::*;
use crate::prepare::Prepared;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

pub fn order(p: &Prepared, pass: usize, rng: &mut impl Rng) -> Vec<usize> {
    let mut ids: Vec<_> = (0..p.blocks.len()).collect();
    let noise: Vec<f64> = if pass >= 4 {
        ids.iter().map(|_| rng.gen_range(-2.5..2.5)).collect()
    } else {
        vec![]
    };
    ids.sort_by(|&i, &j| {
        let key = |k: usize| {
            let b = &p.blocks[k];
            let big = -p.bbox_area[k];
            match pass {
                0 => (
                    b.due_date as f64,
                    b.release_time as f64,
                    b.processing_time as f64,
                ),
                1 => (b.due_date as f64, big, b.processing_time as f64),
                2 => (b.due_date as f64, -(b.processing_time as f64), big),
                3 => (b.release_time as f64, b.due_date as f64, big),
                _ => (b.due_date as f64 + noise[k], big, 0.),
            }
        };
        key(i).partial_cmp(&key(j)).unwrap()
    });
    ids
}

pub fn planned(p: &Prepared, plan: &Plan, bucket_days: i64) -> Vec<usize> {
    let mut ids: Vec<_> = (0..p.blocks.len()).collect();
    ids.sort_by(|&i, &j| {
        let key = |k: usize| {
            (
                plan.start[k] / bucket_days.max(1),
                if bucket_days > 0 { -p.bbox_area[k] } else { 0. },
                p.blocks[k].due_date,
                p.blocks[k].release_time,
            )
        };
        key(i).partial_cmp(&key(j)).unwrap()
    });
    ids
}

/// Fixed across rounds: latest-start neighborhood, preferred bay and individual jitter.
pub fn priority(p: &Prepared, seed: u64) -> Vec<f64> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut normal = || {
        (-2. * (1. - rng.gen::<f64>()).ln()).sqrt()
            * (std::f64::consts::TAU * rng.gen::<f64>()).cos()
    };
    let horizon = p
        .blocks
        .iter()
        .map(|b| (b.due_date - b.processing_time).max(0) as usize + 1)
        .max()
        .unwrap();
    let radius = (horizon.min(9) - 1) / 2;
    let field = (0..horizon).map(|_| normal()).collect::<Vec<_>>();
    let bay = (0..p.bays.len()).map(|_| normal()).collect::<Vec<_>>();
    let mut v = p
        .blocks
        .iter()
        .map(|b| {
            let center = (b.due_date - b.processing_time).max(0) as usize;
            let time = (center.saturating_sub(radius)..(center + radius + 1).min(horizon))
                .map(|i| field[i] * (radius + 1 - center.abs_diff(i)) as f64)
                .sum::<f64>()
                / ((radius + 1) * (radius + 1)) as f64;
            let j = (0..bay.len())
                .max_by(|&x, &y| {
                    b.bay_preferences[x]
                        .total_cmp(&b.bay_preferences[y])
                        .then(y.cmp(&x))
                })
                .unwrap();
            0.7 * time + 0.3 * bay[j] + 0.2 * normal()
        })
        .collect::<Vec<_>>();
    let avg = v.iter().sum::<f64>() / v.len() as f64;
    let rms = (v.iter().map(|x| (x - avg).powi(2)).sum::<f64>() / v.len() as f64)
        .sqrt()
        .max(1e-12);
    for x in &mut v {
        *x = 4. * (*x - avg) / rms
    }
    v
}
