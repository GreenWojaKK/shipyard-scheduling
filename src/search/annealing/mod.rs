//! Simulated annealing adapted from tishii24/ogc2026, commit c1a7c29.
//! Copyright (c) 2026 Tatsuya Ishii. MIT license in this directory.
mod collision;
mod insert;
mod neighbors;
mod objective;
mod params;
mod placement_scan;
mod precompute;
mod random;
#[cfg(feature = "l2o")]
pub mod ranking;
mod reconstruct;
#[cfg(feature = "l2o")]
pub mod replay;
#[cfg(feature = "l2o")]
mod sampling;
use crate::model::{Assignment, Bay, Block, Instance as Problem, Layout, Shape as Orientation};
use crate::worker::AnnealingStats;
use crate::worker::Budget;
use anyhow::{Context, Result};
use neighbors::NeighborKind;
use params::{InsertAnchor, INSERT, RECONSTRUCT};
use precompute::Precompute;
use random::{RandPcg64Mcg, Random};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Instant,
};

const INF: i64 = 1 << 40;
const EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "l2o", derive(serde::Serialize, serde::Deserialize))]
struct ScheduledBlock {
    block_id: usize,
    bay_id: usize,
    orient_idx: usize,
    x: i64,
    y: i64,
    entry_time: i64,
    exit_time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Boundsi {
    min_x: i64,
    max_x: i64,
    min_y: i64,
    max_y: i64,
}

#[derive(Clone, Copy, Debug)]
struct Boundsf {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

#[derive(Clone, Copy, Debug)]
struct Pointf {
    x: f64,
    y: f64,
}

/// Geometry and collision tables are indexed by original block ID across all horizons.
pub(crate) struct Annealing<'a> {
    #[cfg(feature = "l2o")]
    pub(crate) policy: Option<ranking::Policy>,
    problem: &'a Problem,
    pre: Precompute,
    #[cfg(feature = "l2o")]
    samples: Option<Mutex<Vec<sampling::Reservoir>>>,
}

#[derive(Clone)]
struct State {
    schedule: Vec<ScheduledBlock>,
    score: f64,
}

impl State {
    fn from_layout(ids: &[usize], layout: &Layout, score: f64) -> Self {
        let schedule = ids
            .iter()
            .zip(layout)
            .map(|(&block_id, a)| ScheduledBlock {
                block_id,
                bay_id: a.bay,
                orient_idx: a.orientation,
                x: a.x,
                y: a.y,
                entry_time: a.entry,
                exit_time: a.exit,
            })
            .collect();
        Self { schedule, score }
    }

    fn restore(self, rank: &[usize]) -> Layout {
        let mut layout = vec![Assignment::default(); self.schedule.len()];
        for b in self.schedule {
            layout[rank[b.block_id]] = Assignment {
                bay: b.bay_id,
                orientation: b.orient_idx,
                x: b.x,
                y: b.y,
                entry: b.entry_time,
                exit: b.exit_time,
            };
        }
        layout
    }
}

struct Shared {
    best: Mutex<(u64, State)>,
    stop: AtomicBool,
    gap: f64,
}

impl Shared {
    fn offer(&self, candidate: &State) {
        let mut best = self.best.lock().unwrap();
        if candidate.score + EPS < best.1.score {
            best.0 += 1;
            best.1.clone_from(candidate);
            if candidate.score <= EPS {
                self.stop.store(true, Ordering::Relaxed);
            }
        }
    }
}

struct Chain {
    #[cfg(feature = "l2o")]
    removal_rng: RandPcg64Mcg,
    #[cfg(feature = "l2o")]
    sampler: Option<sampling::Reservoir>,
    current: State,
    best: State,
    imported: Option<u64>,
    rng: RandPcg64Mcg,
    anchor: InsertAnchor,
    stats: AnnealingStats,
}

const EXCHANGE: usize = 2000;

impl Chain {
    fn exchange(&mut self, shared: &Shared) {
        let best = shared.best.lock().unwrap();
        if self.imported != Some(best.0) && best.1.score + shared.gap + EPS < self.current.score {
            self.current.clone_from(&best.1);
            self.imported = Some(best.0);
            self.stats.imports += 1;
        }
    }

