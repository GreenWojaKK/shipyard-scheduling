use crate::prepare::Prepared;
mod budget;
mod config;
mod trace;
use crate::{
    cpsat::CpSatSolver,
    geometry::CollisionCache,
    model::*,
    placement::{self, BayPolicy, PlacementRequest},
    scheduling::{retime, Timing},
    selector::{self, Strategy},
};
use anyhow::{Context, Result};
pub use budget::Budget;
pub use config::*;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::sync::mpsc::Sender;
pub use trace::{AnnealingStats, Horizon, Stage, Trace};

#[derive(Clone)]
pub struct Handoff {
    pub candidate: Candidate,
    pub plan: Option<Plan>,
}

pub struct PlanSender {
    pub after_round: usize,
    pub tx: Sender<Handoff>,
}

pub struct Worker<'a> {
    pub problem: &'a Prepared<'a>,
    pub config: WorkerConfig,
    pub strategy: Strategy,
    pub pressure: f64,
    pub steps: usize,
    pub cache: CollisionCache,
    pub rng: ChaCha8Rng,
    pub capacity_ratio: Vec<f64>,
    pub best: Candidate,
    pub trace: Trace,
    pub sat: Option<&'a CpSatSolver>,
    pub incumbent_tx: Option<Sender<Handoff>>,
    pub plan_tx: Option<PlanSender>,
    pub incoming: Option<Handoff>,
}
impl<'a> Worker<'a> {
    pub fn start(
        p: &'a Prepared<'a>,
        cfg: WorkerConfig,
        sat: Option<&'a CpSatSolver>,
        incoming: Option<Handoff>,
    ) -> Result<Self> {
        Self::start_with_timing(p, cfg, sat, incoming, Timing::Earliest)
    }

    pub(crate) fn start_with_timing(
        p: &'a Prepared<'a>,
        cfg: WorkerConfig,
        sat: Option<&'a CpSatSolver>,
        incoming: Option<Handoff>,
        timing: Timing,
    ) -> Result<Self> {
        let mut cache = CollisionCache::default();
        let mut rng = ChaCha8Rng::seed_from_u64(cfg.seed);
        let probe = if let Some(h) = &incoming {
            h.candidate.layout.clone()
        } else {
            let order = placement::order::order(p, 0, &mut rng);
            placement::construct(p, &mut cache, PlacementRequest::new(&order, cfg.top_k))
                .or_else(|| {
                    placement::construct(
                        p,
                        &mut cache,
                        PlacementRequest {
                            fast: true,
                            ..PlacementRequest::new(&order, 1)
                        },
                    )
                })
                .context("initial placement failed")?
        };
        let (capacity_ratio, pressure) = selector::estimate_capacity(p, &probe, cfg.capacity_scale);
        let strategy =
            selector::select_strategy(p.demand_ratio, pressure, cfg.strategy, cfg.ignore_pressure);
        let (layout, _) = retime(p, &mut cache, probe, timing)?;
        let best = p.candidate(layout);
        let trace = Trace {
            strategy,
            config: cfg.into(),
            pressure,
            steps: 0,
            lr_rounds: 0,
            restarts: 0,
            received: incoming.is_some(),
            stages: vec![],
            admission_order: vec![],
            plan_seconds: None,
            search_seconds: None,
            horizons: vec![],
            best_stage: if incoming.is_some() {
                "handoff"
            } else {
                "probe"
            },
            score: best.score.clone(),
        };
        Ok(Self {
            problem: p,
            config: cfg,
            strategy,
            pressure,
            steps: 0,
            cache,
            rng,
            capacity_ratio,
            best,
            trace,
            sat,
            incumbent_tx: None,
            plan_tx: None,
            incoming,
        })
    }

    pub fn finish(mut self) -> (Candidate, Trace) {
        self.trace.steps = self.steps;
        (self.best, self.trace)
    }

    pub fn progress(&mut self, stage: &'static str) {
        self.trace.stages.push(Stage {
            name: stage,
            step: self.steps,
            objective: self.best.score.objective,
        });
    }

    pub fn available(&self, l: Budget) -> bool {
        !l.expired(self.steps)
    }

    pub fn fraction(&self, l: Budget, f: f64) -> Budget {
        l.fraction(self.steps, f)
    }

    pub fn offer(&mut self, c: &Candidate, stage: &'static str) {
        if c.score.objective < self.best.score.objective {
            self.best = c.clone();
            self.trace.score = c.score.clone();
            self.trace.best_stage = stage;
            self.send_incumbent();
        }
    }

    pub fn send_incumbent(&self) {
        if let Some(tx) = &self.incumbent_tx {
            let _ = tx.send(Handoff {
                candidate: self.best.clone(),
                plan: None,
            });
        }
    }

    pub fn evaluate(&mut self, a: Layout) -> Option<Candidate> {
        let (l, _) = retime(self.problem, &mut self.cache, a, Timing::Earliest).ok()?;
        Some(self.problem.candidate(l))
    }

    pub fn insert(&mut self, limit: Budget, mut req: PlacementRequest<'_>) -> Option<Layout> {
        if !self.available(limit) {
            return None;
        }
        self.steps += 1;
        req.deadline = limit.until;
        placement::construct(self.problem, &mut self.cache, req)
    }

    pub fn reinsert(
        &mut self,
        l: Budget,
        ids: &[usize],
        base: &[Assignment],
        moves: &[(usize, usize)],
    ) -> Option<Candidate> {
        let request = PlacementRequest {
            fixed: Some(base),
            bays: if moves.is_empty() {
                BayPolicy::Free
            } else {
                BayPolicy::Fixed(moves)
            },
            ..PlacementRequest::new(ids, self.config.top_k)
        };
        let a = self.insert(l, request)?;
        self.evaluate(a)
    }
}
