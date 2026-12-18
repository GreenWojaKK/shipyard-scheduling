use crate::{
    search::{bay_move_chain, lns, repair},
    selector::Portfolio,
    worker::*,
};
use anyhow::Result;
use std::thread;

/// Each lane gets the same incumbent. The merge is deterministic under ties.
fn parallel_lns(w: &mut Worker, l: Limit, qd: bool) -> Result<()> {
    if !w.available(l) {
        return Ok(());
    }
    let p = w.p;
    let start = &w.best;
    let config = &w.trace.config;
    let start_step = w.trace.steps;
    let stage = if qd { "qd_lns" } else { "lns" };
    let rows = thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|id| {
                scope.spawn(move || -> Result<_> {
                    let mut cfg = config.clone();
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
                    lane.trace.steps = start_step;
                    lns::run(&mut lane, l, qd);
                    Ok((lane.best, lane.trace.steps))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| anyhow::anyhow!("LNS lane panicked"))?)
            .collect::<Result<Vec<_>>>()
    })?;
    for (c, steps) in rows {
        w.trace.steps = w.trace.steps.max(steps);
        w.offer(&c, stage);
    }
    w.progress(stage);
    Ok(())
}

pub fn run(w: &mut Worker, portfolio: Portfolio, l: Limit) -> Result<()> {
    if !w.available(l) {
        return Ok(());
    }
    match portfolio {
        Portfolio::VeryHighDemand => {
            bay_move_chain::run(w, w.fraction(l, 0.2));
            parallel_lns(w, w.fraction(l, 0.3), true)?;
            parallel_lns(w, l, false)?;
        }
        Portfolio::HighDemand => {
            // Window enumeration itself takes time before CP-SAT can honor its limit.
            // Preserve the reference admission threshold in wall-clock mode.
            if l.remaining() > 24.0 {
                repair::window(w, w.fraction(l, 0.7))?;
            }
            bay_move_chain::run(w, l);
        }
        Portfolio::ModerateDemand => bay_move_chain::run(w, l),
        Portfolio::LowDemand => (),
    }
    Ok(())
}
