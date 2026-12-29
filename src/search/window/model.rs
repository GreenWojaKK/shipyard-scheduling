use super::candidates::enumerate;
use crate::prepare::Prepared;
use crate::{
    cpsat::{CpSatSolver, Model, INF},
    geometry::{CollisionCache, Relation},
    model::*,
};
use anyhow::Result;
use std::time::Instant;
// A selected pair must be disjoint or respect its particular nesting direction.
fn conflict(m: &mut Model, guard: &[i32], a: (i32, i32), b: (i32, i32), kind: Relation) {
    let before = m.bit();
    let after = m.bit();
    m.constraint(vec![(a.1, 1), (b.0, -1)], i64::MIN, 0, &[before]);
    m.constraint(vec![(b.1, 1), (a.0, -1)], i64::MIN, 0, &[after]);
    let mut choices = vec![(before, 1), (after, 1)];
    if matches!(kind, Relation::FirstBelow | Relation::SecondBelow) {
        let (under, over) = if kind == Relation::FirstBelow {
            (a, b)
        } else {
            (b, a)
        };
        let nest = m.bit();
        m.constraint(vec![(under.0, 1), (over.0, -1)], i64::MIN, 0, &[nest]);
        m.constraint(vec![(under.1, 1), (over.1, -1)], 0, INF, &[nest]);
        choices.push((nest, 1));
    }
    m.constraint(choices, 1, INF, guard);
}

pub fn repair(
    sat: &CpSatSolver,
    p: &Prepared,
    cache: &mut CollisionCache,
    a: &[Assignment],
    ids: &[usize],
    forced: &[(usize, usize)],
    seconds: f64,
) -> Result<Option<Layout>> {
    let now = Instant::now();
    let w = enumerate(p, cache, a, ids, forced);
    let mut model = Model::default();
    let mut obj = vec![];
    let mut rows = vec![vec![]; ids.len()];
    let mut fixed = vec![0.; p.bays.len()];
    let mut loads = vec![vec![]; p.bays.len()];
    let horizon = p
        .blocks
        .iter()
        .map(|b| b.due_date.max(b.release_time + b.processing_time))
        .max()
        .unwrap()
        + ids
            .iter()
            .map(|&i| p.blocks[i].processing_time)
            .sum::<i64>()
        + 8;
    let mut events = vec![];
    for &i in ids {
        let b = &p.blocks[i];
        let s = model.var(b.release_time, horizon);
        let f = model.var(b.release_time + b.processing_time, horizon);
        let t = model.var(0, horizon);
        model.constraint(vec![(f, 1), (s, -1)], b.processing_time, INF, &[]);
        model.constraint(vec![(t, 1), (f, -1)], -b.due_date, INF, &[]);
        model.hint(s, a[i].entry.min(horizon));
        model.hint(f, a[i].exit.min(horizon));
        obj.push((t, 1_000_000_000));
        events.push((s, f));
    }
    for (i, x) in a.iter().enumerate() {
        if !ids.contains(&i) {
            fixed[x.bay] += p.blocks[i].workload
        }
    }
    let fixed = fixed
        .into_iter()
        .zip(&p.scale)
        .map(|(l, u)| (l * u * 1000.).round_ties_even() as i64)
        .collect::<Vec<_>>();
    let mut constants = std::collections::BTreeMap::new();

    for (k, candidates) in w.rows.iter().enumerate() {
        for candidate in candidates {
            let i = ids[k];
            let j = candidate.bay;
            let v = model.bit();
            if candidate.current {
                model.hint(v, 1)
            }
            rows[k].push((
                v,
                j,
                candidate.pose.x,
                candidate.pose.y,
                candidate.orientation,
            ));
            loads[j].push((
                v,
                (p.blocks[i].workload * p.scale[j] * 1000.).round_ties_even() as i64,
            ));
            obj.push((
                v,
                (p.weights.w3 * p.blocks[i].penalty(j) * 1000.).round() as i64,
            ));
            for &(start, end, kind) in &candidate.conflicts {
                let s = *constants
                    .entry(start)
                    .or_insert_with(|| model.var(start, start));
                let f = *constants.entry(end).or_insert_with(|| model.var(end, end));
                conflict(&mut model, &[v], events[k], (s, f), kind);
            }
        }
    }
    for row in &rows {
        if row.is_empty() {
            return Ok(None);
        }
        model.exactly_one(&row.iter().map(|r| r.0).collect::<Vec<_>>());
    }

    for pair in w.pairs {
        let (i, x) = pair.first;
        let (j, y) = pair.second;
        conflict(
            &mut model,
            &[rows[i][x].0, rows[j][y].0],
            events[i],
            events[j],
            pair.relation,
        );
    }
    model.balance(loads, &fixed, p.weights.w2 as i64, &mut obj);
    model.minimize(obj);
    let Some(v) = sat.run(model, seconds - now.elapsed().as_secs_f64())? else {
        return Ok(None);
    };
    let mut out = a.to_vec();
    for (slot, &i) in ids.iter().enumerate() {
        let &(_, bay, x, y, orientation) =
            rows[slot].iter().find(|r| v[r.0 as usize] == 1).unwrap();
        let (s, f) = events[slot];
        out[i] = Assignment {
            bay,
            x,
            y,
            orientation,
            entry: v[s as usize],
            exit: v[f as usize],
        };
    }
    Ok(Some(out))
}
