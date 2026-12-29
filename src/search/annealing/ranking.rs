//! Score a removal set before the existing order and insertion samplers run.
use super::{Problem, ScheduledBlock};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{
    io::{BufRead, Write},
    path::PathBuf,
};

#[derive(Clone, Debug, Default)]
pub enum Removal {
    #[default]
    Original,
    Cost,
    Model(PathBuf),
}

const DIM: usize = 26;
const HIDDEN: usize = 16;
type Features = [f64; DIM];
type Sets = [Vec<usize>; 4];

#[derive(Deserialize)]
pub(crate) struct Network {
    version: u32,
    mean: Features,
    inv_std: Features,
    hidden: [Features; HIDDEN],
    bias: [f64; HIDDEN],
    output: [f64; HIDDEN],
}

impl Network {
    fn score(&self, mut x: Features) -> f64 {
        for (i, v) in x.iter_mut().enumerate() {
            *v = ((*v - self.mean[i]) * self.inv_std[i]).clamp(-5., 5.);
        }
        let mut result = 0.;
        for i in 0..HIDDEN {
            let z = self.hidden[i]
                .iter()
                .zip(&x)
                .fold(self.bias[i], |s, (w, v)| s + w * v);
            result += z.max(0.) * self.output[i];
        }
        result
    }
}

pub(crate) enum Policy {
    Cost,
    Learned(Box<Network>),
}

impl Removal {
    pub(crate) fn load(&self) -> Result<Option<Policy>> {
        Ok(match self {
            Self::Original => None,
            Self::Cost => Some(Policy::Cost),
            Self::Model(path) => {
                let model: Box<Network> = serde_json::from_slice(
                    &std::fs::read(path).with_context(|| path.display().to_string())?,
                )?;
                ensure!(
                    model.version == 1 && model.inv_std.iter().all(|s| *s > 0.),
                    "invalid removal ranker"
                );
                Some(Policy::Learned(model))
            }
        })
    }
}

struct ContextFeatures<'a> {
    p: &'a Problem,
    schedule: &'a [ScheduledBlock],
    position: Vec<usize>,
    loads: Vec<f64>,
    low: f64,
    high: f64,
    total: f64,
}

fn penalty(p: &Problem, x: &ScheduledBlock) -> (f64, f64) {
    let b = &p.blocks[x.block_id];
    (
        p.weights.w1 * (x.exit_time - b.due_date).max(0) as f64,
        p.weights.w3 * b.penalty(x.bay_id),
    )
}

impl<'a> ContextFeatures<'a> {
    fn new(p: &'a Problem, schedule: &'a [ScheduledBlock]) -> Self {
        let mut position = vec![usize::MAX; p.blocks.len()];
        let mut loads = vec![0.; p.bays.len()];
        let mut total = 0.;
        for (i, x) in schedule.iter().enumerate() {
            position[x.block_id] = i;
            loads[x.bay_id] += p.blocks[x.block_id].workload;
            let (t, f) = penalty(p, x);
            total += t + f;
        }
        let area = p.bays.iter().map(|b| b.area()).sum::<f64>() / p.bays.len() as f64;
        for (l, bay) in loads.iter_mut().zip(&p.bays) {
            *l *= area / bay.area();
        }
        let low = loads.iter().copied().fold(f64::INFINITY, f64::min);
        let high = loads.iter().copied().fold(0., f64::max);
        Self {
            p,
            schedule,
            position,
            loads,
            low,
            high,
            total,
        }
    }

    fn block(&self, id: usize) -> &ScheduledBlock {
        &self.schedule[self.position[id]]
    }

