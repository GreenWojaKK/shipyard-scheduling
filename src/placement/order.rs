use crate::model::*;
use rand::Rng;
pub fn order(p: &Prepared, pass: usize, rng: &mut impl Rng) -> Vec<usize> {
    let mut ids: Vec<_> = (0..p.blocks.len()).collect();
    let noise: Vec<f64> = if pass >= 4 {
        ids.iter().map(|_| rng.gen_range(-2.5..2.5)).collect()
    } else {
        vec![]
    };
    ids.sort_by(|&i, &j| {
        let key = |k: usize| {
            let b = &p.meta[k];
            let big = -p.bbox_area[k];
            match pass {
                0 => (b.d as f64, b.r as f64, b.p as f64),
                1 => (b.d as f64, big, b.p as f64),
                2 => (b.d as f64, -(b.p as f64), big),
                3 => (b.r as f64, b.d as f64, big),
                _ => (b.d as f64 + noise[k], big, 0.),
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
                p.meta[k].d,
                p.meta[k].r,
            )
        };
        key(i).partial_cmp(&key(j)).unwrap()
    });
    ids
}
