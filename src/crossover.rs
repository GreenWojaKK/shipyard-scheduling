//! Adapter for the controlled factorial experiment. Layouts use prefix-local IDs.
use crate::{
    geometry::CollisionCache,
    model::{Assignment, Instance, Layout, Operations, Score},
    placement::{self, PlacementRequest},
    planning::{self, LrInput},
    prepare::{prepare, Prepared},
    scheduling::{retime, Timing},
    search::lns,
    selector::Strategy,
    worker::{Budget, Handoff, Worker, WorkerConfig},
};
use anyhow::{Context, Result};
use std::time::Instant;

pub struct Stage<'a>(Prepared<'a>);

#[derive(Default)]
pub struct Cache(CollisionCache);

impl<'a> Stage<'a> {
    pub fn new(data: &'a Instance) -> Result<Self> {
        prepare(data).map(Self)
    }

    pub fn subset<'b>(&self, data: &'b Instance, order: &[usize]) -> Stage<'b> {
        Stage(self.0.subset(data, order))
    }

    pub fn global_lr(&self, seed: u64, deadline: Instant) -> Result<Vec<i64>> {
        let p = &self.0;
        let cfg = WorkerConfig::new(0, seed, Some(Strategy::Expanding));
        let w = Worker::start(p, cfg, None, None)?;
        let input = LrInput {
            capacity_ratio: &w.capacity_ratio,
            price: &vec![0.; p.blocks.len()],
            prox: None,
            iterations: cfg.lr.iterations,
            deadline: Some(deadline),
        };
        Ok(planning::lr(p, input, &mut Vec::new())
            .context("no LR plan")?
            .start)
    }

    pub fn sequential(&self, cache: &mut Cache, mut base: Layout) -> Result<Layout> {
        let p = &self.0;
        let ids: Vec<_> = (base.len()..p.blocks.len()).collect();
        base.resize(p.blocks.len(), Assignment::default());
        let req = PlacementRequest {
            fixed: Some(&base),
            ..PlacementRequest::new(&ids, WorkerConfig::new(0, 0, None).top_k)
        };
        let layout = placement::construct(p, &mut cache.0, req).context("insertion failed")?;
        Ok(retime(p, &mut cache.0, layout, Timing::Earliest)?.0)
    }

    pub fn lns(
        &self,
        cache: &mut Cache,
        layout: Layout,
        worker: usize,
        seed: u64,
        deadline: Instant,
    ) -> Result<Layout> {
        let cfg = WorkerConfig::new(worker, seed, Some(Strategy::Expanding));
        let initial = Handoff {
            candidate: self.0.candidate(layout),
            plan: None,
        };
        // Use the exact incoming placement. Reinsertions retain normal LNS retiming.
        let mut w = Worker::start_with_timing(&self.0, cfg, None, Some(initial), Timing::Keep)?;
        std::mem::swap(&mut cache.0, &mut w.cache);
        let budget = Budget {
            until: Some(deadline),
            steps: usize::MAX,
        };
        lns::run(&mut w, budget, lns::Mode::Standard);
        cache.0 = w.cache;
        Ok(w.best.layout)
    }

    pub fn score(&self, layout: &[Assignment]) -> Score {
        assert_eq!(layout.len(), self.0.blocks.len());
        self.0.score(layout)
    }

    pub fn operations(&self, layout: Layout) -> Result<Operations> {
        Ok(retime(
            &self.0,
            &mut CollisionCache::default(),
            layout,
            Timing::Keep,
        )?
        .1)
    }
}
