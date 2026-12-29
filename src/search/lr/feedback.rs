use crate::model::{Candidate, Plan};
pub(super) fn update(
    plan: &Plan,
    c: &Candidate,
    price: &mut [f64],
    prox: &mut Option<Vec<i64>>,
    w1: f64,
) -> bool {
    let actual: Vec<_> = c.layout.iter().map(|x| x.entry).collect();
    let mut same = prox.as_ref() == Some(&actual);
    for (i, u) in price.iter_mut().enumerate() {
        let v = (*u + 0.03 * w1 * (plan.start[i] - actual[i]) as f64).clamp(-0.5 * w1, 0.5 * w1);
        same &= *u == v;
        *u = v;
    }
    *prox = Some(actual);
    same
}
