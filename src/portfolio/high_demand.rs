use super::*;
use crate::search::{bay_moves, window};

pub(super) fn configure(seed: u64, sat: bool) -> Composition {
    let mut w = workers(seed, None);
    w[0].strategy = Some(Strategy::Medium);
    w[0].lr = LrConfig {
        iterations: 100,
        order: Order::Jittered,
        bucket_cycle: &[5, 0, 3],
        budget_share: Some(0.80),
        ..Default::default()
    };
    w[0].seed = seed.wrapping_add(223);

    w[1].strategy = Some(Strategy::Light);
    w[1].start = Start::Incumbent;
    w[1].multi_start.enabled = false;
    w[1].follow_up = FollowUp::Lns;

    w[2].lr.budget_share = Some(0.35);
    w[2].ignore_pressure = true;
    w[3].lr.budget_share = Some(0.15);

    Composition {
        workers: w,
        scouting: None,
        links: const { &[Link::incumbent(2, 1), Link::incumbent(0, 1).time_only()] },
        reserve: if sat { 0.15 } else { 0.08 },
        finish,
    }
}

fn finish(w: &mut Worker, l: Budget) -> Result<()> {
    if l.remaining() > 24. {
        window::run(w, w.fraction(l, 0.7))?;
    }
    bay_moves::chain::run(w, l);
    Ok(())
}
