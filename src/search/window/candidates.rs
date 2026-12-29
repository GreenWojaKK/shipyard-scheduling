use crate::prepare::Prepared;
use crate::{
    geometry::{CollisionCache, Pose, Relation},
    model::*,
};
pub(super) struct WindowCandidates {
    pub rows: Vec<Vec<Position>>,
    pub pairs: Vec<Pair>,
}

pub(super) struct Pair {
    pub first: (usize, usize),
    pub second: (usize, usize),
    pub relation: Relation,
}

pub(super) struct Position {
    pub bay: usize,
    pub pose: Pose,
    pub orientation: usize,
    pub current: bool,
    pub conflicts: Vec<(i64, i64, Relation)>,
}

struct Scored {
    key: [i64; 4],
    position: Position,
}
// n evenly spaced values over [lo, hi] with the last value exactly hi,
// rounded half to even, then sorted and deduplicated.
fn grid(lo: i64, hi: i64, n: usize) -> Vec<i64> {
    if hi <= lo {
        return vec![lo];
    }
    let (lof, hif) = (lo as f64, hi as f64);
    let step = (hif - lof) / (n - 1) as f64;
    let mut vals: Vec<i64> = Vec::with_capacity(n);
    for i in 0..n {
        let v = if i == n - 1 {
            hif
        } else {
            i as f64 * step + lof
        };
        vals.push(v.round_ties_even() as i64);
    }
    vals.sort_unstable();
    vals.dedup();
    vals
}

/// Stable top-k indices for the window ordering key.  Window enumeration can
/// create thousands of rows but the CP-SAT model consumes at most 11
/// exploratory rows.  Keeping only that ordered prefix avoids a
/// full O(n log n) sort while preserving enumeration order on exact ties.
fn select_top_k<F>(rows: &[Scored], k: usize, mut keep: F) -> Vec<usize>
where
    F: FnMut(&Scored) -> bool,
{
    let mut best: Vec<usize> = Vec::with_capacity(k.min(rows.len()));
    for (i, row) in rows.iter().enumerate() {
        if !keep(row) {
            continue;
        }
        let mut lo = 0usize;
        let mut hi = best.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            let j = best[mid];
            if rows[j].key < row.key || (rows[j].key == row.key && j < i) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo < k {
            best.insert(lo, i);
            if best.len() > k {
                best.pop();
            }
        }
    }
    best
}

struct Frozen {
    pose: Pose,
    start: i64,
    end: i64,
}

fn score(
    p: &Prepared,
    cache: &mut CollisionCache,
    block: &Block,
    fixed: &[Frozen],
    mut position: Position,
) -> Scored {
    let mut blocked = 0;
    let mut exclusive = 0;
    for f in fixed {
        // CP-SAT takes the movable interval first.
        let kind = cache.relation(&p.shapes, f.pose, position.pose).reversed();
        match kind {
            Relation::Free => continue,
            Relation::Exclusive => {
                exclusive += 1;
                blocked += (f.end.min(block.due_date) - f.start.max(block.release_time)).max(0);
            }
            _ => {}
        }
        position.conflicts.push((f.start, f.end, kind));
    }
    Scored {
        key: [blocked, exclusive, position.pose.y, position.pose.x],
        position,
    }
}

