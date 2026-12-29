use crate::prepare::Prepared;
use crate::{
    model::*,
    placement::{order, PlacementRequest},
    worker::*,
    Options,
};
use anyhow::Result;
use std::thread;

pub(super) struct Scouting {
    pub share: f64,
    pub minimum: usize,
    pub fallback: [WorkerConfig; 4],
}

pub(super) const PASSES: usize = 10;
pub(super) fn scouts(p: &Prepared, opts: &Options, limit: Budget) -> Result<Vec<Candidate>> {
    let mut rows = thread::scope(|scope| {
        let tasks: Vec<_> = (0..4)
            .map(|i| {
                scope.spawn(move || -> Result<Vec<Candidate>> {
                    let cfg = WorkerConfig::new(i, opts.seed, None);
                    let mut w = Worker::start(p, cfg, None, None)?;
                    let mut out = vec![];
                    for k in (i..4 * PASSES).step_by(4) {
                        if !w.available(limit) {
                            break;
                        }
                        let ids = order::order(p, k, &mut w.rng);
                        if let Some(a) =
                            w.insert(limit, PlacementRequest::new(&ids, w.config.top_k))
                        {
                            if let Some(c) = w.evaluate(a) {
                                out.push(c)
                            }
                        }
                    }
                    Ok(out)
                })
            })
            .collect();
        let mut rows = vec![];
        for h in tasks {
            rows.extend(h.join().map_err(|_| anyhow::anyhow!("scout panicked"))??);
        }
        Ok::<_, anyhow::Error>(rows)
    })?;
    rows.sort_by(|a, b| a.score.objective.total_cmp(&b.score.objective));
    rows.dedup_by(|a, b| a.layout == b.layout);
    Ok(rows)
}
