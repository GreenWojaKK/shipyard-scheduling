//! Cross the original removal and order samplers without changing the online search.
use super::{
    reconstruct::*,
    sampling::{Collection, Snapshot},
    *,
};
use anyhow::ensure;
use serde::Serialize;
use std::{
    io::{Read, Write},
    sync::{atomic::AtomicUsize, OnceLock},
};

#[derive(Serialize)]
struct Outcome {
    completed: bool,
    accepted: bool,
    // Weighted costs before minus after the acceptance decision.
    delta: [f64; 3],
    gain: f64,
    us: f64,
    continuation: Option<[f64; 2]>,
}

#[derive(Serialize)]
struct Action {
    order: Vec<usize>,
    outcomes: Vec<Outcome>,
}

#[derive(Serialize)]
struct Row {
    index: usize,
    k: usize,
    active: usize,
    costs: [f64; 3],
    scale: f64,
    // Outer index selects the removal set, inner index the order stream.
    actions: Vec<Vec<Action>>,
}

fn costs(e: &Annealing<'_>, schedule: &[ScheduledBlock], w2: f64) -> [f64; 3] {
    let mut loads = vec![0.; e.problem.bays.len()];
    let (mut late, mut pref) = (0, 0.);
    for b in schedule {
        let block = &e.problem.blocks[b.block_id];
        late += (b.exit_time - block.due_date).max(0);
        loads[b.bay_id] += block.workload;
        pref += e.pre.pref_penalty[b.block_id][b.bay_id];
    }
    [
        e.problem.weights.w1 * late as f64,
        w2 * objective::score_z2(&loads, &e.pre.bay_load_scale),
        e.problem.weights.w3 * pref,
    ]
}

fn continuation(e: &Annealing<'_>, s: &Snapshot, start: &State, seed: u64, scale: f64) -> [f64; 2] {
    // Keep the snapshot's temperature and active horizon. No imports within 128 steps.
    let phase = Phase {
        engine: e,
        w2: s.w2,
        start: Instant::now(),
        temperature: s.temperature,
        limit: Budget {
            until: None,
            steps: usize::MAX,
        },
        shared: Shared {
            best: Mutex::new((0, start.clone())),
            stop: AtomicBool::new(false),
            gap: 0.,
        },
    };
    let mut chain = Chain {
        removal_rng: RandPcg64Mcg::new(seed ^ 0x2fa5_942a_abcd_c188),
        current: start.clone(),
        best: start.clone(),
        sampler: None,
        anchor: params::ANCHORS[s.worker],
        rng: RandPcg64Mcg::new(seed),
        imported: None,
        stats: Default::default(),
    };
    [32, 128].map(|end| {
        if chain.best.score > EPS {
            chain.advance(&phase, end);
        }
        (s.score - chain.best.score).max(0.) / scale
    })
}

struct Plan {
    row: Row,
    insertions: [RandPcg64Mcg; 2],
    seed: u64,
    rollout: bool,
    // All rejected moves restart from the same state, with the same continuation seed.
    rejected: [OnceLock<[f64; 2]>; 2],
}

fn plan(e: &Annealing<'_>, s: &Snapshot, index: usize, seed: u64, rollout: bool) -> Result<Plan> {
    let p = e.problem;
    let pre = &e.pre;
    ensure!(
        s.worker < params::ANCHORS.len() && !s.schedule.is_empty(),
        "invalid snapshot"
    );
    let baseline = costs(e, &s.schedule, s.w2);
    ensure!(
        (baseline.iter().sum::<f64>() - s.score).abs() < 1e-6,
        "state {index}: score mismatch"
    );
    let scale = s.initial_per_block.max(1.);
    // The original move can change the future size of the sampling stratum.
    // Use it for the integrity check only. All scored candidates use fresh streams.
    let mut native = s.rng.clone();
    let proposal = try_large_reconstruct(
        p,
        pre,
        &s.schedule,
        &mut native,
        s.threshold,
        &RECONSTRUCT,
        &INSERT,
        params::ANCHORS[s.worker],
        s.w2,
    );
    ensure!(
        proposal == s.proposal && native.next_u32() == s.next_draw,
        "state {index}: native replay diverged"
    );
    let k = sample_removed_count(&mut s.rng.clone(), &RECONSTRUCT).min(s.schedule.len());
    let mut removal_rng = RandPcg64Mcg::new(seed ^ 0x950b_059d);
    let orders: [_; 4] =
        std::array::from_fn(|i| RandPcg64Mcg::new(seed ^ (0xdac3_1600 + i as u64)));
    let insertions = std::array::from_fn(|i| RandPcg64Mcg::new(seed ^ (0x0ce3_dbca + i as u64)));
    let mut actions = Vec::new();
    for _ in 0..4 {
        let removed =
            choose_removed_blocks(p, pre, &s.schedule, k, s.w2, &mut removal_rng, &RECONSTRUCT)
                .context("expected a nonempty removal set")?;
        ensure!(
            removed.len() == k && k > 0,
            "state {index}: removal size mismatch"
        );
        let mut variants = Vec::new();
        for order_rng in &orders {
            let mut order = removed.clone();
            let mut sorting = order_rng.clone();
            sample_order(p, pre, &s.schedule, &mut order, &mut sorting, &RECONSTRUCT);
            variants.push(Action {
                order,
                outcomes: vec![],
            });
        }
        actions.push(variants);
    }
    Ok(Plan {
        row: Row {
            index,
            k,
            active: s.schedule.len(),
            scale,
            costs: baseline,
            actions,
        },
        insertions,
        seed,
        rollout,
        rejected: Default::default(),
    })
}

