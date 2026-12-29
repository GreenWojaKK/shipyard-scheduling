use super::ranked_moves;
use crate::worker::*;
use std::collections::VecDeque;

/// Expand a forced bay change by up to two supporting moves.
pub fn run(w: &mut Worker, l: Budget) {
    while w.available(l) {
        let a = w.best.layout.clone();
        let initial = w.best.score.objective;
        let ranked = ranked_moves(w.problem, &a, w.config.seed);
        for &anchor in ranked.iter().take(12) {
            if !w.available(l) {
                break;
            }
            let mut paths = VecDeque::from([vec![anchor]]);
            while let Some(path) = paths.pop_front() {
                if !w.available(l) {
                    break;
                }
                let ids = path.iter().map(|m| m.0).collect::<Vec<_>>();
                if let Some(next) = w.reinsert(l, &ids, &a, &path) {
                    w.offer(&next, "bay_move_chain");
                }
                if path.len() == 3 {
                    continue;
                }
                let &(_, j) = path.last().unwrap();
                for &other in ranked
                    .iter()
                    .filter(|(id, _)| a[*id].bay == j && !ids.contains(id))
                    .take(6)
                {
                    let mut next = path.clone();
                    next.push(other);
                    paths.push_back(next);
                }
            }
        }
        if w.best.score.objective >= initial {
            break;
        }
    }
    w.progress("bay_move_chain")
}
