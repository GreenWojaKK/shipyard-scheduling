pub(crate) mod engine;
pub(crate) mod order;
pub(crate) mod window;
use crate::model::*;
use std::time::Instant;

pub struct Request<'a> {
    pub order: &'a [usize],
    pub fixed: Option<&'a [Assignment]>,
    pub plan: Option<&'a Plan>,
    pub lock_bays: bool,
    pub enforce_start_floor: bool,
    pub fast: bool,
    pub base_top_k: usize,
    pub deadline: Option<Instant>,
    pub fixed_width: bool,
}
pub fn construct(p: &Prepared, engine: &mut engine::Engine, req: Request) -> Option<Layout> {
    let n = p.blocks.len();
    let mut inserting = vec![false; n];
    for &i in req.order {
        inserting[i] = true;
    }
    let mut layout = req
        .fixed
        .map_or_else(|| vec![Assignment::default(); n], |a| a.to_vec());
    let fixed: Vec<_> = layout
        .iter()
        .enumerate()
        .filter(|(i, _)| !inserting[*i])
        .map(|(i, a)| {
            [
                i as i64,
                a.bay as i64,
                a.x,
                a.y,
                a.orientation as i64,
                a.entry,
                a.exit,
            ]
        })
        .collect();
    let order = req.order.iter().map(|&i| i as i32).collect::<Vec<_>>();
    let w = &p.weights;
    let prm = engine::Params {
        max_xs: if req.fast { 4 } else { 24 },
        max_ys: if req.fast { 3 } else { 16 },
        base_top_k: if req.fast { 1 } else { req.base_top_k },
        nest_top_k: if req.fast { 0 } else { 4 },
        slide: !req.fast,
        w1: w.w1,
        w2: w.w2,
        w3: w.w3,
        bay_prior: vec![],
        bay_prior_strength: 0.,
        bay_prior_active: false,
        deadline: req.deadline,
        timelimit: if req.fixed_width {
            f64::INFINITY
        } else {
            req.deadline.map_or(60., |d| {
                d.saturating_duration_since(Instant::now())
                    .as_secs_f64()
                    .max(0.001)
            })
        },
    };
    let plan = req.plan.map(|plan| engine::PlanIn {
        start: &plan.start,
        bay: &plan.bay,
        target_w: 0.3 * w.w1,
        bays: req.lock_bays,
    });
    let mut out = vec![0; n * 6];
    let mut locked;
    let meta = if let Some(plan) = req.plan.filter(|_| req.enforce_start_floor) {
        locked = p.meta.clone();
        for (b, &s) in locked.iter_mut().zip(&plan.start) {
            b.r = b.r.max(s);
        }
        &locked
    } else {
        &p.meta
    };
    if engine::run(engine, meta, &order, &fixed, plan, &prm, &mut out) != 0 {
        return None;
    }
    for &i in req.order {
        let z = &out[6 * i..];
        layout[i] = Assignment {
            bay: z[0] as usize,
            x: z[1],
            y: z[2],
            orientation: z[3] as usize,
            entry: z[4],
            exit: z[5],
        };
    }
    Some(layout)
}
