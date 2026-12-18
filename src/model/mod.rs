use crate::placement::engine::{BlockMeta, Engine};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Debug)]
pub struct Bay {
    pub width: i64,
    pub height: i64,
}
impl Bay {
    pub fn area(&self) -> f64 {
        self.width as f64 * self.height as f64
    }
}
#[derive(Deserialize, Debug, PartialEq)]
pub struct Shape {
    pub layers: Vec<Vec<[f64; 2]>>,
}
#[derive(Deserialize, Debug)]
pub struct Block {
    pub release_time: i64,
    pub due_date: i64,
    pub processing_time: i64,
    pub workload: f64,
    pub bay_preferences: Vec<f64>,
    pub shape: Vec<Shape>,
}
impl Block {
    pub fn penalty(&self, bay: usize) -> f64 {
        self.bay_preferences
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
            - self.bay_preferences[bay]
    }
}
#[derive(Deserialize, Debug)]
pub struct Weights {
    pub w1: f64,
    pub w2: f64,
    pub w3: f64,
}
#[derive(Deserialize, Debug)]
pub struct Instance {
    pub bays: Vec<Bay>,
    pub blocks: Vec<Block>,
    pub weights: Weights,
}

pub(crate) struct Prepared<'a> {
    pub data: &'a Instance,
    pub meta: Vec<BlockMeta>,
    pub engine: Engine,
    pub area: Vec<f64>,
    pub fits: Vec<Vec<usize>>,
    pub bbox_area: Vec<f64>,
    pub scale: Vec<f64>,
    pub demand_ratio: f64,
}
impl std::ops::Deref for Prepared<'_> {
    type Target = Instance;
    fn deref(&self) -> &Instance {
        self.data
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Plan {
    pub start: Vec<i64>,
    pub bay: Vec<i32>,
}
impl Plan {
    pub fn new(n: usize) -> Self {
        Self {
            start: vec![i64::MIN; n],
            bay: vec![-1; n],
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Assignment {
    pub bay: usize,
    pub x: i64,
    pub y: i64,
    pub orientation: usize,
    pub entry: i64,
    pub exit: i64,
}
pub type Layout = Vec<Assignment>;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Candidate {
    pub layout: Layout,
    pub score: Score,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Score {
    pub objective: f64,
    pub tardiness: i64,
    pub imbalance: f64,
    pub preference_loss: f64,
}
impl Prepared<'_> {
    pub fn score(&self, a: &[Assignment]) -> Score {
        let mut loads = vec![0.; self.bays.len()];
        let mut tardiness = 0;
        let mut preference_loss = 0.;
        for (b, x) in self.blocks.iter().zip(a) {
            tardiness += (x.exit - b.due_date).max(0);
            loads[x.bay] += b.workload;
            preference_loss += b.penalty(x.bay);
        }
        let norm = loads.iter().zip(&self.scale).map(|(l, u)| l * u);
        let imbalance = (norm.clone().fold(f64::NEG_INFINITY, f64::max)
            - norm.fold(f64::INFINITY, f64::min))
        .floor();
        let w = &self.weights;
        Score {
            objective: w.w1 * tardiness as f64 + w.w2 * imbalance + w.w3 * preference_loss,
            tardiness,
            imbalance,
            preference_loss,
        }
    }
    pub fn candidate(&self, layout: Layout) -> Candidate {
        Candidate {
            score: self.score(&layout),
            layout,
        }
    }
}
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "type")]
pub enum Operation {
    #[serde(rename = "ENTRY")]
    Entry {
        block_id: usize,
        bay_id: usize,
        x: i64,
        y: i64,
        orient_idx: usize,
    },
    #[serde(rename = "EXIT")]
    Exit { block_id: usize, bay_id: usize },
}
pub type Operations = std::collections::BTreeMap<i64, Vec<Operation>>;
