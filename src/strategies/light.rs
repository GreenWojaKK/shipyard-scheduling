use crate::{
    portfolio::config::Role,
    search::{alap, lns, lr_feedback, multi_start},
    worker::*,
};
use anyhow::Result;

pub fn run(w: &mut Worker, l: Limit) -> Result<()> {
    match w.trace.config.role {
        Role::RebuildThenLns | Role::IncumbentLns => {
            if let Some(plan) = w.incoming.take().and_then(|h| h.plan) {
                let bucket_days = w.trace.config.bucket_days;
                lr_feedback::realize(w, l, &plan, bucket_days, "rebuild");
                w.progress("rebuild");
            }
            lns::run(w, l, false);
        }
        Role::AlapBatch => {
            if w.incoming.is_none() {
                multi_start::run(w, w.fraction(l, 0.2));
            }
            alap::run(w, l);
        }
        _ => {
            if w.incoming.is_none() {
                let budget = w.fraction(l, w.trace.config.multi_start_share);
                multi_start::run(w, budget);
            }
            super::improve(w, l)?;
        }
    }
    Ok(())
}
