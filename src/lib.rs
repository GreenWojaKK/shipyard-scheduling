//! Block placement and crane scheduling.
mod cpsat;
#[cfg(feature = "crossover")]
pub mod crossover;
mod geometry;
pub mod model;
mod native;
mod placement;
mod planning;
mod portfolio;
mod prepare;
mod scheduling;
mod search;
#[cfg(feature = "l2o")]
pub use search::annealing::{ranking, replay};
pub mod selector;
mod strategies;
mod worker;
use anyhow::{ensure, Result};
use model::*;
use selector::{Portfolio, Strategy};
use serde::Serialize;
use std::time::Instant;
use worker::{Budget, Trace, Worker, WorkerConfig};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum CpSat {
    #[default]
    Auto,
    Required,
    Off,
}

#[derive(Clone, Debug)]
pub struct Options {
    #[cfg(feature = "l2o")]
    pub removal: ranking::Removal,
    #[cfg(feature = "l2o")]
    pub snapshots: Option<std::path::PathBuf>,
    pub strategy: Option<Strategy>,
    pub plan_seconds: Option<f64>,
    pub horizon_size: Option<usize>,
    pub portfolio: Option<Portfolio>,
    pub workers: usize,
    pub seconds: f64,
    pub steps: Option<usize>,
    pub seed: u64,
    pub cpsat: CpSat,
    pub lr_rounds: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            #[cfg(feature = "l2o")]
            removal: Default::default(),
            #[cfg(feature = "l2o")]
            snapshots: None,
            strategy: None,
            plan_seconds: None,
            horizon_size: None,
            portfolio: None,
            workers: 1,
            seconds: 60.,
            steps: None,
            seed: 0,
            cpsat: CpSat::Auto,
            lr_rounds: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Solution {
    pub operations: Operations,
    pub score: Score,
    pub demand_ratio: f64,
    pub portfolio: Option<Portfolio>,
    pub winner: usize,
    pub workers: Vec<Trace>,
    pub elapsed_seconds: f64,
    pub cpsat_available: bool,
    pub cpsat_warning: Option<String>,
}

pub fn solve(instance: &Instance, opts: &Options) -> Result<Solution> {
    ensure!(
        opts.seconds > 0. && opts.seconds.is_finite() && opts.seconds <= 31536000.,
        "invalid time budget"
    );
    ensure!(
        matches!(opts.workers, 1 | 4),
        "choose 1 worker or 4 portfolio workers"
    );
    let expanding = opts.strategy == Some(Strategy::Expanding);
    #[cfg(feature = "l2o")]
    ensure!(
        opts.snapshots.is_none() || expanding,
        "snapshots require expanding"
    );
    #[cfg(feature = "l2o")]
    ensure!(
        matches!(opts.removal, ranking::Removal::Original)
            || (expanding && opts.snapshots.is_none()),
        "removal ranking requires expanding without snapshots"
    );
    ensure!(
        opts.plan_seconds
            .is_none_or(|t| expanding && opts.steps.is_none() && t > 0. && t <= 31536000.),
        "--plan-seconds requires timed expanding and a positive budget of at most one year"
    );
    ensure!(
        opts.workers == 1 || opts.strategy.is_none() || expanding,
        "only expanding can be forced with four workers"
    );
    ensure!(
        opts.horizon_size.is_none() || (expanding && opts.horizon_size != Some(0)),
        "--horizon-size requires --strategy expanding and a positive size"
    );
    ensure!(
        !expanding || opts.portfolio.is_none(),
        "expanding cannot be combined with a demand portfolio"
    );
    ensure!(
        opts.workers == 4 || opts.portfolio.is_none(),
        "a portfolio requires 4 workers"
    );
    ensure!(
        opts.lr_rounds.is_none() || opts.strategy == Some(Strategy::Medium),
        "--lr-rounds requires --strategy medium"
    );
    let now = Instant::now();
    let normalized;
    let instance = if expanding {
        normalized = prepare::anchored(instance)?;
        &normalized
    } else {
        instance
    };
    let p = prepare::prepare(instance)?;
    let (sat, warning) = match opts.cpsat {
        CpSat::Off => (None, None),
        mode => match cpsat::CpSatSolver::load() {
            Ok(s) => (Some(s), None),
            Err(e) if mode == CpSat::Auto => (None, Some(e.to_string())),
            Err(e) => return Err(e),
        },
    };
    let limit = Budget::from_options(opts.seconds, opts.steps);
    let portfolio = (opts.workers == 4 && !expanding).then(|| {
        opts.portfolio
            .unwrap_or_else(|| selector::select_portfolio(p.demand_ratio))
    });
    let (best, traces, winner) = if expanding {
        strategies::expanding::run(&p, opts, limit)?
    } else if let Some(portfolio) = portfolio {
        portfolio::runner::run(&p, opts, limit, portfolio, sat.as_ref())?
    } else {
        let mut config = WorkerConfig::new(0, opts.seed, opts.strategy);
        config.lr.rounds = opts.lr_rounds;
        let mut w = Worker::start(&p, config, sat.as_ref(), None)?;
        strategies::run(&mut w, limit)?;
        let (best, trace) = w.finish();
        (best, vec![trace], 0)
    };
    let (_, operations) = scheduling::retime(
        &p,
        &mut geometry::CollisionCache::default(),
        best.layout,
        scheduling::Timing::Keep,
    )?;
    Ok(Solution {
        operations,
        score: best.score,
        demand_ratio: p.demand_ratio,
        portfolio,
        winner,
        workers: traces,
        elapsed_seconds: now.elapsed().as_secs_f64(),
        cpsat_available: sat.is_some(),
        cpsat_warning: warning,
    })
}
