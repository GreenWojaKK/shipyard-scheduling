use super::config::*;
use crate::{model::Score, selector::Strategy};
use serde::Serialize;

// Keep the CLI schema independent of the settings used by the search.
#[derive(Clone, Debug, Serialize)]
pub struct ConfigSnapshot {
    pub id: usize,
    pub seed: u64,
    pub forced: Option<Strategy>,
    pub role: &'static str,
    pub lr_share: Option<f64>,
    pub lr_rounds: Option<usize>,
    pub multi_start_share: f64,
    pub capacity_scale: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizon_size: Option<usize>,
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

impl From<WorkerConfig> for ConfigSnapshot {
    fn from(c: WorkerConfig) -> Self {
        let role = match c.start {
            Start::Scout(_) => "alap_batch",
            Start::Incumbent => "incumbent_lns",
            Start::Rebuild => "rebuild_then_lns",
            Start::Probe if c.lr.after == AfterLr::Stop => "plan_producer",
            Start::Probe if c.lr.order == Order::Jittered => "jittered_order",
            _ => "search",
        };
        Self {
            id: c.id,
            seed: c.seed,
            role,
            forced: c.strategy,
            lr_share: c.lr.budget_share,
            lr_rounds: c.lr.rounds,
            multi_start_share: c.multi_start.budget_share,
            capacity_scale: c.capacity_scale,
            horizon_size: (c.strategy == Some(Strategy::Expanding)).then_some(c.horizon_size),
            bucket_days: c.lr.bucket_days,
            base_top_k: c.top_k,
            scheduled_capacity_cut: c.lr.reduce_capacity,
            lr_iters: c.lr.iterations,
            bucket_cycle: c.lr.bucket_cycle,
            ignore_pressure: c.ignore_pressure,
            scout_rank: if let Start::Scout(rank) = c.start {
                rank
            } else {
                0
            },
        }
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct Stage {
    pub name: &'static str,
    pub step: usize,
    pub objective: f64,
}

#[derive(Debug, Serialize, Clone)]
pub struct Horizon {
    pub blocks: usize,
    pub attempts: usize,
    pub initial: Score,
    pub best: Score,
    pub sa: AnnealingStats,
}

#[derive(Debug, Serialize, Clone, Default)]
pub struct AnnealingStats {
    #[cfg(feature = "l2o")]
    pub ranked: usize,
    #[cfg(feature = "l2o")]
    pub changed_removal: usize,
    #[cfg(feature = "l2o")]
    pub differs_from_cost: usize,
    pub iterations: usize,
    pub selected: [usize; 4],
    pub accepted: usize,
    pub imports: usize,
    pub repaired: bool,
    pub discarded: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct Trace {
    pub config: ConfigSnapshot,
    pub strategy: Strategy,
    pub pressure: f64,
    pub steps: usize,
    pub lr_rounds: usize,
    pub restarts: usize,
    pub received: bool,
    pub stages: Vec<Stage>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub admission_order: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_seconds: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_seconds: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub horizons: Vec<Horizon>,
    pub best_stage: &'static str,
    pub score: Score,
}

impl Trace {
    pub(crate) fn append(&mut self, tail: Self) {
        let offset = self.steps;
        self.steps += tail.steps;
        for mut s in tail.stages {
            s.step += offset;
            self.stages.push(s)
        }
        if tail.score.objective < self.score.objective {
            self.score = tail.score;
            self.best_stage = tail.best_stage;
        }
    }
}
