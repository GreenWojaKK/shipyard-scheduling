//! Capacity relaxation. Plans guide placement, and are never returned as feasible schedules.
use crate::model::*;
use std::time::Instant;

pub fn greedy(p: &Prepared, alpha: f64) -> Plan {
    let mut plan = Plan::new(p.blocks.len());
    let cap = p
        .bays
        .iter()
        .map(|b| (alpha * b.area() * 100.).trunc())
        .collect::<Vec<_>>();
    let work = p
        .area
        .iter()
        .map(|v| (v * 100.).round_ties_even())
        .collect::<Vec<_>>();
    let mut order = (0..p.blocks.len()).collect::<Vec<_>>();
    order.sort_by_key(|&i| (p.meta[i].d, -(work[i] as i64)));
    let mut used = vec![vec![]; cap.len()];
    for i in order {
        let b = &p.blocks[i];
        let period = b.processing_time as usize;
        let mut best = None;
        for &j in &p.fits[i] {
            if work[i] > cap[j] {
                continue;
            }
            let mut t = b.release_time as usize;
            while let Some(d) =
                (t..t + period).find(|&d| used[j].get(d).copied().unwrap_or(0.) + work[i] > cap[j])
            {
                t = d + 1
            }
            let key = (t, b.penalty(j), j);
            if best.is_none_or(|old| key < old) {
                best = Some(key)
            }
        }
        let (t, _, j) = best.unwrap_or((b.release_time as usize, 0., p.fits[i][0]));
        if used[j].len() < t + period {
            used[j].resize(t + period, 0.)
        }
        for u in &mut used[j][t..t + period] {
            *u += work[i];
        }
        plan.start[i] = t as i64;
        plan.bay[i] = j as i32;
    }
    plan
}

pub struct LrInput<'a> {
    pub alpha: &'a [f64],
    pub price: &'a [f64],
    pub prox: Option<&'a [i64]>,
    pub iterations: usize,
    pub deadline: Option<Instant>,
    pub relative_dispatch: bool,
    pub blocked_weight: f64,
}
fn expired(end: Option<Instant>) -> bool {
    end.is_some_and(|x| Instant::now() >= x)
}

