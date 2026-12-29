mod feedback;
mod restart;
use crate::{
    model::*,
    placement::{order, PlacementRequest},
    planning::{self, LrInput},
    worker::*,
};

use restart::RESTARTS;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RestartPolicy {
    StopOnStall,
    Restart,
}

pub fn place_plan(
    w: &mut Worker,
    l: Budget,
    plan: &Plan,
    cfg: LrConfig,
    bucket_days: i64,
    stage: &'static str,
) -> Option<Candidate> {
    let mut ids = order::planned(w.problem, plan, bucket_days);
    if cfg.order == Order::Jittered {
        let noise = order::priority(w.problem, w.config.seed);
        let key = |i: usize| plan.start[i] as f64 + noise[i];
        ids.sort_by(|&i, &j| key(i).total_cmp(&key(j)));
    }
    let layout = w.insert(
        l,
        PlacementRequest {
            plan: Some(plan),
            starts: cfg.starts,
            ..PlacementRequest::new(&ids, w.config.top_k)
        },
    )?;
    let c = w.problem.candidate(layout.clone());
    let compact = w.evaluate(layout)?;
    w.offer(&compact, stage);
    Some(c)
}

pub fn run(w: &mut Worker, l: Budget, cfg: LrConfig, policy: RestartPolicy) {
    let restart = policy == RestartPolicy::Restart;
    let round_cap = cfg.rounds.unwrap_or(200);
    let mut price = vec![0_f64; w.problem.blocks.len()];
    let mut prox: Option<Vec<i64>> = None;
    let mut lambda = vec![];
    let mut stalled = 0;
    let mut perturb = 0;
    let mut phase_round = 0;
    let mut capacity_ratio = w.capacity_ratio.clone();
    let mut bucket_days = cfg.bucket_days;
    let mut best_for_consumer: Option<Handoff> = None;
    let mut best_lambda = vec![];
    let mut first = vec![];
    let mut best_value = f64::INFINITY;
    let start = std::time::Instant::now();
    let one_third = if l.until.is_some() {
        l.remaining() / 3.
    } else {
        f64::INFINITY
    };
    let mut capacity_cut_pending = cfg.reduce_capacity;
    for round in 0..round_cap {
        if !w.available(l) {
            break;
        }
        if restart
            && capacity_cut_pending
            && round > 0
            && (start.elapsed().as_secs_f64() >= one_third
                || (l.until.is_none() && round >= (l.steps / 3).max(1)))
        {
            let k = if w.problem.demand_ratio < 0.95 {
                0.9
            } else {
                0.95
            };
            capacity_ratio = w
                .capacity_ratio
                .iter()
                .map(|a| (a * k).clamp(0.25, 1.))
                .collect();
            price.fill(0.);
            prox = None;
            lambda.clear();
            capacity_cut_pending = false;
            stalled = 0;
            w.trace.restarts += 1;
        }
        let params = LrInput {
            capacity_ratio: &capacity_ratio,
            price: &price,
            prox: prox.as_deref(),
            iterations: cfg.iterations,
            deadline: l.until,
        };
        let Some(plan) = planning::lr(w.problem, params, &mut lambda) else {
            break;
        };
        if first.is_empty() {
            first = lambda.clone();
        }
        let selected = if bucket_days == 0 && !cfg.bucket_cycle.is_empty() {
            cfg.bucket_cycle[round % cfg.bucket_cycle.len()]
        } else {
            bucket_days
        };
        let Some(c) = place_plan(w, l, &plan, cfg, selected, "lr") else {
            break;
        };
        w.trace.lr_rounds += 1;
        phase_round += 1;
        if c.score.objective < best_value {
            best_value = c.score.objective;
            if restart {
                best_lambda = lambda.clone();
            }
            if w.plan_tx.is_some() {
                best_for_consumer = Some(Handoff {
                    candidate: c.clone(),
                    plan: Some(plan.clone()),
                });
            }
        }
        if w.plan_tx
            .as_ref()
            .is_some_and(|tx| round + 1 >= tx.after_round)
        {
            send_plan(w, &mut best_for_consumer)
        }

        let same = feedback::update(&plan, &c, &mut price, &mut prox, w.problem.weights.w1);
        stalled = if same { stalled + 1 } else { 0 };
        if !restart && stalled >= 2 {
            break;
        }
        if restart && (stalled >= 2 || phase_round >= if perturb == 0 { 12 } else { 3 }) {
            let Some(restart) = RESTARTS.get(perturb) else {
                break;
            };
            capacity_ratio = w.capacity_ratio.clone();
            bucket_days = cfg.bucket_days;
            lambda = best_lambda.clone();
            restart.apply(
                w.problem,
                &first,
                &mut capacity_ratio,
                &mut bucket_days,
                &mut lambda,
            );
            w.trace.restarts += 1;
            perturb += 1;
            phase_round = 0;
            price.fill(0.);
            prox = None;
            stalled = 0;
        }
    }
    send_plan(w, &mut best_for_consumer);
    w.progress("lr")
}

fn send_plan(w: &mut Worker, handoff: &mut Option<Handoff>) {
    if let (Some(sender), Some(payload)) = (w.plan_tx.take(), handoff.take()) {
        let _ = sender.tx.send(payload);
    }
}
