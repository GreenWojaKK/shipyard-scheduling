use super::bay_moves::neighbors;
use crate::model::*;
use crate::prepare::Prepared;
use crate::{
    cpsat::{CpSatSolver, Model},
    worker::*,
};
use anyhow::Result;
use std::collections::BTreeSet;

/// Choose target bays subject to mandatory and smoothed area bounds.
pub fn plan_bays(
    sat: &CpSatSolver,
    p: &Prepared,
    layout: &[Assignment],
    seconds: f64,
) -> Result<Option<Vec<usize>>> {
    let mut model = Model::default();
    let mut obj = vec![];
    let m = p.bays.len();
    let mut loads = vec![vec![]; m];
    let mut rows = vec![];
    for (i, block) in p.blocks.iter().enumerate() {
        let mut row = vec![];
        for &j in &p.fits[i] {
            let x = model.bit();
            row.push(x);
            if j == layout[i].bay {
                model.hint(x, 1)
            }
            loads[j].push((
                x,
                (p.scale[j] * 10000.).round_ties_even() as i64 * block.workload as i64,
            ));
            obj.push((x, (p.weights.w3 * 10000. * block.penalty(j)).round() as i64));
        }
        model.exactly_one(&row);
        rows.push(row);
    }
    model.balance(loads, &vec![0; m], p.weights.w2 as i64, &mut obj);
    for smooth in [false, true] {
        let windows = p
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let area = (p.area[i] * 100.).round_ties_even();
                if smooth {
                    let end = b.due_date.max(b.release_time + b.processing_time);
                    (
                        b.release_time,
                        end,
                        (area * b.processing_time as f64 / (end - b.release_time) as f64)
                            .round_ties_even() as i64,
                    )
                } else {
                    (
                        b.due_date - b.processing_time,
                        b.release_time + b.processing_time,
                        area as i64,
                    )
                }
            })
            .collect::<Vec<_>>();
        for t in windows
            .iter()
            .filter(|x| x.0 < x.1)
            .map(|x| x.0)
            .collect::<BTreeSet<_>>()
        {
            let mut columns = vec![vec![]; m];
            for (i, &(lo, hi, area)) in windows.iter().enumerate() {
                if lo <= t && t < hi {
                    for (&j, &v) in p.fits[i].iter().zip(&rows[i]) {
                        columns[j].push((v, area));
                    }
                }
            }
            for (j, col) in columns.into_iter().enumerate() {
                if !col.is_empty() {
                    model.constraint(
                        col,
                        0,
                        ((if smooth { 0.65 } else { 0.8 }) * p.bays[j].area() * 100.) as i64,
                        &[],
                    );
                }
            }
        }
    }
    model.minimize(obj);
    Ok(sat.run(model, seconds)?.map(|sol| {
        rows.iter()
            .enumerate()
            .map(|(i, row)| p.fits[i][row.iter().position(|&v| sol[v as usize] == 1).unwrap()])
            .collect()
    }))
}

pub fn reassign_bays(w: &mut Worker, l: Budget) -> Result<bool> {
    let Some(sat) = w.sat else { return Ok(false) };
    let s = &w.best.score;
    if s.objective <= 0.
        || w.problem.weights.w3 * s.preference_loss < 0.3 * s.objective
        || !w.available(l)
    {
        return Ok(false);
    }
    let before = s.objective;
    w.steps += 1;
    if let Some(target) = plan_bays(sat, w.problem, &w.best.layout, l.remaining().min(6.))? {
        for (i, &j) in target.iter().enumerate() {
            if !w.available(l) {
                break;
            }
            if j == w.best.layout[i].bay {
                continue;
            }
            let a = w.best.layout.clone();
            let moves = [(i, j)];
            let ids = neighbors(w.problem, &a, &moves, 10);
            if let Some(c) = w.reinsert(l, &ids, &a, &moves) {
                w.offer(&c, "reassign_bays");
            }
        }
    }
    w.progress("reassign_bays");
    Ok(w.best.score.objective < before)
}
