use super::finish::parallel_lns;
use super::*;
use crate::search::bay_moves;
pub(super) fn configure(seed: u64, seconds: f64, timed: bool) -> Composition {
    let mut w = workers(seed, Some(Strategy::Heavy));
    w[1].lr.bucket_days = 5;
    w[1].seed = seed;
    w[2].capacity_scale = 0.92;
    w[2].seed = seed;
    w[3].seed = seed.wrapping_add(1);
    w[3].lr.reduce_capacity = false;
    Composition {
        workers: w,
        scouting: None,
        links: &[],
        reserve: if timed {
            (45. / seconds).min(0.30)
        } else {
            0.25
        },
        finish,
    }
}

fn finish(w: &mut Worker, l: Budget) -> Result<()> {
    bay_moves::chain::run(w, w.fraction(l, 0.2));
    parallel_lns(w, w.fraction(l, 0.3), true)?;
    parallel_lns(w, l, false)
}
