use crate::model::*;
use crate::prepare::Prepared;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    Light,
    Medium,
    Heavy,
    Expanding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Portfolio {
    LowDemand,
    ModerateDemand,
    HighDemand,
    VeryHighDemand,
}

/// 필수 점유 구간이 겹치는 최하층 면적의 최댓값을 작업장 총면적으로 나눈다.
pub fn demand_ratio(p: &Instance, areas: &[f64]) -> f64 {
    let mut events = vec![];
    for (b, &area) in p.blocks.iter().zip(areas) {
        let (lo, hi) = (
            b.due_date - b.processing_time,
            b.release_time + b.processing_time,
        );
        if lo < hi {
            events.extend([(lo, area), (hi, -area)])
        }
    }
    events.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let (mut total, mut peak) = (0., 0_f64);
    for (_, d) in events {
        total += d;
        peak = peak.max(total);
    }
    peak / p.bays.iter().map(Bay::area).sum::<f64>()
}

/// 네 worker의 구성은 초기 배치 전에 면적 수요만으로 고른다.
pub fn select_portfolio(demand_ratio: f64) -> Portfolio {
    if demand_ratio < 0.4 {
        Portfolio::LowDemand
    } else if demand_ratio < 0.6 {
        Portfolio::ModerateDemand
    } else if demand_ratio < 0.7 {
        Portfolio::HighDemand
    } else {
        Portfolio::VeryHighDemand
    }
}

pub(crate) fn congested(demand_ratio: f64, pressure: f64) -> bool {
    demand_ratio < 0.6 && pressure >= 0.93
}

/// 지정한 전략이 없으면 면적 수요와 worker별 초기 배치의 혼잡도를 반영한다.
pub fn select_strategy(
    demand_ratio: f64,
    pressure: f64,
    forced: Option<Strategy>,
    ignore_pressure: bool,
) -> Strategy {
    forced.unwrap_or(if demand_ratio >= 0.7 {
        Strategy::Heavy
    } else if demand_ratio >= 0.6 || (!ignore_pressure && congested(demand_ratio, pressure)) {
        Strategy::Medium
    } else {
        Strategy::Light
    })
}

pub(crate) fn estimate_capacity(p: &Prepared, a: &[Assignment], scale: f64) -> (Vec<f64>, f64) {
    let horizon = a.iter().map(|x| x.exit as usize).max().unwrap() + 1;
    let mut capacity_ratio = vec![];
    let mut usable = 0.;
    for (j, bay) in p.bays.iter().enumerate() {
        let mut occupied = vec![0.; horizon];
        let mut congested = vec![false; horizon];
        let mut largest = 0_f64;
        for (i, x) in a.iter().enumerate() {
            if !p.fits[i].contains(&j) {
                continue;
            }
            largest = largest.max(p.area[i]);
            if x.bay == j {
                for v in &mut occupied[x.entry as usize..x.exit as usize] {
                    *v += p.area[i]
                }
            }
            let b = &p.blocks[i];
            let gate = b.release_time.max(b.due_date - b.processing_time);
            if gate < x.entry {
                congested[gate as usize..x.entry as usize].fill(true)
            }
        }
        let cap = if congested.contains(&true) {
            let peak = occupied
                .into_iter()
                .zip(congested)
                .filter(|v| v.1)
                .map(|v| v.0)
                .fold(largest, f64::max);
            (peak / bay.area() + 0.02).clamp(0.25, 1.)
        } else {
            0.72
        };
        let v = (cap * scale).clamp(0.25, 1.);
        capacity_ratio.push(v);
        usable += v * bay.area();
    }
    (
        capacity_ratio,
        p.demand_ratio * p.bays.iter().map(Bay::area).sum::<f64>() / usable,
    )
}
