use crate::{
    placement::{order, PlacementRequest},
    worker::*,
};

pub fn run(w: &mut Worker, l: Budget) {
    let mut pass = 0;
    while w.available(l) && pass < 400 {
        let k = pass + w.config.multi_start.first_pass;
        let ids = order::order(w.problem, k, &mut w.rng);
        pass += 1;
        let Some(a) = w.insert(l, PlacementRequest::new(&ids, w.config.top_k)) else {
            continue;
        };
        if let Some(c) = w.evaluate(a) {
            w.offer(&c, "multi_start");
        }
    }
    w.progress("multi_start");
}