    fn features(&self, set: &[usize]) -> (f64, Features) {
        let (mut delay, mut pref, mut peak, mut late, mut misplaced) = (0., 0., 0f64, 0., 0.);
        let (mut wait, mut max_wait, mut slack, mut free) = (0f64, 0f64, 0f64, 0f64);
        let (mut spread, mut max_loss, mut work, mut peak_work) = (0f64, 0f64, 0f64, 0f64);
        let (mut heavy, mut light, mut pressure, mut duration) = (0., 0., 0., 0f64);
        let (mut together, mut overlap, mut late_pairs, mut proximity) = (0., 0., 0., 0.);
        for (i, &id) in set.iter().enumerate() {
            let x = self.block(id);
            let b = &self.p.blocks[id];
            let (t, f) = penalty(self.p, x);
            delay += t;
            pref += f;
            peak = peak.max(t + f);
            late += f64::from(t > 0.);
            misplaced += f64::from(f > 0.);
            let waited = (x.entry_time - b.release_time).max(0) as f64;
            wait += waited;
            max_wait = max_wait.max(waited);
            slack += (b.due_date - b.release_time - b.processing_time).max(0) as f64;
            free += (b.due_date - x.exit_time).max(0) as f64;
            let lo = b
                .bay_preferences
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            let hi = b
                .bay_preferences
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            spread += hi - lo;
            max_loss = max_loss.max(hi - b.bay_preferences[x.bay_id]);
            work += b.workload;
            peak_work = peak_work.max(b.workload);
            let l = self.loads[x.bay_id];
            heavy += f64::from(l == self.high);
            light += f64::from(l == self.low);
            pressure += b.workload * (l - self.low) / (self.high - self.low).max(1.);
            duration += b.processing_time as f64;
            for &other in &set[..i] {
                let y = self.block(other);
                if y.bay_id != x.bay_id {
                    continue;
                }
                together += 1.;
                let common = x.exit_time.min(y.exit_time) - x.entry_time.max(y.entry_time);
                if common > 0 {
                    overlap += 1.;
                    late_pairs += f64::from(t > 0. || y.exit_time > self.p.blocks[other].due_date);
                    let bay = &self.p.bays[x.bay_id];
                    proximity += 1.
                        / (1.
                            + x.x.abs_diff(y.x) as f64 / bay.width as f64
                            + y.y.abs_diff(x.y) as f64 / bay.height as f64);
                }
            }
        }
        let k = set.len() as f64;
        let pairs = (k * (k - 1.) / 2.).max(1.);
        let cost = delay + pref;
        let active = self.schedule.len() as f64 / self.p.blocks.len() as f64;
        let imbalance = if active == 1. {
            self.p.weights.w2 * (self.high - self.low)
        } else {
            0.
        };
        (
            cost,
            [
                cost.ln_1p(),
                delay.ln_1p(),
                pref.ln_1p(),
                peak.ln_1p(),
                late / k,
                misplaced / k,
                wait.ln_1p(),
                max_wait.ln_1p(),
                slack.ln_1p(),
                free.ln_1p(),
                spread / k,
                max_loss,
                work.ln_1p(),
                peak_work.ln_1p(),
                heavy / k,
                light / k,
                pressure / work.max(1.),
                duration.ln_1p(),
                together / pairs,
                overlap / pairs,
                late_pairs / pairs,
                proximity / pairs,
                cost / self.total.max(1.),
                imbalance.ln_1p(),
                active,
                k,
            ],
        )
    }
}

fn best(scores: &[f64; 4]) -> usize {
    (1..4).fold(0, |j, i| if scores[i] > scores[j] { i } else { j })
}

impl Policy {
    pub(super) fn choose(
        &self,
        p: &Problem,
        schedule: &[ScheduledBlock],
        sets: &Sets,
    ) -> (usize, usize) {
        let ctx = ContextFeatures::new(p, schedule);
        let mut costs = [0.; 4];
        let mut scores = [0.; 4];
        for (i, set) in sets.iter().enumerate() {
            match self {
                Self::Cost => {
                    costs[i] = set
                        .iter()
                        .map(|&id| {
                            let (d, f) = penalty(p, ctx.block(id));
                            d + f
                        })
                        .sum()
                }
                Self::Learned(model) => {
                    let (cost, features) = ctx.features(set);
                    costs[i] = cost;
                    scores[i] = model.score(features);
                }
            }
        }
        let cost = best(&costs);
        (
            if matches!(self, Self::Cost) {
                cost
            } else {
                best(&scores)
            },
            cost,
        )
    }
}

#[derive(Deserialize)]
struct Example {
    schedule: Vec<ScheduledBlock>,
    sets: Sets,
}

/// Only the pre-proposal schedule and unordered IDs are allowed across this boundary.
pub fn export(
    p: &Problem,
    input: impl BufRead,
    mut out: impl Write,
    model: Option<PathBuf>,
) -> Result<()> {
    let policy = model.map(Removal::Model).unwrap_or_default().load()?;
    for line in input.lines() {
        let row: Example = serde_json::from_str(&line?)?;
        ensure!(
            row.schedule.iter().all(|x| x.block_id < p.blocks.len()
                && x.bay_id < p.bays.len()
                && x.bay_id < p.blocks[x.block_id].bay_preferences.len()),
            "invalid schedule"
        );
        let ctx = ContextFeatures::new(p, &row.schedule);
        let mut features = Vec::new();
        for set in &row.sets {
            ensure!(
                !set.is_empty()
                    && set.len() == row.sets[0].len()
                    && set
                        .iter()
                        .all(|&i| i < ctx.position.len() && ctx.position[i] != usize::MAX),
                "invalid set"
            );
            features.push(ctx.features(set).1);
        }
        let (chosen, cost) =
            policy
                .as_ref()
                .unwrap_or(&Policy::Cost)
                .choose(p, &row.schedule, &row.sets);
        serde_json::to_writer(
            &mut out,
            &serde_json::json!({"features":features,"chosen":chosen,"cost":cost}),
        )?;
        writeln!(out)?;
    }
    out.flush()?;
    Ok(())
}
