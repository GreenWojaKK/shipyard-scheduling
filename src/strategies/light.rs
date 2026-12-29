use crate::{
    search::{lr, multi_start},
    worker::*,
};
use anyhow::Result;

pub fn run(w: &mut Worker, l: Budget) -> Result<()> {
    if w.config.start == Start::Rebuild {
        if let Some(plan) = w.incoming.take().and_then(|h| h.plan) {
            let cfg = w.config.lr;
            lr::place_plan(w, l, &plan, cfg, cfg.bucket_days, "rebuild");
            w.progress("rebuild");
        }
    }
    if w.incoming.is_none() && w.config.multi_start.enabled {
        multi_start::run(w, w.fraction(l, w.config.multi_start.budget_share));
    }
    super::follow_up(w, l)
}
