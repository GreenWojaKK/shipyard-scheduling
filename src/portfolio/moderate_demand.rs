use super::*;
use crate::{placement::StartPolicy, search::bay_moves};
pub(super) fn configure(seed: u64, seconds: f64) -> Composition {
    let mut w = workers(seed, Some(Strategy::Light));
    w[0].strategy = Some(Strategy::Medium);
    w[0].lr = LrConfig {
        iterations: 100,
        bucket_cycle: &[5, 0, 3],
        starts: StartPolicy::TargetWithFloor,
        after: AfterLr::Stop,
        ..Default::default()
    };

    w[1].start = Start::Incumbent;
    w[1].multi_start.enabled = false;
    w[1].follow_up = FollowUp::Lns;

    w[2].strategy = Some(Strategy::Medium);
    w[2].lr.rounds = Some(2);
    w[2].multi_start.budget_share = if seconds >= 255. { 0.70 } else { 0.25 };

    w[3].start = Start::Rebuild;
    w[3].multi_start.enabled = false;
    w[3].lr.bucket_days = 5;
    w[3].lr.starts = StartPolicy::TargetWithFloor;
    w[3].follow_up = FollowUp::Lns;

    Composition {
        workers: w,
        scouting: None,
        links: const {
            &[
                Link::plan(0, 3, 2),
                Link::incumbent(2, 1),
                Link::incumbent(0, 1).time_only(),
            ]
        },
        reserve: 0.08,
        finish: |w, l| {
            bay_moves::chain::run(w, l);
            Ok(())
        },
    }
}
