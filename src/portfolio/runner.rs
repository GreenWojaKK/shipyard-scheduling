use super::{
    config::{self, Role, WorkerConfig},
    finish,
};
use crate::{
    cpsat::Sat, model::*, placement::order, selector::Portfolio, strategies, worker::*, Options,
};
use anyhow::{Context, Result};
use std::{sync::mpsc, thread, time::Duration};

type Outcome = (Candidate, Trace);

fn select_best(rows: Vec<Outcome>) -> Result<(Candidate, Vec<Trace>, usize)> {
    let winner = rows
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.0.score.objective.total_cmp(&b.0.score.objective))
        .context("no viable worker")?
        .0;
    let best = rows[winner].0.clone();
    let traces = rows.into_iter().map(|row| row.1).collect();
    Ok((best, traces, winner))
}

fn scouts(p: &Prepared, opts: &Options, limit: Limit) -> Result<Vec<Candidate>> {
    let mut rows = thread::scope(|scope| {
        let tasks: Vec<_> = (0..4)
            .map(|i| {
                scope.spawn(move || -> Result<Vec<Candidate>> {
                    let cfg = WorkerConfig::new(i, opts.seed, None);
                    let mut w = Worker::start(p, cfg, None, None)?;
                    let mut out = vec![];
                    for k in (i..40).step_by(4) {
                        if !w.available(limit) {
                            break;
                        }
                        let ids = order::order(p, k, &mut w.rng);
                        if let Some(a) = w.insert(limit, &ids, None, None, false) {
                            if let Some(c) = w.evaluate(a) {
                                out.push(c)
                            }
                        }
                    }
                    Ok(out)
                })
            })
            .collect();
        let mut rows = vec![];
        for h in tasks {
            rows.extend(h.join().map_err(|_| anyhow::anyhow!("scout panicked"))??);
        }
        Ok::<_, anyhow::Error>(rows)
    })?;
    rows.sort_by(|a, b| a.score.objective.total_cmp(&b.score.objective));
    rows.dedup_by(|a, b| a.layout == b.layout);
    Ok(rows)
}

// A channel exists only for the lifetime of a producer. A failed or timed-out
// producer releases its consumer, which can start from an independent probe.
fn receive(rx: mpsc::Receiver<Handoff>, l: Limit, incumbent: bool) -> Option<Handoff> {
    let timeout = l.remaining() * 0.45;
    if !timeout.is_finite() {
        return rx.recv().ok();
    }
    let mut best = rx.recv_timeout(Duration::from_secs_f64(timeout)).ok()?;
    if incumbent {
        let until = std::time::Instant::now() + Duration::from_secs_f64(l.remaining() * 0.45);
        while let Ok(c) =
            rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
        {
            if c.candidate.score.objective < best.candidate.score.objective {
                best = c
            }
        }
    }
    Some(best)
}

pub fn run(
    p: &Prepared,
    opts: &Options,
    l: Limit,
    portfolio: Portfolio,
    sat: Option<&Sat>,
) -> Result<(Candidate, Vec<Trace>, usize)> {
    let mut arms = config::workers(portfolio, opts.seed, opts.seconds);
    let reserve = match portfolio {
        Portfolio::VeryHighDemand => {
            if l.until.is_some() {
                (45. / opts.seconds).min(0.30)
            } else {
                0.25
            }
        }
        Portfolio::HighDemand if sat.is_some() => 0.15,
        Portfolio::ModerateDemand | Portfolio::HighDemand => 0.08,
        _ => 0.,
    };
    let mut main = l.fraction(0, 1. - reserve);
    let seeds = if portfolio == Portfolio::LowDemand {
        let budget = main.fraction(0, 0.2);
        let rows = scouts(p, opts, budget)?;
        if rows.len() < 10 {
            config::fallback_scout_ranks(&mut arms, opts.seed);
        }
        if main.until.is_none() {
            main.steps -= budget.steps.min(10)
        }
        rows
    } else {
        vec![]
    };
    let rows = thread::scope(|scope| {
        let (incumbent_tx, incumbent_rx) = mpsc::channel();
        let (plan_tx, plan_rx) = mpsc::channel();
        let mut incumbent_rx = Some(incumbent_rx);
        let mut plan_rx = Some(plan_rx);
        let share_incumbent =
            matches!(portfolio, Portfolio::HighDemand | Portfolio::ModerateDemand);
        let mut handles = vec![];
        for cfg in arms {
            let inbox = match cfg.role {
                Role::IncumbentLns => incumbent_rx.take(),
                Role::RebuildThenLns => plan_rx.take(),
                _ => None,
            };
            let sends_incumbent = cfg.id == 2 || (main.until.is_some() && cfg.id == 0);
            let tx = (share_incumbent && sends_incumbent).then(|| incumbent_tx.clone());
            let plan_sender = (cfg.role == Role::PlanProducer).then(|| plan_tx.clone());
            let seed = seeds.get(cfg.scout_rank).cloned().map(|candidate| Handoff {
                candidate,
                plan: None,
            });
            handles.push(scope.spawn(move || -> Result<Outcome> {
                let start = inbox
                    .and_then(|rx| receive(rx, main, cfg.role == Role::IncumbentLns))
                    .or(seed);
                let mut w = Worker::start(p, cfg, sat, start)?;
                w.plan_tx = plan_sender;
                if main.until.is_some() {
                    w.incumbent_tx = tx.clone();
                    w.send_incumbent();
                }
                strategies::run(&mut w, main)?;
                if main.until.is_none() {
                    w.incumbent_tx = tx;
                    w.send_incumbent();
                }
                Ok((w.best, w.trace))
            }))
        }
        drop(incumbent_tx);
        drop(plan_tx);
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| anyhow::anyhow!("worker panicked"))?)
            .collect::<Result<Vec<_>>>()
    })?;
    let (best, mut traces, winner) = select_best(rows)?;
    if reserve == 0. {
        return Ok((best, traces, winner));
    }
    let mut final_limit = l;
    if l.until.is_none() {
        final_limit.steps -= main.steps
    }
    let mut final_worker = Worker::start(
        p,
        traces[winner].config.clone(),
        sat,
        Some(Handoff {
            candidate: best,
            plan: None,
        }),
    )?;
    finish::run(&mut final_worker, portfolio, final_limit)?;
    traces[winner].steps += final_worker.trace.steps;
    let offset = traces[winner].steps - final_worker.trace.steps;
    for mut s in final_worker.trace.stages {
        s.step += offset;
        traces[winner].stages.push(s);
    }
    if final_worker.best.score.objective < traces[winner].score.objective {
        traces[winner].score = final_worker.best.score.clone();
        traces[winner].best_stage = final_worker.trace.best_stage;
    }
    Ok((final_worker.best, traces, winner))
}
