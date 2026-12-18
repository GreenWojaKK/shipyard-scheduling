mod heavy;
mod light;
mod medium;
use crate::{
    search::{lns, reinsertion_sweep, repair},
    selector::Strategy,
    worker::*,
};
use anyhow::Result;
pub fn run(w: &mut Worker, l: Limit) -> Result<()> {
    match w.trace.strategy {
        Strategy::Light => light::run(w, l),
        Strategy::Medium => medium::run(w, l),
        Strategy::Heavy => heavy::run(w, l),
    }
}

fn improve(w: &mut Worker, l: Limit) -> Result<()> {
    let bay_budget = w.fraction(l, 0.2);
    if l.remaining() <= 25.0 || !repair::reassign_bays(w, bay_budget)? {
        let local = w.fraction(l, 0.9);
        lns::run(w, local, false);
    }
    reinsertion_sweep(w, l);
    Ok(())
}
