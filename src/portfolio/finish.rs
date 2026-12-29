use crate::{search::lns, worker::*};
use anyhow::Result;
use std::thread;

/// Each lane gets the same incumbent. The merge is deterministic under ties.
pub(super) fn parallel_lns(w: &mut Worker, l: Budget, qd: bool) -> Result<()> {
    if !w.available(l) {
        return Ok(());
    }
    let p = w.problem;
    let start = &w.best;
    let config = w.config;
    let start_step = w.steps;
    let stage = if qd { "qd_lns" } else { "lns" };
    let rows = thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|id| {
                scope.spawn(move || -> Result<_> {
                    let mut cfg = config;
                    cfg.id = id;
                    cfg.seed = cfg
                        .seed
                        .wrapping_add((if qd { 100 } else { 200 }) + id as u64);
                    let mut lane = Worker::start(
                        p,
                        cfg,
                        None,
                        Some(Handoff {
                            candidate: start.clone(),
                            plan: None,
                        }),
                    )?;
                    lane.steps = start_step;
                    let mode = if qd {
                        lns::Mode::QualityDiversity { first_operator: id }
                    } else {
                        lns::Mode::Standard
                    };
                    lns::run(&mut lane, l, mode);
                    Ok((lane.best, lane.steps))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| anyhow::anyhow!("LNS lane panicked"))?)
            .collect::<Result<Vec<_>>>()
    })?;
    for (c, steps) in rows {
        w.steps = w.steps.max(steps);
        w.offer(&c, stage);
    }
    w.progress(stage);
    Ok(())
}
