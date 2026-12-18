//! Block placement and crane scheduling.
mod cpsat;
mod geometry;
pub mod model;
mod native;
mod placement;
mod planning;
mod portfolio;
mod scheduling;
mod search;
pub mod selector;
mod strategies;
mod worker;
use anyhow::{ensure, Result};
use model::*;
use selector::{Portfolio, Strategy};
use serde::Serialize;
use std::time::Instant;
use worker::{Limit, Trace, Worker};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum CpSat {
    #[default]
    Auto,
    Required,
    Off,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub strategy: Option<Strategy>,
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
            strategy: None,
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
    ensure!(
        opts.workers == 1 || opts.strategy.is_none(),
        "a forced strategy is for a single worker"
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
    let p = geometry::prepare::prepare(instance)?;
    let (sat, warning) = match opts.cpsat {
        CpSat::Off => (None, None),
        mode => match cpsat::Sat::load() {
            Ok(s) => (Some(s), None),
            Err(e) if mode == CpSat::Auto => (None, Some(e.to_string())),
            Err(e) => return Err(e),
        },
    };
    let limit = Limit::from_options(opts.seconds, opts.steps);
    let portfolio = (opts.workers == 4).then(|| {
        opts.portfolio
            .unwrap_or_else(|| selector::select_portfolio(p.demand_ratio))
    });
    let (best, traces, winner) = if let Some(portfolio) = portfolio {
        portfolio::runner::run(&p, opts, limit, portfolio, sat.as_ref())?
    } else {
        let mut config = portfolio::config::WorkerConfig::new(0, opts.seed, opts.strategy);
        config.lr_rounds = opts.lr_rounds;
        let mut w = Worker::start(&p, config, sat.as_ref(), None)?;
        strategies::run(&mut w, limit)?;
        (w.best, vec![w.trace], 0)
    };
    let (_, operations) = scheduling::retime(
        &p,
        &mut p.engine.clone(),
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