pub fn lr(p: &Prepared, params: LrInput, lambda: &mut Vec<f64>) -> Option<Plan> {
    let n = p.meta.len();
    let m = p.bays.len();
    let w = &p.weights;
    let cap = p
        .bays
        .iter()
        .zip(params.alpha)
        .map(|(b, a)| b.area() * a)
        .collect::<Vec<_>>();
    let work = p
        .meta
        .iter()
        .zip(&p.area)
        .map(|(b, a)| a * b.p as f64)
        .sum::<f64>();
    let h = p.meta.iter().map(|b| b.r).max()? as usize
        + p.meta.iter().map(|b| b.p).max()? as usize
        + 2 * (work / cap.iter().sum::<f64>()).ceil() as usize
        + 40;
    let base: Vec<Vec<_>> = p
        .meta
        .iter()
        .enumerate()
        .map(|(i, b)| {
            (0..=h - b.p as usize)
                .map(|d| {
                    let t = d as i64;
                    w.w1 * (t + b.p - b.d).max(0) as f64
                        + params.price[i] * d as f64
                        + params
                            .prox
                            .map_or(0., |s| 0.2 * w.w1 * (t - s[i]).abs() as f64)
                })
                .collect()
        })
        .collect();
    if lambda.len() != m * h {
        *lambda = vec![0.; m * h];
    }
    let mut prefix = vec![0.; m * (h + 1)];
    let mut gradient = vec![0.; m * h];
    let mut used = vec![0.; m * h];
    let mut best = None;
    let mut bound = f64::NEG_INFINITY;
    let mut upper = f64::INFINITY;
    let mut gamma = 1.;
    let mut stall = 0;
    let mut choice = vec![(0usize, 0usize); n];
    for _ in 0..params.iterations {
        if expired(params.deadline) {
            break;
        }
        let mut lower = 0.;
        for j in 0..m {
            let row = &mut prefix[j * (h + 1)..(j + 1) * (h + 1)];
            for t in 0..h {
                row[t + 1] = row[t] + lambda[j * h + t];
            }
            lower -= row[h] * cap[j];
            gradient[j * h..(j + 1) * h].fill(-cap[j]);
        }
        // Each block independently chooses a bay and a start at current area prices.
        for (i, b) in p.meta.iter().enumerate() {
            let mut cost = f64::INFINITY;
            for &j in &p.fits[i] {
                let row = &prefix[j * (h + 1)..(j + 1) * (h + 1)];
                let penalty = w.w3 * p.blocks[i].penalty(j);
                for t in b.r as usize..=h - b.p as usize {
                    let v = base[i][t] + penalty + p.area[i] * (row[t + b.p as usize] - row[t]);
                    if v < cost {
                        cost = v;
                        choice[i] = (j, t);
                    }
                }
            }
            lower += cost;
            let (j, t) = choice[i];
            for g in &mut gradient[j * h + t..j * h + t + b.p as usize] {
                *g += p.area[i];
            }
        }
        let mut ids = (0..n).collect::<Vec<_>>();
        ids.sort_by(|&i, &j| {
            let key = |k: usize| {
                let t = choice[k].1 as i64;
                (
                    if params.relative_dispatch {
                        t - p.meta[k].r
                    } else {
                        t
                    },
                    t,
                    -p.area[k],
                    p.meta[k].d,
                )
            };
            key(i).partial_cmp(&key(j)).unwrap()
        });
        // Repair overbooked bays before feeding the plan into the geometry engine.
        let mut plan = Plan::new(n);
        let mut priced = 0.;
        used.fill(0.);
        for i in ids {
            let b = &p.meta[i];
            let len = b.p as usize;
            let a = p.area[i];
            let mut pick = None;
            for &j in &p.fits[i] {
                if a > cap[j] {
                    continue;
                }
                let row = &used[j * h..(j + 1) * h];
                let penalty = p.blocks[i].penalty(j);
                if params.blocked_weight > 0. && choice[i].0 == j {
                    let t = choice[i].1;
                    for k in t..t + len {
                        gradient[j * h + k] +=
                            params.blocked_weight * (row[k] + a - cap[j]).max(0.);
                    }
                }
                let mut free = 0;
                for (d, &used_area) in row.iter().enumerate().skip(b.r as usize) {
                    if used_area + a > cap[j] + 1e-9 {
                        free = 0;
                        continue;
                    }
                    free += 1;
                    if free < len {
                        continue;
                    }
                    let t = d + 1 - len;
                    let key = (base[i][t] + w.w3 * penalty, t, penalty, j);
                    if pick.is_none_or(|old| key < old) {
                        pick = Some(key)
                    }
                }
            }
            let (_, t, _, j) = pick.unwrap_or_else(|| {
                (
                    0.,
                    b.r as usize,
                    0.,
                    *p.fits[i]
                        .iter()
                        .max_by(|&&x, &&y| cap[x].total_cmp(&cap[y]))
                        .unwrap(),
                )
            });
            plan.start[i] = t as i64;
            plan.bay[i] = j as i32;
            for x in &mut used[j * h + t..j * h + t + len] {
                *x += a;
            }
            priced += base[i][t] + w.w3 * p.blocks[i].penalty(j);
        }
        if priced < upper {
            upper = priced;
            best = Some(plan);
        }
        if lower > bound + 1e-6 {
            bound = lower;
            stall = 0
        } else {
            stall += 1;
            if stall >= 15 {
                gamma *= 0.5;
                stall = 0;
            }
        }
        let norm = gradient.iter().map(|x| x * x).sum::<f64>();
        if norm < 1e-12 || gamma < 0.001 {
            break;
        }
        let step = gamma * (upper - lower).max(1e-6) / norm;
        for (l, g) in lambda.iter_mut().zip(&gradient) {
            *l = (*l + step * g).max(0.)
        }
    }
    best
}
