use super::*;

fn split(seed: u64, ranks: [(usize, usize); 4]) -> [WorkerConfig; 4] {
    let mut configs = workers(seed, Some(Strategy::Light));
    for (cfg, (top_k, rank)) in configs.iter_mut().zip(ranks) {
        cfg.start = Start::Scout(rank);
        cfg.top_k = top_k;
        cfg.seed = seed.wrapping_add(rank as u64);
        cfg.multi_start = MultiStartConfig {
            enabled: true,
            budget_share: 0.2,
            first_pass: if rank == 0 { 0 } else { 4 },
        };
        cfg.follow_up = FollowUp::Alap;
    }
    configs
}

pub(super) fn configure(seed: u64) -> Composition {
    Composition {
        workers: split(seed, [(2, 0), (8, 3), (8, 6), (8, 9)]),
        scouting: Some(Scouting {
            share: 0.2,
            minimum: 10,
            fallback: split(seed, [(2, 0), (2, 1), (8, 0), (8, 1)]),
        }),
        links: &[],
        reserve: 0.,
        finish: |_, _| Ok(()),
    }
}
