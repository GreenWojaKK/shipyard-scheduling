use crate::model::*;
use crate::prepare::Prepared;

pub fn greedy(p: &Prepared, capacity_ratio: f64) -> Plan {
    let mut plan = Plan::new(p.blocks.len());
    let cap = p
        .bays
        .iter()
        .map(|b| (capacity_ratio * b.area() * 100.).trunc())
        .collect::<Vec<_>>();
    let work = p
        .area
        .iter()
        .map(|v| (v * 100.).round_ties_even())
        .collect::<Vec<_>>();
    let mut order = (0..p.blocks.len()).collect::<Vec<_>>();
    order.sort_by_key(|&i| (p.blocks[i].due_date, -(work[i] as i64)));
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
