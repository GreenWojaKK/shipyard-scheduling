use super::{Assignment, Instance};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Score {
    pub objective: f64,
    pub tardiness: i64,
    pub imbalance: f64,
    pub preference_loss: f64,
}

impl Instance {
    pub(crate) fn score_layout(&self, scale: &[f64], a: &[Assignment]) -> Score {
        let mut loads = vec![0.; self.bays.len()];
        let mut tardiness = 0;
        let mut preference_loss = 0.;
        for (b, x) in self.blocks.iter().zip(a) {
            tardiness += (x.exit - b.due_date).max(0);
            loads[x.bay] += b.workload;
            preference_loss += b.penalty(x.bay);
        }
        let norm = loads.iter().zip(scale).map(|(l, u)| l * u);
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
}