fn evaluate(
    e: &Annealing<'_>,
    s: &Snapshot,
    plan: &Plan,
    r: usize,
    o: usize,
) -> Result<Vec<Outcome>> {
    let (p, pre) = (e.problem, &e.pre);
    let baseline = plan.row.costs;
    let scale = plan.row.scale;
    let order = &plan.row.actions[r][o].order;
    let seed = plan.seed;
    let current = State {
        score: s.score,
        schedule: s.schedule.clone(),
    };
    let mut outcomes = Vec::new();
    for (draw, stream) in plan.insertions.iter().enumerate() {
        let mut rng = stream.clone();
        let start = Instant::now();
        let proposal = reinsert(
            p,
            pre,
            &s.schedule,
            order,
            &mut rng,
            s.threshold,
            &INSERT,
            params::ANCHORS[s.worker],
            s.w2,
        );
        let us = start.elapsed().as_secs_f64() * 1e6;
        let candidate = proposal.map(|schedule| State {
            score: objective::score_schedule(p, pre, &schedule, s.w2),
            schedule,
        });
        let accepted = candidate.as_ref().filter(|x| x.score <= s.threshold);
        let post = accepted.unwrap_or(&current);
        let after = accepted.map_or(baseline, |x| costs(e, &x.schedule, s.w2));
        outcomes.push(Outcome {
            completed: candidate.is_some(),
            accepted: accepted.is_some(),
            delta: std::array::from_fn(|i| baseline[i] - after[i]),
            gain: (s.score - post.score) / scale,
            us,
            continuation: plan.rollout.then(|| {
                let advance =
                    || continuation(e, s, post, seed ^ (0xe142_4a4a + draw as u64), scale);
                if accepted.is_none() {
                    *plan.rejected[draw].get_or_init(advance)
                } else {
                    advance()
                }
            }),
        });
    }
    Ok(outcomes)
}

pub fn run(
    problem: &Problem,
    mut input: impl Read,
    mut output: impl Write,
    threads: usize,
    rollout: usize,
) -> Result<()> {
    let mut data = Vec::new();
    input.read_to_end(&mut data)?;
    let samples: Collection = serde_json::from_slice(&data)?;
    let n = samples.samples.len();
    ensure!(
        samples.blocks == problem.blocks.len() && n >= rollout && threads > 0,
        "check instance, rollout and thread count"
    );
    let normalized = crate::prepare::anchored(problem)?;
    let p = crate::prepare::prepare(&normalized)?;
    let engine = Annealing::new(p.data, &p.scale);
    let mut indices: Vec<_> = (0..n).collect();
    RandPcg64Mcg::new(samples.seed ^ 0x62c5_4965).shuffle(&mut indices);
    let mut plans = parallel(n, threads, |job| {
        let i = indices[job];
        let seed = samples
            .seed
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .wrapping_add((i as u64) << 32);
        plan(&engine, &samples.samples[i], i, seed, job < rollout)
    })?;
    plans.sort_by_key(|(job, _)| *job);
    let mut plans: Vec<_> = plans.into_iter().map(|(_, p)| p).collect();
    // Interleave states so workers can overlap long continuations on different horizons.
    let results = parallel(16 * n, threads, |job| {
        let plan = &plans[job % n];
        evaluate(
            &engine,
            &samples.samples[plan.row.index],
            plan,
            job / n / 4,
            job / n % 4,
        )
    })?;
    for (job, outcomes) in results {
        plans[job % n].row.actions[job / n / 4][job / n % 4].outcomes = outcomes;
    }
    plans.sort_by_key(|p| p.row.index);
    for plan in plans {
        let row = plan.row;
        serde_json::to_writer(&mut output, &row)?;
        writeln!(output)?;
    }
    output.flush()?;
    Ok(())
}

fn parallel<T: Send>(
    count: usize,
    threads: usize,
    compute: impl Fn(usize) -> Result<T> + Sync,
) -> Result<Vec<(usize, T)>> {
    let next = AtomicUsize::new(0);
    let compute = &compute;
    std::thread::scope(|scope| -> Result<Vec<_>> {
        let jobs: Vec<_> = (0..threads.min(count))
            .map(|_| {
                scope.spawn(|| -> Result<Vec<_>> {
                    let mut results = vec![];
                    loop {
                        let job = next.fetch_add(1, Ordering::Relaxed);
                        if job >= count {
                            break;
                        }
                        results.push((job, compute(job)?));
                    }
                    Ok(results)
                })
            })
            .collect();
        let mut results = vec![];
        for job in jobs {
            results.extend(
                job.join()
                    .map_err(|_| anyhow::anyhow!("replay worker panicked"))??,
            );
        }
        Ok(results)
    })
}
