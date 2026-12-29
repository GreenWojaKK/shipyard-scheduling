use super::{configure, handoff, scout};
use crate::prepare::Prepared;
use crate::{cpsat::CpSatSolver, model::*, selector::Portfolio, strategies, worker::*, Options};
use anyhow::{Context, Result};
use std::thread;

type Outcome = (Candidate, Trace);

pub(crate) fn select_best(rows: Vec<Outcome>) -> Result<(Candidate, Vec<Trace>, usize)> {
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

pub fn run(
    p: &Prepared,
    opts: &Options,
    l: Budget,
    portfolio: Portfolio,
    sat: Option<&CpSatSolver>,
) -> Result<(Candidate, Vec<Trace>, usize)> {
    let timed = l.until.is_some();
    let composition = configure(portfolio, opts.seed, opts.seconds, timed, sat.is_some());
    let mut workers = composition.workers;
    let mut main = l.fraction(0, 1. - composition.reserve);
    let seeds = if let Some(stage) = composition.scouting {
        let budget = main.fraction(0, stage.share);
        let rows = scout::scouts(p, opts, budget)?;
        if rows.len() < stage.minimum {
            workers = stage.fallback
        }
        if !timed {
            main.steps -= budget.steps.min(scout::PASSES);
        }
        rows
    } else {
        vec![]
    };
    let rows = thread::scope(|scope| {
        let mut handles = vec![];
        let connections = handoff::connect(composition.links, timed);
        for (cfg, ch) in workers.into_iter().zip(connections) {
            let seed = if let Start::Scout(rank) = cfg.start {
                seeds.get(rank).cloned().map(|candidate| Handoff {
                    candidate,
                    plan: None,
                })
            } else {
                None
            };
            handles.push(scope.spawn(move || -> Result<Outcome> {
                let start = ch
                    .inbox
                    .and_then(|rx| handoff::receive(rx, main, cfg.start == Start::Incumbent))
                    .or(seed);
                let mut w = Worker::start(p, cfg, sat, start)?;
                w.plan_tx = ch.plan;
                if timed {
                    w.incumbent_tx = ch.incumbent.clone();
                    w.send_incumbent();
                }
                strategies::run(&mut w, main)?;
                if !timed {
                    w.incumbent_tx = ch.incumbent;
                    w.send_incumbent();
                }
                Ok(w.finish())
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| anyhow::anyhow!("worker panicked"))?)
            .collect::<Result<Vec<_>>>()
    })?;
    let (best, mut traces, winner) = select_best(rows)?;
    if composition.reserve == 0. {
        return Ok((best, traces, winner));
    }
    let mut remaining = l;
    if !timed {
        remaining.steps -= main.steps
    }
    let mut final_worker = Worker::start(
        p,
        workers[winner],
        sat,
        Some(Handoff {
            candidate: best,
            plan: None,
        }),
    )?;
    if final_worker.available(remaining) {
        (composition.finish)(&mut final_worker, remaining)?;
    }
    let (best, tail) = final_worker.finish();
    traces[winner].append(tail);
    Ok((best, traces, winner))
}