    fn advance(&mut self, phase: &Phase<'_>, until_step: usize) {
        let shared = &phase.shared;
        while self.stats.iterations < until_step && !shared.stop.load(Ordering::Relaxed) {
            let progress = if let Some(end) = phase.limit.until {
                let now = Instant::now();
                if now >= end {
                    break;
                }
                now.duration_since(phase.start).as_secs_f64()
                    / end
                        .saturating_duration_since(phase.start)
                        .as_secs_f64()
                        .max(1e-4)
            } else {
                self.stats.iterations as f64 / phase.limit.steps.max(1) as f64
            };
            self.stats.iterations += 1;
            if self.stats.iterations.is_multiple_of(EXCHANGE) {
                self.exchange(shared);
            }
            let temperature = phase.temperature * 0.1_f64.powf(progress);
            let threshold = self.current.score - temperature * self.rng.next_f64().ln();
            let kind = neighbors::sample_neighbor(&mut self.rng, &[0.2, 1., 0.2, 0.2]);
            self.stats.selected[kind.index()] += 1;
            #[cfg(feature = "l2o")]
            let before = (self.sampler.is_some() && matches!(kind, NeighborKind::LargeReconstruct))
                .then(|| self.rng.clone());
            let candidate = phase.propose(self, kind, threshold);
            #[cfg(feature = "l2o")]
            if let Some(mut sampler) = self.sampler.take() {
                if let Some(rng) = before {
                    sampler.observe(
                        self,
                        phase,
                        progress,
                        temperature,
                        threshold,
                        rng,
                        candidate.as_ref(),
                    );
                }
                sampler.track(self, threshold, candidate.as_ref());
                self.sampler = Some(sampler);
            }
            let Some(candidate) = candidate else {
                continue;
            };
            if candidate.score > threshold {
                continue;
            }
            self.stats.accepted += 1;
            self.current = candidate;
            if self.current.score + EPS < self.best.score {
                self.best.clone_from(&self.current);
                if phase.limit.until.is_some() {
                    shared.offer(&self.best);
                }
                if self.best.score <= EPS {
                    break;
                }
            }
        }
    }
}

struct Phase<'a> {
    engine: &'a Annealing<'a>,
    shared: Shared,
    w2: f64,
    start: Instant,
    limit: Budget,
    temperature: f64,
}

impl Phase<'_> {
    fn propose(&self, chain: &mut Chain, kind: NeighborKind, threshold: f64) -> Option<State> {
        let problem = self.engine.problem;
        let pre = &self.engine.pre;
        let schedule = &chain.current.schedule;
        let rng = &mut chain.rng;
        let anchor = chain.anchor;
        let schedule = match kind {
            #[cfg(feature = "l2o")]
            NeighborKind::LargeReconstruct if self.engine.policy.is_some() => {
                let k = reconstruct::sample_removed_count(rng, &RECONSTRUCT).min(schedule.len());
                let first = reconstruct::choose_removed_blocks(
                    problem,
                    pre,
                    schedule,
                    k,
                    self.w2,
                    rng,
                    &RECONSTRUCT,
                )?;
                let mut sets = [first, Vec::new(), Vec::new(), Vec::new()];
                for set in &mut sets[1..] {
                    *set = reconstruct::choose_removed_blocks(
                        problem,
                        pre,
                        schedule,
                        k,
                        self.w2,
                        &mut chain.removal_rng,
                        &RECONSTRUCT,
                    )?;
                }
                let (chosen, cost) = self
                    .engine
                    .policy
                    .as_ref()?
                    .choose(problem, schedule, &sets);
                chain.stats.ranked += 1;
                chain.stats.changed_removal += usize::from(chosen != 0);
                chain.stats.differs_from_cost += usize::from(chosen != cost);
                let order = &mut sets[chosen];
                reconstruct::sample_order(problem, pre, schedule, order, rng, &RECONSTRUCT);
                reconstruct::reinsert(
                    problem, pre, schedule, order, rng, threshold, &INSERT, anchor, self.w2,
                )
            }
            NeighborKind::LargeReconstruct => reconstruct::try_large_reconstruct(
                problem,
                pre,
                schedule,
                rng,
                threshold,
                &RECONSTRUCT,
                &INSERT,
                anchor,
                self.w2,
            ),
            NeighborKind::Shift => {
                let anchor = insert::sample_insert_anchor(rng, &INSERT, anchor);
                neighbors::try_shift_neighbor(
                    problem,
                    pre,
                    schedule,
                    rng,
                    anchor,
                    &params::ShiftNeighborParams { dy_range: (-5, 0) },
                )
            }
            NeighborKind::Move => {
                let anchor = insert::sample_insert_anchor(rng, &INSERT, anchor);
                neighbors::try_move_neighbor(problem, pre, schedule, rng, &INSERT, anchor, self.w2)
            }
            NeighborKind::Rotate => {
                let anchor = insert::sample_insert_anchor(rng, &INSERT, anchor);
                neighbors::try_rotate_neighbor(
                    problem,
                    pre,
                    schedule,
                    rng,
                    anchor,
                    &params::RotateNeighborParams { dy_range: (-2, 2) },
                )
            }
        }?;
        let score = objective::score_schedule(problem, pre, &schedule, self.w2);
        Some(State { schedule, score })
    }
}

