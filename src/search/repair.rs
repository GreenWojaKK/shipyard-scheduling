use super::{neighbors, ranked_moves};
use crate::{cpsat, worker::*};
use anyhow::Result;

pub fn reassign_bays(w: &mut Worker, l: Limit) -> Result<bool> {
    let Some(sat) = w.sat else { return Ok(false) };
    let s = &w.best.score;
    if s.objective <= 0.
        || w.p.weights.w3 * s.preference_loss < 0.3 * s.objective
        || !w.available(l)
    {
        return Ok(false);
    }
    let before = s.objective;
    w.trace.steps += 1;
    if let Some(target) = cpsat::plan_bays(sat, w.p, &w.best.layout, l.remaining().min(6.))? {
        for (i, &j) in target.iter().enumerate() {
            if !w.available(l) {
                break;
            }
            if j == w.best.layout[i].bay {
                continue;
            }
            let a = w.best.layout.clone();
            let moves = [(i, j)];
            let ids = neighbors(w.p, &a, &moves, 10);
            if let Some(c) = w.reinsert(l, &ids, &a, &moves) {
                w.offer(&c, "reassign_bays");
            }
        }
    }
    w.progress("reassign_bays");
    Ok(w.best.score.objective < before)
}

pub fn window(w: &mut Worker, l: Limit) -> Result<()> {
    let Some(sat) = w.sat else { return Ok(()) };
    if !w.available(l) {
        return Ok(());
    }
    let moves = ranked_moves(w.p, &w.best.layout, w.trace.config.seed);
    for &anchor in moves.iter().take(4) {
        if !w.available(l) {
            break;
        }
        let ids = neighbors(w.p, &w.best.layout, &[anchor], 12);
        w.trace.steps += 1;
        if let Some(a) = cpsat::repair(
            sat,
            w.p,
            &mut w.engine,
            &w.best.layout,
            &ids,
            &[anchor],
            l.remaining().min(4.),
        )? {
            if let Some(c) = w.evaluate(a) {
                w.offer(&c, "window_repair");
            }
        }
    }
    w.progress("window_repair");
    Ok(())
}
