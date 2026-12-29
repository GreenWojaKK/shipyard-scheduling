use crate::{placement::StartPolicy, selector::Strategy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Probe,
    Scout(usize),
    Incumbent,
    Rebuild,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowUp {
    Improve,
    Lns,
    Alap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterLr {
    Stop,
    Continue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Planned,
    Jittered,
}

#[derive(Clone, Copy, Debug)]
pub struct LrConfig {
    pub iterations: usize,
    pub rounds: Option<usize>,
    pub budget_share: Option<f64>,
    pub order: Order,
    pub bucket_days: i64,
    pub bucket_cycle: &'static [i64],
    pub reduce_capacity: bool,
    pub starts: StartPolicy,
    pub after: AfterLr,
}

impl Default for LrConfig {
    fn default() -> Self {
        Self {
            iterations: 300,
            rounds: None,
            budget_share: None,
            order: Order::Planned,
            bucket_days: 0,
            bucket_cycle: &[],
            reduce_capacity: true,
            starts: StartPolicy::Target,
            after: AfterLr::Continue,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MultiStartConfig {
    pub enabled: bool,
    pub budget_share: f64,
    pub first_pass: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct WorkerConfig {
    pub id: usize,
    pub seed: u64,
    pub strategy: Option<Strategy>,
    pub ignore_pressure: bool,
    pub start: Start,
    pub top_k: usize,
    pub capacity_scale: f64,
    pub horizon_size: usize,
    pub lr: LrConfig,
    pub multi_start: MultiStartConfig,
    pub follow_up: FollowUp,
}

impl WorkerConfig {
    pub fn new(id: usize, seed: u64, strategy: Option<Strategy>) -> Self {
        Self {
            id,
            seed: seed.wrapping_add(id as u64),
            strategy,
            ignore_pressure: false,
            start: Start::Probe,
            top_k: 8,
            capacity_scale: 1.,
            horizon_size: 20,
            lr: LrConfig::default(),
            multi_start: MultiStartConfig {
                enabled: true,
                budget_share: 0.45,
                first_pass: 0,
            },
            follow_up: FollowUp::Improve,
        }
    }
}
