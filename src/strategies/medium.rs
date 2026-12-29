use crate::{
    search::{
        lr::{self, RestartPolicy},
        multi_start,
    },
    selector,
    worker::*,
};
use anyhow::Result;

pub fn run(w: &mut Worker, l: Budget) -> Result<()> {
    let cfg = w.config.lr;
    let default_share = if selector::congested(w.problem.demand_ratio, w.pressure) {
        0.35
    } else {
        0.5
    };
    let end = if cfg.rounds.is_some() || cfg.after == AfterLr::Stop {
        l
    } else {
        w.fraction(l, cfg.budget_share.unwrap_or(default_share))
    };
    lr::run(w, end, cfg, RestartPolicy::StopOnStall);
    if cfg.after == AfterLr::Stop {
        return Ok(());
    }
    if w.config.multi_start.enabled {
        multi_start::run(w, w.fraction(l, w.config.multi_start.budget_share));
    }
    super::follow_up(w, l)
}