impl<'a> Annealing<'a> {
    pub(crate) fn new(problem: &'a Problem, scale: &[f64]) -> Self {
        Self {
            problem,
            pre: Precompute::build(problem, scale),
            #[cfg(feature = "l2o")]
            policy: None,
            #[cfg(feature = "l2o")]
            samples: None,
        }
    }

    pub(crate) fn areas(&self) -> &[f64] {
        &self.pre.max_footprint_area
    }

    pub(crate) fn improve(
        &self,
        ids: &[usize],
        input: &[(Layout, f64)],
        seed: u64,
        limit: Budget,
    ) -> Result<Vec<(Layout, AnnealingStats)>> {
        let mut rank = vec![usize::MAX; self.problem.blocks.len()];
        for (i, &id) in ids.iter().enumerate() {
            rank[id] = i;
        }
        let mut chains: Vec<_> = input
            .iter()
            .enumerate()
            .map(|(i, (layout, score))| {
                let current = State::from_layout(ids, layout, *score);
                Chain {
                    #[cfg(feature = "l2o")]
                    removal_rng: RandPcg64Mcg::new(
                        seed.wrapping_add(i as u64) ^ 0x2fa5_942a_abcd_c188,
                    ),
                    #[cfg(feature = "l2o")]
                    sampler: self.samples.as_ref().map(|_| {
                        sampling::Reservoir::new(i, seed, ids.len(), self.problem.blocks.len())
                    }),
                    best: current.clone(),
                    current,
                    imported: None,
                    rng: RandPcg64Mcg::new(seed.wrapping_add(i as u64)),
                    anchor: params::ANCHORS[i],
                    stats: AnnealingStats::default(),
                }
            })
            .collect();
        let best = chains
            .iter()
            .min_by(|a, b| a.best.score.total_cmp(&b.best.score))
            .context("no SA workers")?
            .best
            .clone();
        let w = &self.problem.weights;
        let phase = Phase {
            engine: self,
            w2: if ids.len() == self.problem.blocks.len() {
                w.w2
            } else {
                0.
            },
            temperature: 0.2 * best.score / ids.len() as f64,
            shared: Shared {
                stop: AtomicBool::new(best.score <= EPS),
                best: Mutex::new((0, best)),
                gap: (10. * w.w1).min(500. * w.w3),
            },
            start: Instant::now(),
            limit,
        };
        // Fixed work publishes in worker order immediately before each exchange.
        // Timed searches publish improvements as they occur.
        let mut until_step = if limit.until.is_some() {
            usize::MAX
        } else {
            limit.steps.min(EXCHANGE - 1)
        };
        while until_step > 0 && !phase.shared.stop.load(Ordering::Relaxed) {
            if chains.len() == 1 {
                chains[0].advance(&phase, until_step);
            } else {
                std::thread::scope(|scope| {
                    let handles: Vec<_> = chains
                        .iter_mut()
                        .map(|chain| scope.spawn(|| chain.advance(&phase, until_step)))
                        .collect();
                    for h in handles {
                        h.join()
                            .map_err(|_| anyhow::anyhow!("SA worker panicked"))?;
                    }
                    Ok::<_, anyhow::Error>(())
                })?;
            }
            if until_step >= limit.steps {
                break;
            }
            for chain in &chains {
                phase.shared.offer(&chain.best);
            }
            until_step = until_step.saturating_add(EXCHANGE).min(limit.steps);
        }
        #[cfg(feature = "l2o")]
        if let Some(samples) = &self.samples {
            samples
                .lock()
                .unwrap()
                .extend(chains.iter_mut().filter_map(|c| c.sampler.take()));
        }
        Ok(chains
            .into_iter()
            .map(|c| (c.best.restore(&rank), c.stats))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchange_requires_a_new_revision_and_a_sufficient_gap() {
        let state = |score| State {
            schedule: Vec::new(),
            score,
        };
        let shared = Shared {
            best: Mutex::new((0, state(30.))),
            gap: 10.,
            stop: AtomicBool::new(false),
        };
        let mut chain = Chain {
            #[cfg(feature = "l2o")]
            removal_rng: RandPcg64Mcg::new(11),
            #[cfg(feature = "l2o")]
            sampler: None,
            best: state(35.),
            current: state(40.),
            rng: RandPcg64Mcg::new(7),
            anchor: params::ANCHORS[0],
            imported: None,
            stats: AnnealingStats::default(),
        };
        chain.exchange(&shared);
        assert_eq!(chain.stats.imports, 0);
        chain.current = state(41.);
        chain.exchange(&shared);
        assert_eq!(chain.current.score, 30.);
        assert_eq!(chain.best.score, 35.);
        chain.current = state(41.);
        chain.exchange(&shared);
        assert_eq!(chain.current.score, 41.);
        shared.offer(&state(15.));
        chain.exchange(&shared);
        assert_eq!(chain.current.score, 15.);
        assert_eq!(chain.stats.imports, 2);
    }
}
