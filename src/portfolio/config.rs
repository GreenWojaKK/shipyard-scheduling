use crate::selector::{Portfolio, Strategy};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Search,
    AlapBatch,
    PlanProducer,
    IncumbentLns,
    RebuildThenLns,
    JitteredOrder,
}

#[derive(Clone, Debug, Serialize)]
pub struct WorkerConfig {
    pub id: usize,
    pub seed: u64,
    pub forced: Option<Strategy>,
    pub role: Role,
    pub lr_share: Option<f64>,
    pub lr_rounds: Option<usize>,
    pub multi_start_share: f64,
    pub capacity_scale: f64,
    pub bucket_days: i64,
    pub base_top_k: usize,
    pub scheduled_capacity_cut: bool,
    /// 계획을 한 번 만들 때 허용하는 LR 내부 반복 수.
    pub lr_iters: usize,
    /// bucket_days가 0일 때 라운드별로 순환할 날짜 간격. 빈 목록이면 순환하지 않는다.
    pub bucket_cycle: &'static [i64],
    pub ignore_pressure: bool,
    pub scout_rank: usize,
}
impl WorkerConfig {
    pub fn new(id: usize, seed: u64, forced: Option<Strategy>) -> Self {
        Self {
            id,
            seed: seed.wrapping_add(id as u64),
            forced,
            role: Role::Search,
            lr_share: None,
            lr_rounds: None,
            multi_start_share: 0.45,
            capacity_scale: 1.,
            bucket_days: 0,
            base_top_k: 8,
            scheduled_capacity_cut: true,
            lr_iters: 300,
            bucket_cycle: &[],
            ignore_pressure: false,
            scout_rank: 0,
        }
    }
}
pub fn fallback_scout_ranks(arms: &mut [WorkerConfig; 4], seed: u64) {
    for (a, (top, rank)) in arms.iter_mut().zip([(2, 0), (2, 1), (8, 0), (8, 1)]) {
        a.base_top_k = top;
        a.scout_rank = rank;
        a.seed = seed.wrapping_add(rank as u64);
    }
}
pub fn workers(portfolio: Portfolio, seed: u64, seconds: f64) -> [WorkerConfig; 4] {
    use Role::*;
    use Strategy::*;
    let mut arms = std::array::from_fn(|i| WorkerConfig::new(i, seed, None));
    match portfolio {
        Portfolio::LowDemand => {
            for (a, (top, rank)) in arms.iter_mut().zip([(2, 0), (8, 3), (8, 6), (8, 9)]) {
                a.forced = Some(Light);
                a.role = AlapBatch;
                a.base_top_k = top;
                a.scout_rank = rank;
                a.seed = seed.wrapping_add(rank as u64);
            }
        }
        Portfolio::ModerateDemand => {
            arms[0].role = PlanProducer;
            arms[0].lr_iters = 100;
            arms[0].bucket_cycle = &[5, 0, 3];
            arms[0].forced = Some(Medium);
            arms[1].role = IncumbentLns;
            arms[1].forced = Some(Light);
            arms[2].forced = Some(Medium);
            arms[2].lr_rounds = Some(2);
            arms[2].multi_start_share = if seconds >= 255. { 0.70 } else { 0.25 };
            arms[3].forced = Some(Light);
            arms[3].role = RebuildThenLns;
            arms[3].bucket_days = 5;
        }
        Portfolio::HighDemand => {
            arms[0].role = JitteredOrder;
            arms[0].lr_iters = 100;
            arms[0].bucket_cycle = &[5, 0, 3];
            arms[0].forced = Some(Medium);
            arms[0].lr_share = Some(0.80);
            arms[0].seed = seed.wrapping_add(223);
            arms[1].role = IncumbentLns;
            arms[1].forced = Some(Light);
            arms[2].lr_share = Some(0.35);
            arms[2].ignore_pressure = true;
            arms[3].lr_share = Some(0.15);
        }
        Portfolio::VeryHighDemand => {
            for a in &mut arms {
                a.forced = Some(Heavy)
            }
            arms[1].bucket_days = 5;
            arms[1].seed = seed;
            arms[2].capacity_scale = 0.92;
            arms[2].seed = seed;
            arms[3].seed = seed.wrapping_add(1);
            arms[3].scheduled_capacity_cut = false;
        }
    }
    arms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lr_settings_follow_worker_roles() {
        for portfolio in [Portfolio::ModerateDemand, Portfolio::HighDemand] {
            let configs = workers(portfolio, 0, 60.);
            assert_eq!(configs[0].lr_iters, 100);
            assert_eq!(configs[0].bucket_cycle, &[5, 0, 3]);
            assert_eq!(configs[2].lr_iters, 300);
            assert!(configs[2].bucket_cycle.is_empty());
        }
        let high = workers(Portfolio::HighDemand, 0, 60.);
        assert_eq!(high[0].lr_share, Some(0.8));
        assert_eq!(high[2].lr_share, Some(0.35));
        assert_eq!(high[3].lr_share, Some(0.15));

        let heavy = workers(Portfolio::VeryHighDemand, 0, 60.);
        assert!(heavy[..3].iter().all(|cfg| cfg.scheduled_capacity_cut));
        assert!(!heavy[3].scheduled_capacity_cut);
    }
}
