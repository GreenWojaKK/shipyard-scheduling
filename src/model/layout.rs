use super::Score;
use serde::{Deserialize, Serialize};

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
