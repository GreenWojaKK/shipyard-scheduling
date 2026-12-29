use crate::prepare::Prepared;

fn time_prices(p: &Prepared, capacity_ratio: &[f64], initial: &[f64]) -> Vec<f64> {
    let h = initial.len() / p.bays.len();
    let mut pressure = vec![0.; h];
    let cap = p
        .bays
        .iter()
        .zip(capacity_ratio)
        .map(|(b, a)| b.area() * a)
        .sum::<f64>();
    let mut ids = (0..p.blocks.len()).collect::<Vec<_>>();
    ids.sort_by_key(|&i| {
        let b = &p.blocks[i];
        (b.due_date - b.processing_time, b.release_time)
    });
    let mut next = 0_f64;
    for i in ids {
        let b = &p.blocks[i];
        let latest = b.due_date - b.processing_time;
        let start = next.max(b.release_time as f64);
        next = start + p.area[i] * b.processing_time as f64 / cap;
        if start > latest as f64 + 1e-9 {
            let lo = (latest.max(0) as usize).min(h);
            let hi = (next.ceil() as usize).min(h);
            if hi > lo {
                for x in &mut pressure[lo..hi] {
                    *x += p.area[i];
                }
            }
        }
    }
    let scale = 0.5 * initial.iter().copied().fold(0., f64::max)
        / pressure.iter().copied().fold(1e-9, f64::max);
    pressure
        .iter()
        .map(|v| v * scale)
        .collect::<Vec<_>>()
        .repeat(p.bays.len())
}

pub(super) enum Restart {
    Time,
    Bucket(i64),
    Prices(f64),
    Capacity(f64),
    Smooth,
}

pub(super) const RESTARTS: [Restart; 11] = {
    use Restart::*;
    [
        Time,
        Bucket(5),
        Prices(2.),
        Capacity(0.92),
        Smooth,
        Bucket(8),
        Prices(4.),
        Capacity(0.85),
        Prices(0.5),
        Prices(0.25),
        Prices(8.),
    ]
};

impl Restart {
    pub(super) fn apply(
        &self,
        problem: &Prepared,
        first: &[f64],
        capacity_ratio: &mut [f64],
        bucket_days: &mut i64,
        lambda: &mut Vec<f64>,
    ) {
        match self {
            Restart::Time => *lambda = time_prices(problem, capacity_ratio, first),
            Restart::Bucket(k) => *bucket_days = *k,
            Restart::Prices(k) => lambda.iter_mut().for_each(|x| *x *= k),
            Restart::Capacity(k) => {
                capacity_ratio
                    .iter_mut()
                    .for_each(|a| *a = (*a * k).clamp(0.25, 1.));
                lambda.clear();
            }
            Restart::Smooth => {
                let width = lambda.len() / problem.bays.len();
                for row in lambda.chunks_mut(width) {
                    let old = row.to_vec();
                    for (i, v) in row.iter_mut().enumerate() {
                        *v = old[i.saturating_sub(2)..(i + 3).min(width)]
                            .iter()
                            .sum::<f64>()
                            / 5.;
                    }
                }
            }
        }
    }
}
