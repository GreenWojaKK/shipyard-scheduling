use crate::{
    cpsat::Sat,
    model::*,
    placement::{self, engine::Engine, Request},
    portfolio::config::{Role, WorkerConfig},
    scheduling::{retime, Timing},
    selector::{self, Strategy},
};
use anyhow::{Context, Result};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use std::{
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub struct Limit {
    pub until: Option<Instant>,
    pub steps: usize,
}
impl Limit {
    pub fn remaining(&self) -> f64 {
        self.until.map_or(f64::INFINITY, |d| {
            d.saturating_duration_since(Instant::now()).as_secs_f64()
        })
    }
    pub fn fraction(self, done: usize, f: f64) -> Self {
        let now = Instant::now();
        Self {
            until: self
                .until
                .map(|d| now + d.saturating_duration_since(now).mul_f64(f)),
            steps: if self.until.is_some() {
                usize::MAX
            } else {
                done + (self.steps.saturating_sub(done) as f64 * f).round() as usize
            },
        }
    }
    pub fn expired(self, done: usize) -> bool {
        done >= self.steps || self.until.is_some_and(|d| Instant::now() >= d)
    }
    pub fn from_options(seconds: f64, steps: Option<usize>) -> Self {
        if let Some(k) = steps {
            Self {
                steps: k,
                until: None,
            }
        } else {
            Self {
                steps: usize::MAX,
                until: Some(Instant::now() + Duration::from_secs_f64(seconds)),
            }
        }
    }
}
#[derive(Debug, Serialize, Clone)]
pub struct Stage {
    pub name: &'static str,
    pub step: usize,
    pub objective: f64,
}
#[derive(Debug, Serialize, Clone)]
pub struct Trace {
    pub config: WorkerConfig,
    pub strategy: Strategy,
    pub pressure: f64,
    pub steps: usize,
    pub lr_rounds: usize,
    pub restarts: usize,
    pub received: bool,
    pub stages: Vec<Stage>,
    pub best_stage: &'static str,
    pub score: Score,
}
#[derive(Clone)]
pub struct Handoff {
    pub candidate: Candidate,
    pub plan: Option<Plan>,
}

pub struct Worker<'a> {
    pub p: &'a Prepared<'a>,
    pub engine: Engine,
    pub rng: ChaCha8Rng,
    pub alpha: Vec<f64>,
    pub best: Candidate,
    pub trace: Trace,
    pub sat: Option<&'a Sat>,
    pub incumbent_tx: Option<Sender<Handoff>>,
    pub plan_tx: Option<Sender<Handoff>>,
    pub incoming: Option<Handoff>,
}
impl<'a> Worker<'a> {
    pub fn start(
        p: &'a Prepared<'a>,
        cfg: WorkerConfig,
        sat: Option<&'a Sat>,
        incoming: Option<Handoff>,
    ) -> Result<Self> {
        let mut engine = p.engine.clone();
        let mut rng = ChaCha8Rng::seed_from_u64(cfg.seed);
        let order = placement::order::order(p, 0, &mut rng);
        let probe = if let Some(h) = &incoming {
            h.candidate.layout.clone()
        } else {
            placement::construct(
                p,
                &mut engine,
                Request {
                    order: &order,
                    fixed: None,
                    plan: None,
                    lock_bays: false,
                    enforce_start_floor: false,
                    fast: false,
                    base_top_k: cfg.base_top_k,
                    deadline: None,
                    fixed_width: true,
                },
            )
            .or_else(|| {
                placement::construct(
                    p,
                    &mut engine,
                    Request {
                        order: &order,
                        fixed: None,
                        plan: None,
                        lock_bays: false,
                        enforce_start_floor: false,
                        fast: true,
                        base_top_k: 1,
                        deadline: None,
                        fixed_width: true,
                    },
                )
            })
            .context("initial placement failed")?
        };
        let (alpha, pressure) = selector::measure(p, &probe, cfg.capacity_scale);
        let strategy =
            selector::select_strategy(p.demand_ratio, pressure, cfg.forced, cfg.ignore_pressure);
        let (layout, _) = retime(p, &mut engine, probe, Timing::Earliest)?;
        let best = p.candidate(layout);
        let trace = Trace {
            strategy,
            config: cfg,
            pressure,
            steps: 0,
            lr_rounds: 0,
            restarts: 0,
            received: incoming.is_some(),
            stages: vec![],
            best_stage: if incoming.is_some() {
                "handoff"
            } else {
                "probe"
            },
            score: best.score.clone(),
        };
        Ok(Self {
            p,
            engine,
            rng,
            alpha,
            best,
            trace,
            sat,
            incumbent_tx: None,
            plan_tx: None,
            incoming,
        })
    }
    pub fn progress(&mut self, stage: &'static str) {
        self.trace.stages.push(Stage {
            name: stage,
            step: self.trace.steps,
            objective: self.best.score.objective,
        });
    }
    pub fn available(&self, l: Limit) -> bool {
        !l.expired(self.trace.steps)
    }
    pub fn fraction(&self, l: Limit, f: f64) -> Limit {
        l.fraction(self.trace.steps, f)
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
        let (l, _) = retime(self.p, &mut self.engine, a, Timing::Earliest).ok()?;
        Some(self.p.candidate(l))
    }
    pub fn insert(
        &mut self,
        limit: Limit,
        ids: &[usize],
        base: Option<&[Assignment]>,
        plan: Option<&Plan>,
        lock: bool,
    ) -> Option<Layout> {
        if !self.available(limit) {
            return None;
        }
        self.trace.steps += 1;
        placement::construct(
            self.p,
            &mut self.engine,
            Request {
                order: ids,
                fixed: base,
                plan,
                lock_bays: lock,
                enforce_start_floor: self.trace.strategy == Strategy::Heavy
                    || matches!(
                        self.trace.config.role,
                        Role::PlanProducer | Role::RebuildThenLns
                    ),
                fast: false,
                base_top_k: self.trace.config.base_top_k,
                deadline: limit.until,
                fixed_width: limit.until.is_none(),
            },
        )
    }
    pub fn reinsert(
        &mut self,
        l: Limit,
        ids: &[usize],
        base: &[Assignment],
        moves: &[(usize, usize)],
    ) -> Option<Candidate> {
        let mut plan = Plan::new(base.len());
        for &(i, j) in moves {
            plan.bay[i] = j as i32;
        }
        let a = self.insert(
            l,
            ids,
            Some(base),
            (!moves.is_empty()).then_some(&plan),
            true,
        )?;
        self.evaluate(a)
    }
}
