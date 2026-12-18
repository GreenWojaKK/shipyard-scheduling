use crate::{
    planning,
    search::{lr_feedback, reinsertion_sweep},
    worker::*,
};
use anyhow::Result;
pub fn run(w: &mut Worker, l: Limit) -> Result<()> {
    if w.available(l) {
        let alpha = w.alpha.iter().sum::<f64>() / w.alpha.len() as f64;
        let plan = planning::greedy(w.p, alpha);
        lr_feedback::realize(w, l, &plan, 0, "greedy");
        w.progress("greedy");
    }
    lr_feedback::run(w, w.fraction(l, 0.9), 200);
    reinsertion_sweep(w, l);
    Ok(())
}
