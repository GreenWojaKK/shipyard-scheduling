use crate::geometry::Relation;
use std::collections::BTreeSet;
// The first block is already placed, the second is being inserted.
pub(crate) fn earliest_slot(r_b: i64, p_b: i64, conflicts: &[(i64, i64, Relation)]) -> (i64, i64) {
    if conflicts.is_empty() {
        return (r_b, r_b + p_b);
    }
    let feasible = |t: i64| -> Option<i64> {
        let mut f_b = t + p_b;
        for _ in 0..conflicts.len() + 2 {
            let mut changed = false;
            for &(s_e, f_e, kind) in conflicts {
                if f_e <= t {
                    continue;
                }
                if f_b <= s_e {
                    continue;
                }
                if kind == Relation::FirstBelow && s_e <= t && f_b <= f_e {
                    continue;
                }
                if kind == Relation::SecondBelow && t <= s_e {
                    if f_b < f_e {
                        f_b = f_e;
                        changed = true;
                    }
                    continue;
                }
                return None;
            }
            if !changed {
                return Some(f_b);
            }
        }
        None
    };
    let mut t_after = r_b;
    for &(_, f_e, _) in conflicts {
        if f_e > t_after {
            t_after = f_e;
        }
    }
    let mut cands: BTreeSet<i64> = BTreeSet::new();
    cands.insert(r_b);
    for &(s_e, f_e, kind) in conflicts {
        if f_e > r_b {
            cands.insert(f_e);
        }
        if kind == Relation::FirstBelow && s_e > r_b {
            cands.insert(s_e);
        }
    }
    let mut best = (t_after, t_after + p_b);
    for &t in cands.iter() {
        if t >= t_after {
            break;
        }
        if let Some(f_b) = feasible(t) {
            if f_b < best.1 || (f_b == best.1 && t < best.0) {
                best = (t, f_b);
            }
            break;
        }
    }
    best
}
