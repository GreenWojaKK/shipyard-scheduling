use super::bay_moves::{neighbors, ranked_moves};
use crate::{
    model::*,
    scheduling::{retime, Timing},
    worker::*,
};
use std::collections::HashSet;

fn fingerprint(a: &[Assignment]) -> Vec<usize> {
    a.iter().map(|x| x.bay).collect()
}

/// Search near a latest-feasible schedule. Keep the best separately from the non-strict walk.
pub fn run(w: &mut Worker, l: Budget) {
    let mut current = w.best.clone();
    let mut seen = HashSet::from([fingerprint(&current.layout)]);
    for round in 0..64 {
        if !w.available(l) {
            break;
        }
        let base = if current.score.tardiness == 0 {
            retime(
                w.problem,
                &mut w.cache,
                current.layout.clone(),
                Timing::Latest,
            )
            .map(|r| r.0)
            .unwrap_or_else(|_| current.layout.clone())
        } else {
            current.layout.clone()
        };
        let options = ranked_moves(w.problem, &base, w.config.seed.wrapping_add(round));
        let mut chosen: Option<Candidate> = None;
        let mut attempts = 0;
        for &anchor in options.iter().take(12) {
            if !w.available(l) || attempts >= 96 {
                break;
            }
            let mut pair = base.clone();
            pair[anchor.0].bay = anchor.1;
            let companions = ranked_moves(w.problem, &pair, round);
            let proposals = std::iter::once(vec![anchor]).chain(
                companions
                    .into_iter()
                    .filter(|x| x.0 != anchor.0)
                    .take(7)
                    .map(|x| vec![anchor, x]),
            );
            for moves in proposals {
                if !w.available(l) {
                    break;
                }
                let mut ids = neighbors(w.problem, &base, &moves, 10);
                if attempts % 2 == 1 {
                    ids.rotate_left(moves.len());
                }
                attempts += 1;
                let Some(c) = w.reinsert(l, &ids, &base, &moves) else {
                    continue;
                };
                if c.score.objective > w.best.score.objective * 1.2
                    || seen.contains(&fingerprint(&c.layout))
                {
                    continue;
                }
                if chosen
                    .as_ref()
                    .is_none_or(|b| c.score.objective < b.score.objective)
                {
                    chosen = Some(c);
                }
            }
        }
        let Some(next) = chosen else { break };
        seen.insert(fingerprint(&next.layout));
        w.offer(&next, "alap_batch");
        current = next;
    }
    w.progress("alap_batch")
}
