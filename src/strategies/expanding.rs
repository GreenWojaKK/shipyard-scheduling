use crate::{
    model::{Candidate, Layout},
    planning::{self, LrInput},
    portfolio::runner::select_best,
    prepare::Prepared,
    scheduling::{retime, Timing},
    search::{
        annealing::Annealing,
        expansion::{self, Expansion},
    },
    selector::Strategy,
    worker::{Budget, Horizon, Trace, Worker, WorkerConfig},
    Options,
};
use anyhow::{Context, Result};
use std::{mem, thread, time::Instant};

pub(crate) fn run(
    p: &Prepared,
    opts: &Options,
    budget: Budget,
) -> Result<(Candidate, Vec<Trace>, usize)> {
    #[cfg(feature = "l2o")]
    let policy = opts.removal.load()?;
    let size = opts.horizon_size.unwrap_or(20);
    // In split-budget runs, geometry setup is outside both clocks, as in crossover.
    let engine = opts.plan_seconds.map(|_| Annealing::new(p.data, &p.scale));
    let start = Instant::now();
    let plan_limit = opts
        .plan_seconds
        .map_or(budget, |s| Budget::from_options(s, None));
    let mut workers = thread::scope(|scope| {
        let handles: Vec<_> = (0..opts.workers)
            .map(|id| {
                scope.spawn(move || {
                    let mut cfg = WorkerConfig::new(id, opts.seed, Some(Strategy::Expanding));
                    cfg.horizon_size = size;
                    Worker::start(p, cfg, None, None)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .map_err(|_| anyhow::anyhow!("probe worker panicked"))?
            })
            .collect::<Result<Vec<_>>>()
    })?;
    if !plan_limit.expired(0) {
        let n = p.blocks.len();
        let plan = planning::lr(
            p,
            LrInput {
                capacity_ratio: &workers[0].capacity_ratio,
                price: &vec![0.; n],
                prox: None,
                iterations: workers[0].config.lr.iterations,
                deadline: plan_limit.until,
            },
            &mut Vec::new(),
        );
        if let Some(plan) = plan {
            for w in &mut workers {
                w.trace.lr_rounds = 1;
            }
            let engine = engine.unwrap_or_else(|| Annealing::new(p.data, &p.scale));
            #[cfg(feature = "l2o")]
            let mut engine = engine.with_sampling(opts.snapshots.is_some());
            #[cfg(feature = "l2o")]
            {
                engine.policy = policy;
            }
            let expansion = Expansion::new(p, &plan, engine.areas());
            workers[0]
                .trace
                .admission_order
                .clone_from(&expansion.order);
            let split = opts.plan_seconds.is_some();
            if split {
                workers[0].trace.plan_seconds = Some(start.elapsed().as_secs_f64());
            }
            let search = Instant::now();
            let limit = if split {
                Budget::from_options(opts.seconds, None)
            } else {
                budget
            };
            expand(p, &mut workers, limit, &engine, expansion, opts)?;
            if split {
                workers[0].trace.search_seconds = Some(search.elapsed().as_secs_f64());
            }
            #[cfg(feature = "l2o")]
            if let Some(path) = &opts.snapshots {
                engine.write_samples(path, opts.seed, opts.workers)?;
            }
        }
    }
    select_best(workers.into_iter().map(Worker::finish).collect())
}

fn expand(
    p: &Prepared,
    workers: &mut [Worker],
    budget: Budget,
    engine: &Annealing,
    mut expansion: Expansion,
    opts: &Options,
) -> Result<()> {
    let n = p.blocks.len();
    let count = n.div_ceil(workers[0].config.horizon_size);
    // The crossover uses the full insertion width, even near the deadline.
    let insertion = if opts.plan_seconds.is_some() {
        Budget {
            until: None,
            ..budget
        }
    } else {
        budget
    };
    let ends: Vec<_> = (1..=count).map(|k| k * n / count).collect();
    let mut weight: f64 = ends.iter().map(|&x| (x as f64).powi(2)).sum();
    let mut layouts = vec![Layout::new(); workers.len()];
    for (k, end) in ends.into_iter().enumerate() {
        let done = workers.iter().map(|w| w.steps).max().unwrap();
        if budget.expired(done) {
            return Ok(());
        }
        let share = (end as f64).powi(2);
        let stage = budget.fraction(done, share / weight);
        weight -= share;
        expansion.extend(p, end);
        let ids = &expansion.order[..end];
        let active = p.subset(&expansion.data, ids);
        let Some(added) = insert_batch(&active, workers, &mut layouts, insertion)? else {
            return Ok(());
        };
        let mut initial = Vec::with_capacity(added.len());
        let mut input = Vec::with_capacity(added.len());
        let mut repaired = Vec::with_capacity(added.len());
        for (layout, repair) in added {
            let score = active.score(&layout);
            input.push((layout, score.objective));
            initial.push(score);
            repaired.push(repair);
        }
        let limit = Budget {
            until: stage.until,
            steps: if budget.until.is_some() {
                usize::MAX
            } else {
                stage
                    .steps
                    .min(budget.steps.saturating_sub(count - k - 1))
                    .saturating_sub(done + 1)
            },
        };
        let phase_seed = opts.seed.wrapping_add(((k + 1) as u64) << 32);
        let results = engine.improve(ids, &input, phase_seed, limit)?;
        for (i, (layout, mut stats)) in results.into_iter().enumerate() {
            let w = &mut workers[i];
            stats.repaired = repaired[i];
            let accepted = active.score(&layout).objective <= initial[i].objective
                && retime(&active, &mut w.cache, layout.clone(), Timing::Keep).is_ok();
            stats.discarded = !accepted;
            layouts[i] = if accepted {
                layout
            } else {
                mem::take(&mut input[i].0)
            };
            w.steps += 1 + stats.iterations;
            w.trace.horizons.push(Horizon {
                blocks: end,
                attempts: stats.iterations,
                initial: initial[i].clone(),
                best: active.score(&layouts[i]),
                sa: stats,
            });
        }
    }
    for (w, layout) in workers.iter_mut().zip(layouts) {
        let candidate = p.candidate(expansion.restore(layout));
        w.offer(&candidate, "expanding_sa");
        w.progress("expanding_sa");
    }
    Ok(())
}

fn insert_batch(
    p: &Prepared,
    workers: &mut [Worker],
    layouts: &mut [Layout],
    budget: Budget,
) -> Result<Option<Vec<(Layout, bool)>>> {
    thread::scope(|scope| {
        let handles: Vec<_> = workers
            .iter_mut()
            .zip(layouts)
            .map(|(w, base)| {
                scope.spawn(move || {
                    expansion::sequential(p, &mut w.cache, mem::take(base), w.config.top_k, budget)
                })
            })
            .collect();
        let rows = handles
            .into_iter()
            .map(|h| {
                h.join()
                    .map_err(|_| anyhow::anyhow!("insertion worker panicked"))?
            })
            .collect::<Result<Vec<_>>>()
            .with_context(|| format!("expand to {} blocks", p.blocks.len()))?;
        Ok(rows.into_iter().collect())
    })
}
