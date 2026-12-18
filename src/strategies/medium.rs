use crate::{
    portfolio::config::Role,
    search::{lr_feedback, multi_start},
    worker::*,
};
use anyhow::Result;
pub fn run(w: &mut Worker, l: Limit) -> Result<()> {
    let config = w.trace.config.clone();
    if config.role == Role::PlanProducer {
        lr_feedback::run(w, l, 200);
        return Ok(());
    }
    let default_share = if w.p.demand_ratio < 0.6 && w.trace.pressure >= 0.93 {
        0.35
    } else {
        0.5
    };
    let share = config.lr_share.unwrap_or(default_share);
    let end = if config.lr_rounds.is_some() {
        l
    } else {
        w.fraction(l, share)
    };
    lr_feedback::run(w, end, config.lr_rounds.unwrap_or(200));
    // LR과 multi-start는 같은 최선 해를 갱신한다.
    multi_start::run(w, w.fraction(l, config.multi_start_share));
    super::improve(w, l)
}
