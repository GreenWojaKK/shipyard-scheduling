use crate::prepare::Prepared;

pub mod chain;
mod ranking;
use crate::model::*;
pub(crate) use ranking::ranked_moves;
pub(crate) fn neighbors(
    p: &Prepared,
    a: &[Assignment],
    moves: &[(usize, usize)],
    limit: usize,
) -> Vec<usize> {
    let mut members = moves.iter().map(|v| v.0).collect::<Vec<_>>();
    let mut rows = vec![];
    for &(id, bay) in moves {
        let b = &p.blocks[id];
        for (i, x) in a.iter().enumerate() {
            if x.bay != bay || members.contains(&i) {
                continue;
            }
            let overlap = b.due_date.min(x.exit) - b.release_time.max(x.entry);
            if overlap > 0 {
                rows.push((-overlap, i));
            }
        }
    }
    rows.sort_unstable();
    for (_, i) in rows {
        if members.len() >= limit {
            break;
        }
        if !members.contains(&i) {
            members.push(i)
        }
    }
    members
}
