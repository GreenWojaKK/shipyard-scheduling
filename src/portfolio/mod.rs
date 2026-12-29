mod finish;
mod handoff;
mod high_demand;
mod low_demand;
mod moderate_demand;
pub mod runner;
mod scout;
mod very_high_demand;
use crate::{
    selector::{Portfolio, Strategy},
    worker::*,
};
use anyhow::Result;
use handoff::Link;
use scout::Scouting;

struct Composition {
    workers: [WorkerConfig; 4],
    links: &'static [Link],
    scouting: Option<Scouting>,
    reserve: f64,
    finish: fn(&mut Worker, Budget) -> Result<()>,
}

fn workers(seed: u64, strategy: Option<Strategy>) -> [WorkerConfig; 4] {
    std::array::from_fn(|id| WorkerConfig::new(id, seed, strategy))
}

fn configure(portfolio: Portfolio, seed: u64, seconds: f64, timed: bool, sat: bool) -> Composition {
    match portfolio {
        Portfolio::LowDemand => low_demand::configure(seed),
        Portfolio::ModerateDemand => moderate_demand::configure(seed, seconds),
        Portfolio::HighDemand => high_demand::configure(seed, sat),
        Portfolio::VeryHighDemand => very_high_demand::configure(seed, seconds, timed),
    }
}

#[cfg(test)]
mod tests {
    use super::{configure, Portfolio};
    fn workers(portfolio: Portfolio, seed: u64, seconds: f64) -> [super::WorkerConfig; 4] {
        configure(portfolio, seed, seconds, true, true).workers
    }

    #[test]
    fn lr_settings_follow_worker_settings() {
        for portfolio in [Portfolio::ModerateDemand, Portfolio::HighDemand] {
            let configs = workers(portfolio, 0, 60.);
            assert_eq!(configs[0].lr.iterations, 100);
            assert_eq!(configs[0].lr.bucket_cycle, &[5, 0, 3]);
            assert_eq!(configs[2].lr.iterations, 300);
            assert!(configs[2].lr.bucket_cycle.is_empty());
        }
        let high = workers(Portfolio::HighDemand, 0, 60.);
        assert_eq!(high[0].lr.budget_share, Some(0.8));
        assert_eq!(high[2].lr.budget_share, Some(0.35));
        assert_eq!(high[3].lr.budget_share, Some(0.15));

        let heavy = workers(Portfolio::VeryHighDemand, 0, 60.);
        assert!(heavy[..3].iter().all(|cfg| cfg.lr.reduce_capacity));
        assert!(!heavy[3].lr.reduce_capacity);
    }
}