fn positions(
    p: &Prepared,
    cache: &mut CollisionCache,
    fixed: &[Vec<Frozen>],
    id: usize,
    current: Assignment,
    forced: Option<usize>,
) -> Vec<Position> {
    let mut bays = vec![];
    if let Some(bay) = forced {
        bays.push(bay)
    } else {
        bays.push(current.bay);
        let mut alternatives = p.fits[id].clone();
        alternatives.retain(|&j| j != current.bay);
        let prefs = &p.blocks[id].bay_preferences;
        alternatives.sort_by(|&u, &v| prefs[v].total_cmp(&prefs[u]));
        bays.extend(alternatives.into_iter().take(2));
    }
    let mut scored = vec![];
    for &bay in &bays {
        for orientation in 0..p.blocks[id].shape.len() {
            let shape = p.shapes.id(id, orientation);
            let Some([left, top, right, bottom]) = p.shapes.limits(shape, &p.bays[bay]) else {
                continue;
            };
            let ys = grid(top, bottom, 14);
            for x in grid(left, right, 18) {
                for &y in &ys {
                    let position = Position {
                        bay,
                        orientation,
                        pose: Pose::new(shape, x, y),
                        conflicts: vec![],
                        current: forced.is_none()
                            && (bay, orientation, x, y)
                                == (current.bay, current.orientation, current.x, current.y),
                    };
                    scored.push(score(p, cache, &p.blocks[id], &fixed[bay], position));
                }
            }
        }
    }
    const EXPLORE: usize = 11;
    let selected = if bays.len() == 1 {
        select_top_k(&scored, EXPLORE, |_| true)
    } else {
        let mut own = select_top_k(&scored, EXPLORE * 2 / 3, |s| s.position.bay == current.bay);
        own.extend(select_top_k(&scored, EXPLORE - own.len(), |s| {
            s.position.bay != current.bay
        }));
        own
    };
    let mut slots: Vec<_> = scored.into_iter().map(|s| Some(s.position)).collect();
    let mut out: Vec<_> = selected
        .into_iter()
        .map(|k| slots[k].take().unwrap())
        .collect();
    if forced.is_none() && !out.iter().any(|x| x.current) {
        let position = Position {
            bay: current.bay,
            orientation: current.orientation,
            pose: Pose::new(p.shapes.id(id, current.orientation), current.x, current.y),
            current: true,
            conflicts: vec![],
        };
        out.push(score(p, cache, &p.blocks[id], &fixed[current.bay], position).position);
    }
    out
}

pub(super) fn enumerate(
    p: &Prepared,
    cache: &mut CollisionCache,
    a: &[Assignment],
    ids: &[usize],
    forced: &[(usize, usize)],
) -> WindowCandidates {
    let mut fixed: Vec<Vec<Frozen>> = (0..p.bays.len()).map(|_| vec![]).collect();
    for (i, x) in a.iter().enumerate() {
        if !ids.contains(&i) {
            fixed[x.bay].push(Frozen {
                pose: Pose::new(p.shapes.id(i, x.orientation), x.x, x.y),
                start: x.entry,
                end: x.exit,
            });
        }
    }
    let rows: Vec<_> = ids
        .iter()
        .map(|&id| {
            let bay = forced.iter().find(|&&(i, _)| i == id).map(|&(_, j)| j);
            positions(p, cache, &fixed, id, a[id], bay)
        })
        .collect();
    let mut pairs = vec![];
    for (i, left) in rows.iter().enumerate() {
        for (j, right) in rows.iter().enumerate().skip(i + 1) {
            for (x, u) in left.iter().enumerate() {
                for (y, v) in right.iter().enumerate() {
                    if u.bay != v.bay {
                        continue;
                    }
                    let relation = cache.relation(&p.shapes, u.pose, v.pose);
                    if relation != Relation::Free {
                        pairs.push(Pair {
                            first: (i, x),
                            second: (j, y),
                            relation,
                        })
                    }
                }
            }
        }
    }
    WindowCandidates { rows, pairs }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn movable_and_frozen_pairs_agree_on_the_lower_block() {
        let data:Instance=serde_json::from_str(r#"{
            "bays":[{"width":2,"height":1}],
            "weights":{"w1":100,"w2":1,"w3":1},
            "blocks":[
                {"release_time":0,"due_date":3,"processing_time":3,"workload":1,"bay_preferences":[1],
                 "shape":[{"layers":[[[0,0],[1,0],[1,1],[0,1]]]}]},
                {"release_time":0,"due_date":4,"processing_time":4,"workload":1,"bay_preferences":[1],
                 "shape":[{"layers":[[[0,0],[1,0],[1,1],[0,1]],[[-1,0],[1,0],[1,1],[-1,1]]]}]}
            ]
        }"#).unwrap();
        let p = crate::prepare::prepare(&data).unwrap();
        let mut cache = CollisionCache::default();
        let layout = [
            Assignment {
                exit: 4,
                ..Default::default()
            },
            Assignment {
                x: 1,
                exit: 4,
                ..Default::default()
            },
        ];
        for (i, expected) in [(0, Relation::FirstBelow), (1, Relation::SecondBelow)] {
            let frozen = enumerate(&p, &mut cache, &layout, &[i], &[]);
            let current = frozen.rows[0].iter().find(|c| c.current).unwrap();
            assert_eq!(current.conflicts, [(0, 4, expected)]);
            let both = enumerate(&p, &mut cache, &layout, &[i, 1 - i], &[]);
            let pair = both
                .pairs
                .iter()
                .find(|pair| {
                    both.rows[0][pair.first.1].current && both.rows[1][pair.second.1].current
                })
                .unwrap();
            assert_eq!(pair.relation, expected);
        }
    }
}
