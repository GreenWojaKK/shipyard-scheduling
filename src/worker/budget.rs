use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub struct Budget {
    pub until: Option<Instant>,
    pub steps: usize,
}

impl Budget {
    pub fn remaining(&self) -> f64 {
        self.until.map_or(f64::INFINITY, |d| {
            d.saturating_duration_since(Instant::now()).as_secs_f64()
        })
    }

    pub fn fraction(self, done: usize, f: f64) -> Self {
        let now = Instant::now();
        Self {
            until: self
                .until
                .map(|d| now + d.saturating_duration_since(now).mul_f64(f)),
            steps: if self.until.is_some() {
                usize::MAX
            } else {
                done + (self.steps.saturating_sub(done) as f64 * f).round() as usize
            },
        }
    }

    pub fn expired(self, done: usize) -> bool {
        done >= self.steps || self.until.is_some_and(|d| Instant::now() >= d)
    }

    pub fn from_options(seconds: f64, steps: Option<usize>) -> Self {
        if let Some(k) = steps {
            Self {
                steps: k,
                until: None,
            }
        } else {
            Self {
                steps: usize::MAX,
                until: Some(Instant::now() + Duration::from_secs_f64(seconds)),
            }
        }
    }
}
