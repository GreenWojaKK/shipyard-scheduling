//! Sample the state *before* proposing a reconstruction, independently of its outcome.
use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs::OpenOptions, io::BufWriter, path::Path};

const PER_WORKER: usize = 16;

#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    pub worker: usize,
    pub iteration: usize,
    pub progress: f64,
    pub temperature: f64,
    pub threshold: f64,
    pub score: f64,
    pub best: f64,
    pub initial_per_block: f64,
    pub w2: f64,
    pub stagnant: usize,
    pub recent_accepts: u32,
    pub recent_improvements: u32,
    pub schedule: Vec<ScheduledBlock>,
    pub rng: RandPcg64Mcg,
    // Audit fields. Never presented to a policy.
    pub proposal: Option<Vec<ScheduledBlock>>,
    pub next_draw: u32,
}

#[derive(Default)]
struct Bucket {
    seen: usize,
    items: Vec<Snapshot>,
}

pub(super) struct Reservoir {
    worker: usize,
    final_phase: bool,
    buckets: BTreeMap<(usize, bool, bool), Bucket>,
    rng: RandPcg64Mcg,
    last_best: usize,
    accepts: u64,
    improvements: u64,
}

impl Reservoir {
    pub fn new(worker: usize, seed: u64, active: usize, n: usize) -> Self {
        Self {
            worker,
            final_phase: active == n,
            buckets: BTreeMap::new(),
            rng: RandPcg64Mcg::new(seed ^ 0x8678_d40c_1e25_bced ^ worker as u64),
            last_best: 0,
            accepts: 0,
            improvements: 0,
        }
    }

    pub fn track(&mut self, chain: &Chain, threshold: f64, proposal: Option<&State>) {
        let accepted = proposal.is_some_and(|s| s.score <= threshold);
        let improved = accepted && proposal.unwrap().score + EPS < chain.current.score;
        self.accepts = (self.accepts << 1) | u64::from(accepted);
        self.improvements = (self.improvements << 1) | u64::from(improved);
        if accepted && proposal.unwrap().score + EPS < chain.best.score {
            self.last_best = chain.stats.iterations;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn observe(
        &mut self,
        chain: &Chain,
        phase: &Phase<'_>,
        progress: f64,
        temperature: f64,
        threshold: f64,
        rng: RandPcg64Mcg,
        proposal: Option<&State>,
    ) {
        let iteration = chain.stats.iterations;
        let stagnant = iteration - 1 - self.last_best;
        let late = chain
            .current
            .schedule
            .iter()
            .any(|b| b.exit_time > phase.engine.problem.blocks[b.block_id].due_date);
        let key = (((progress * 4.) as usize).min(3), late, stagnant >= 256);
        let bucket = self.buckets.entry(key).or_default();
        bucket.seen += 1;
        let index = if bucket.seen <= PER_WORKER {
            bucket.seen - 1
        } else {
            self.rng.gen_index(bucket.seen)
        };
        if index >= PER_WORKER {
            return;
        }
        let sample = Snapshot {
            worker: self.worker,
            iteration,
            progress,
            temperature,
            threshold: threshold.min(f64::MAX),
            score: chain.current.score,
            best: chain.best.score,
            initial_per_block: phase.temperature / 0.2,
            w2: phase.w2,
            stagnant,
            recent_accepts: self.accepts.count_ones(),
            recent_improvements: self.improvements.count_ones(),
            schedule: chain.current.schedule.clone(),
            rng,
            proposal: proposal.map(|s| s.schedule.clone()),
            next_draw: chain.rng.clone().next_u32(),
        };
        if index == bucket.items.len() {
            bucket.items.push(sample)
        } else {
            bucket.items[index] = sample
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Collection {
    pub seed: u64,
    pub blocks: usize,
    pub seen: usize,
    pub samples: Vec<Snapshot>,
}

impl Annealing<'_> {
    pub(crate) fn with_sampling(mut self, enabled: bool) -> Self {
        self.samples = enabled.then(|| Mutex::new(Vec::new()));
        self
    }

    pub(crate) fn write_samples(self, path: &Path, seed: u64, workers: usize) -> Result<()> {
        use std::io::Write;
        let mut rng = RandPcg64Mcg::new(seed ^ 0xc1ac_6153);
        let mut pools: Vec<[Vec<Vec<Snapshot>>; 2]> =
            (0..workers).map(|_| Default::default()).collect();
        let mut seen = 0;
        for r in self.samples.unwrap().into_inner().unwrap() {
            for (_, mut bucket) in r.buckets {
                seen += bucket.seen;
                rng.shuffle(&mut bucket.items);
                pools[r.worker][usize::from(r.final_phase)].push(bucket.items);
            }
        }
        let mut samples = vec![];
        let mut left = vec![];
        for mut pool in pools {
            for group in &mut pool {
                rng.shuffle(group);
            }
            // Round robin across nonempty strata, alternating partial and final horizons.
            let mut picked = 0;
            for _ in 0..PER_WORKER {
                for group in &mut pool {
                    if group.is_empty() {
                        continue;
                    }
                    let mut bucket = group.remove(0);
                    let s = bucket.pop().unwrap();
                    if picked < PER_WORKER {
                        samples.push(s);
                    } else {
                        left.push(s);
                    }
                    picked += 1;
                    if !bucket.is_empty() {
                        group.push(bucket);
                    }
                }
            }
            left.extend(pool.into_iter().flatten().flatten());
        }
        rng.shuffle(&mut left);
        samples.extend(left.into_iter().take(PER_WORKER * workers - samples.len()));
        let data = Collection {
            seed,
            blocks: self.problem.blocks.len(),
            seen,
            samples,
        };
        let mut out = BufWriter::new(OpenOptions::new().create_new(true).write(true).open(path)?);
        serde_json::to_writer(&mut out, &data)?;
        out.flush()?;
        Ok(())
    }
}
