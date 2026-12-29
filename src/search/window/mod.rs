mod candidates;
pub(crate) mod model;
use super::bay_moves::{neighbors, ranked_moves};
use crate::worker::*;
use anyhow::Result;

pub fn run(w: &mut Worker, l: Budget) -> Result<()> {
    let Some(sat) = w.sat else { return Ok(()) };
    if !w.available(l) {
        return Ok(());
    }
    let moves = ranked_moves(w.problem, &w.best.layout, w.config.seed);
    for &anchor in moves.iter().take(4) {
        if !w.available(l) {
            break;
        }
        let ids = neighbors(w.problem, &w.best.layout, &[anchor], 12);
        w.steps += 1;
        if let Some(a) = model::repair(
            sat,
            w.problem,
            &mut w.cache,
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
