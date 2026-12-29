pub(crate) mod expanding;
mod heavy;
mod light;
mod medium;
use crate::{
    search::{alap, lns, reassignment, reinsertion},
    selector::Strategy,
    worker::*,
};
use anyhow::Result;

pub fn run(w: &mut Worker, l: Budget) -> Result<()> {
    match w.strategy {
        Strategy::Light => light::run(w, l),
        Strategy::Medium => medium::run(w, l),
        Strategy::Heavy => heavy::run(w, l),
        Strategy::Expanding => anyhow::bail!("expanding requires the shared horizon driver"),
    }
}

fn follow_up(w: &mut Worker, l: Budget) -> Result<()> {
    match w.config.follow_up {
        FollowUp::Alap => {
            alap::run(w, l);
            return Ok(());
        }
        FollowUp::Lns => {
            lns::run(w, l, lns::Mode::Standard);
            return Ok(());
        }
        FollowUp::Improve => {}
    }
    let bay_budget = w.fraction(l, 0.2);
    if l.remaining() <= 25.0 || !reassignment::reassign_bays(w, bay_budget)? {
        let local = w.fraction(l, 0.9);
        lns::run(w, local, lns::Mode::Standard);
    }
    reinsertion::run(w, l);
    Ok(())
}
