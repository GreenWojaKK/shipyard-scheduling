use serde::Deserialize;

#[derive(Clone, Deserialize, Debug)]
pub struct Bay {
    pub width: i64,
    pub height: i64,
}

impl Bay {
    pub fn area(&self) -> f64 {
        self.width as f64 * self.height as f64
    }
}

#[derive(Clone, Deserialize, Debug, PartialEq)]
pub struct Shape {
    pub layers: Vec<Vec<[f64; 2]>>,
}

#[derive(Clone, Deserialize, Debug)]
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

#[derive(Clone, Deserialize, Debug)]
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
