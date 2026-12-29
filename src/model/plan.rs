use serde::{Deserialize, Serialize};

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
