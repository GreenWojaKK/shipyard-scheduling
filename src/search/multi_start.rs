use crate::{placement::order, worker::*};
pub fn run(w: &mut Worker, l: Limit) {
    let mut pass = 0;
    while w.available(l) && pass < 400 {
        let k = if w.trace.config.scout_rank == 0 {
            pass
        } else {
            pass + 4
        };
        let ids = order::order(w.p, k, &mut w.rng);
        pass += 1;
        let Some(a) = w.insert(l, &ids, None, None, false) else {
            continue;
        };
        if let Some(c) = w.evaluate(a) {
            w.offer(&c, "multi_start");
        }
    }
    w.progress("multi_start");
}
