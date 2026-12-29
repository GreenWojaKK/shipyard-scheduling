use crate::model::*;
use crate::prepare::Prepared;
use std::time::Instant;

pub struct LrInput<'a> {
    pub capacity_ratio: &'a [f64],
    pub price: &'a [f64],
    pub prox: Option<&'a [i64]>,
    pub iterations: usize,
    pub deadline: Option<Instant>,
}

fn expired(end: Option<Instant>) -> bool {
    end.is_some_and(|x| Instant::now() >= x)
}

pub fn lr(p: &Prepared, params: LrInput, lambda: &mut Vec<f64>) -> Option<Plan> {
    let n = p.blocks.len();
    let m = p.bays.len();
    let w = &p.weights;
    let cap = p
        .bays
        .iter()
        .zip(params.capacity_ratio)
        .map(|(b, a)| b.area() * a)
        .collect::<Vec<_>>();
    let work = p
        .blocks
        .iter()
        .zip(&p.area)
        .map(|(b, a)| a * b.processing_time as f64)
        .sum::<f64>();
    let h = p.blocks.iter().map(|b| b.release_time).max()? as usize
        + p.blocks.iter().map(|b| b.processing_time).max()? as usize
        + 2 * (work / cap.iter().sum::<f64>()).ceil() as usize
        + 40;
    let base: Vec<Vec<_>> = p
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| {
            (0..=h - b.processing_time as usize)
                .map(|d| {
                    let t = d as i64;
                    w.w1 * (t + b.processing_time - b.due_date).max(0) as f64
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
        for (i, b) in p.blocks.iter().enumerate() {
            let mut cost = f64::INFINITY;
            for &j in &p.fits[i] {
                let row = &prefix[j * (h + 1)..(j + 1) * (h + 1)];
                let penalty = w.w3 * p.blocks[i].penalty(j);
                for t in b.release_time as usize..=h - b.processing_time as usize {
                    let v = base[i][t]
                        + penalty
                        + p.area[i] * (row[t + b.processing_time as usize] - row[t]);
                    if v < cost {
                        cost = v;
                        choice[i] = (j, t);
                    }
                }
            }
            lower += cost;
            let (j, t) = choice[i];
            for g in &mut gradient[j * h + t..j * h + t + b.processing_time as usize] {
                *g += p.area[i];
            }
        }
        let mut ids = (0..n).collect::<Vec<_>>();
        ids.sort_by(|&i, &j| {
            let key = |k: usize| {
                let t = choice[k].1 as i64;
                (t, -p.area[k], p.blocks[k].due_date)
            };
            key(i).partial_cmp(&key(j)).unwrap()
        });
        // Repair overbooked bays before feeding the plan into the geometry engine.
        let mut plan = Plan::new(n);
        let mut priced = 0.;
        used.fill(0.);
        for i in ids {
            let b = &p.blocks[i];
            let len = b.processing_time as usize;
            let a = p.area[i];
            let mut pick = None;
            for &j in &p.fits[i] {
                if a > cap[j] {
                    continue;
                }
                let row = &used[j * h..(j + 1) * h];
                let penalty = p.blocks[i].penalty(j);
                let mut free = 0;
                for (d, &used_area) in row.iter().enumerate().skip(b.release_time as usize) {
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
                    b.release_time as usize,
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
