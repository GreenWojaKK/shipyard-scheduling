use super::*;
use crate::{
    model::*,
    placement::{
        engine::Engine,
        window::{win_enum, WinRes},
    },
};
use std::time::Instant;

fn enumerate(
    p: &Prepared,
    eng: &mut Engine,
    a: &[Assignment],
    ids: &[usize],
    forced: &[(usize, usize)],
) -> WinRes {
    let frozen: Vec<_> = (0..a.len()).filter(|i| !ids.contains(i)).collect();
    let f = frozen.iter().map(|&i| a[i]);
    let w = ids.iter().map(|&i| a[i]);
    let blocks = ids.iter().map(|&i| &p.meta[i]);
    let mut off = vec![];
    let mut ptr = vec![0];
    let mut allowed = vec![];
    for &i in ids {
        if let Some(&(_, j)) = forced.iter().find(|t| t.0 == i) {
            allowed.push(j as i32);
            off.push(1);
        } else {
            let mut choices = p.fits[i].clone();
            choices.retain(|&j| j != a[i].bay);
            choices.sort_by(|&u, &v| p.meta[i].prefs[v].total_cmp(&p.meta[i].prefs[u]));
            allowed.push(a[i].bay as i32);
            allowed.extend(choices.iter().take(2).map(|&j| j as i32));
            off.push(0);
        }
        ptr.push(allowed.len() as i32);
    }
    macro_rules! col {
        ($it:expr,$f:expr) => {
            &$it.clone().map($f).collect::<Vec<_>>()
        };
    }
    let keys = frozen
        .iter()
        .map(|&i| eng.gidx[&(i as i32, a[i].orientation as i32)])
        .collect::<Vec<_>>();
    win_enum(
        eng,
        &keys,
        col!(f, |x| x.x),
        col!(f, |x| x.y),
        col!(f, |x| x.bay as i32),
        col!(f, |x| x.entry),
        col!(f, |x| x.exit),
        col!(ids.iter(), |&i| i as i32),
        col!(blocks, |b| b.r),
        col!(blocks, |b| b.p),
        col!(blocks, |b| b.d),
        &off,
        col!(w, |x| x.bay as i32),
        col!(w, |x| x.x),
        col!(w, |x| x.y),
        col!(w, |x| x.orientation as i32),
        &ptr,
        &allowed,
        18,
        14,
        12,
        !forced.is_empty(),
    )
}

// A selected pair must be disjoint or respect its particular nesting direction.
fn conflict(m: &mut Model, guard: &[i32], a: (i32, i32), b: (i32, i32), kind: i64) {
    let before = m.bit();
    let after = m.bit();
    m.constraint(vec![(a.1, 1), (b.0, -1)], i64::MIN, 0, &[before]);
    m.constraint(vec![(b.1, 1), (a.0, -1)], i64::MIN, 0, &[after]);
    let mut choices = vec![(before, 1), (after, 1)];
    if kind != 0 {
        let (under, over) = if kind == 1 { (a, b) } else { (b, a) };
        let nest = m.bit();
        m.constraint(vec![(under.0, 1), (over.0, -1)], i64::MIN, 0, &[nest]);
        m.constraint(vec![(under.1, 1), (over.1, -1)], 0, INF, &[nest]);
        choices.push((nest, 1));
    }
    m.constraint(choices, 1, INF, guard);
}

pub fn repair(
    sat: &Sat,
    p: &Prepared,
    eng: &mut Engine,
    a: &[Assignment],
    ids: &[usize],
    forced: &[(usize, usize)],
    seconds: f64,
) -> Result<Option<Layout>> {
    let now = Instant::now();
    let w = enumerate(p, eng, a, ids, forced);
    let mut model = Model::default();
    let mut obj = vec![];
    let mut rows = vec![vec![]; ids.len()];
    let mut fixed = vec![0.; p.bays.len()];
    let mut loads = vec![vec![]; p.bays.len()];
    let horizon = p.meta.iter().map(|b| b.d.max(b.r + b.p)).max().unwrap()
        + ids.iter().map(|&i| p.meta[i].p).sum::<i64>()
        + 8;
    let mut events = vec![];
    for &i in ids {
        let b = &p.meta[i];
        let s = model.var(b.r, horizon);
        let f = model.var(b.r + b.p, horizon);
        let t = model.var(0, horizon);
        model.constraint(vec![(f, 1), (s, -1)], b.p, INF, &[]);
        model.constraint(vec![(t, 1), (f, -1)], -b.d, INF, &[]);
        model.hint(s, a[i].entry.min(horizon));
        model.hint(f, a[i].exit.min(horizon));
        obj.push((t, 1_000_000_000));
        events.push((s, f));
    }
    for (i, x) in a.iter().enumerate() {
        if !ids.contains(&i) {
            fixed[x.bay] += p.meta[i].wl
        }
    }
    let fixed = fixed
        .into_iter()
        .zip(&p.scale)
        .map(|(l, u)| (l * u * 1000.).round_ties_even() as i64)
        .collect::<Vec<_>>();
    let mut constants = std::collections::BTreeMap::new();
    for &[slot, bay, x, y, orientation, current, offset, count] in &w.cands {
        let k = slot as usize;
        let i = ids[k];
        let j = bay as usize;
        let v = model.bit();
        if current == 1 {
            model.hint(v, 1)
        }
        rows[k].push((v, j, x, y, orientation as usize));
        loads[j].push((
            v,
            (p.meta[i].wl * p.scale[j] * 1000.).round_ties_even() as i64,
        ));
        obj.push((
            v,
            (p.weights.w3 * p.blocks[i].penalty(j) * 1000.).round() as i64,
        ));
        for &[start, end, kind] in &w.confs[offset as usize..(offset + count) as usize] {
            let s = *constants
                .entry(start)
                .or_insert_with(|| model.var(start, start));
            let f = *constants.entry(end).or_insert_with(|| model.var(end, end));
            conflict(&mut model, &[v], events[k], (s, f), kind);
        }
    }
    for row in &rows {
        if row.is_empty() {
            return Ok(None);
        }
        model.exactly_one(&row.iter().map(|r| r.0).collect::<Vec<_>>());
    }
    for [i, x, j, y, k] in w.pairs {
        let (i, j) = (i as usize, j as usize);
        conflict(
            &mut model,
            &[rows[i][x as usize].0, rows[j][y as usize].0],
            events[i],
            events[j],
            k,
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
