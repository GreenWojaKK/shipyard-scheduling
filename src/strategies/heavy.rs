use crate::{
    placement::StartPolicy,
    planning,
    search::{
        lr::{self, RestartPolicy},
        reinsertion,
    },
    worker::*,
};
use anyhow::Result;

pub fn run(w: &mut Worker, l: Budget) -> Result<()> {
    let cfg = LrConfig {
        starts: StartPolicy::TargetWithFloor,
        ..w.config.lr
    };
    if w.available(l) {
        let ratio = w.capacity_ratio.iter().sum::<f64>() / w.capacity_ratio.len() as f64;
        let plan = planning::greedy(w.problem, ratio);
        lr::place_plan(w, l, &plan, cfg, 0, "greedy");
        w.progress("greedy");
    }
    lr::run(w, w.fraction(l, 0.9), cfg, RestartPolicy::Restart);
    reinsertion::run(w, l);
    Ok(())
}
