use crate::{
    model::*,
    placement::order,
    planning::{self, LrInput},
    portfolio::config::Role,
    selector::Strategy,
    worker::*,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// Fixed across rounds: latest-start neighborhood, preferred bay and individual jitter.
fn priority(p: &Prepared, seed: u64) -> Vec<f64> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut normal = || {
        (-2. * (1. - rng.gen::<f64>()).ln()).sqrt()
            * (std::f64::consts::TAU * rng.gen::<f64>()).cos()
    };
    let horizon = p
        .meta
        .iter()
        .map(|b| (b.d - b.p).max(0) as usize + 1)
        .max()
        .unwrap();
    let radius = (horizon.min(9) - 1) / 2;
    let field = (0..horizon).map(|_| normal()).collect::<Vec<_>>();
    let bay = (0..p.bays.len()).map(|_| normal()).collect::<Vec<_>>();
    let mut v = p
        .meta
        .iter()
        .map(|b| {
            let center = (b.d - b.p).max(0) as usize;
            let time = (center.saturating_sub(radius)..(center + radius + 1).min(horizon))
                .map(|i| field[i] * (radius + 1 - center.abs_diff(i)) as f64)
                .sum::<f64>()
                / ((radius + 1) * (radius + 1)) as f64;
            let j = (0..bay.len())
                .max_by(|&x, &y| b.prefs[x].total_cmp(&b.prefs[y]).then(y.cmp(&x)))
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
pub fn realize(
    w: &mut Worker,
    l: Limit,
    plan: &Plan,
    bucket_days: i64,
    stage: &'static str,
) -> Option<Candidate> {
    let mut ids = order::planned(w.p, plan, bucket_days);
    if w.trace.config.role == Role::JitteredOrder {
        let noise = priority(w.p, w.trace.config.seed);
        let key = |i: usize| plan.start[i] as f64 + noise[i];
        ids.sort_by(|&i, &j| key(i).total_cmp(&key(j)));
    }
    let layout = w.insert(l, &ids, None, Some(plan), false)?;
    let c = w.p.candidate(layout.clone());
    let compact = w.evaluate(layout)?;
    w.offer(&compact, stage);
    Some(c)
}

fn time_prices(p: &Prepared, alpha: &[f64], initial: &[f64]) -> Vec<f64> {
    let h = initial.len() / p.bays.len();
    let mut pressure = vec![0.; h];
    let cap = p
        .bays
        .iter()
        .zip(alpha)
        .map(|(b, a)| b.area() * a)
        .sum::<f64>();
    let mut ids = (0..p.meta.len()).collect::<Vec<_>>();
    ids.sort_by_key(|&i| {
        let b = &p.meta[i];
        (b.d - b.p, b.r)
    });
    let mut next = 0_f64;
    for i in ids {
        let b = &p.meta[i];
        let latest = b.d - b.p;
        let start = next.max(b.r as f64);
        next = start + p.area[i] * b.p as f64 / cap;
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

enum Restart {
    Time,
    Bucket(i64),
    Prices(f64),
    Capacity(f64),
    Smooth,
}
const RESTARTS: [Restart; 11] = {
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

pub fn run(w: &mut Worker, l: Limit, round_cap: usize) {
    let cfg = w.trace.config.clone();
    let heavy = w.trace.strategy == Strategy::Heavy;
    let mut price = vec![0_f64; w.p.meta.len()];
    let mut prox: Option<Vec<i64>> = None;
    let mut lambda = vec![];
    let mut stalled = 0;
    let mut perturb = 0;
    let mut phase_round = 0;
    let mut alpha = w.alpha.clone();
    let mut bucket_days = cfg.bucket_days;
    let mut best_for_consumer: Option<Handoff> = None;
    let mut best_lambda = vec![];
    let mut first = vec![];
    let mut best_value = f64::INFINITY;
    let start = std::time::Instant::now();
    let one_third = if l.until.is_some() {
        l.remaining() / 3.
    } else {
        f64::INFINITY
    };
    let mut capacity_cut_pending = cfg.scheduled_capacity_cut;
    for round in 0..round_cap {
        if !w.available(l) {
            break;
        }
        if heavy
            && capacity_cut_pending
            && round > 0
            && (start.elapsed().as_secs_f64() >= one_third
                || (l.until.is_none() && round >= (l.steps / 3).max(1)))
        {
            let k = if w.p.demand_ratio < 0.95 { 0.9 } else { 0.95 };
            alpha = w.alpha.iter().map(|a| (a * k).clamp(0.25, 1.)).collect();
            price.fill(0.);
            prox = None;
            lambda.clear();
            capacity_cut_pending = false;
            stalled = 0;
            w.trace.restarts += 1;
        }
        let params = LrInput {
            alpha: &alpha,
            price: &price,
            prox: prox.as_deref(),
            iterations: cfg.lr_iters,
            deadline: l.until,
            relative_dispatch: false,
            blocked_weight: 0.,
        };
        let Some(plan) = planning::lr(w.p, params, &mut lambda) else {
            break;
        };
        if first.is_empty() {
            first = lambda.clone();
        }
        let selected = if bucket_days == 0 && !cfg.bucket_cycle.is_empty() {
            cfg.bucket_cycle[round % cfg.bucket_cycle.len()]
        } else {
            bucket_days
        };
        let Some(c) = realize(w, l, &plan, selected, "lr") else {
            break;
        };
        w.trace.lr_rounds += 1;
        phase_round += 1;
        if c.score.objective < best_value {
            best_value = c.score.objective;
            if heavy {
                best_lambda = lambda.clone();
            }
            if w.plan_tx.is_some() {
                best_for_consumer = Some(Handoff {
                    candidate: c.clone(),
                    plan: Some(plan.clone()),
                });
            }
        }
        if round == 1 {
            send_plan(w, &mut best_for_consumer)
        }
        let actual: Vec<_> = c.layout.iter().map(|x| x.entry).collect();
        let mut same = prox.as_ref() == Some(&actual);
        for (i, u) in price.iter_mut().enumerate() {
            let w1 = w.p.weights.w1;
            let v =
                (*u + 0.03 * w1 * (plan.start[i] - actual[i]) as f64).clamp(-0.5 * w1, 0.5 * w1);
            same &= *u == v;
            *u = v;
        }
        prox = Some(actual);
        stalled = if same { stalled + 1 } else { 0 };
        if !heavy && stalled >= 2 {
            break;
        }
        if heavy && (stalled >= 2 || phase_round >= if perturb == 0 { 12 } else { 3 }) {
            let Some(restart) = RESTARTS.get(perturb) else {
                break;
            };
            alpha = w.alpha.clone();
            bucket_days = cfg.bucket_days;
            lambda = best_lambda.clone();
            match restart {
                Restart::Time => lambda = time_prices(w.p, &w.alpha, &first),
                Restart::Bucket(k) => bucket_days = *k,
                Restart::Prices(k) => lambda.iter_mut().for_each(|x| *x *= k),
                Restart::Capacity(k) => {
                    alpha.iter_mut().for_each(|a| *a = (*a * k).clamp(0.25, 1.));
                    lambda.clear();
                }
                Restart::Smooth => {
                    let width = lambda.len() / w.p.bays.len();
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
            w.trace.restarts += 1;
            perturb += 1;
            phase_round = 0;
            price.fill(0.);
            prox = None;
            stalled = 0;
        }
    }
    send_plan(w, &mut best_for_consumer);
    w.progress("lr")
}

fn send_plan(w: &mut Worker, handoff: &mut Option<Handoff>) {
    if let (Some(tx), Some(payload)) = (w.plan_tx.take(), handoff.take()) {
        let _ = tx.send(payload);
    }
}
