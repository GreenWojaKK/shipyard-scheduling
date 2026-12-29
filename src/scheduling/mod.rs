//! Precedence constraints over two events per block. Edge (u,v,d) means t[v] >= t[u] + d.
use crate::prepare::Prepared;

mod operations;
mod precedence;
mod retime;
mod slot;
use self::{operations::operations, precedence::graph, retime::times};
use crate::{geometry::CollisionCache, model::*};
use anyhow::Result;
pub use retime::Timing;
pub(crate) use slot::earliest_slot;

pub fn retime(
    p: &Prepared,
    cache: &mut CollisionCache,
    mut a: Layout,
    mode: Timing,
) -> Result<(Layout, Operations)> {
    let net = graph(p, cache, &a)?;
    times(p, &net, &mut a, mode)?;
    let ops = operations(&a, &net)?;
    Ok((a, ops))
}

#[cfg(test)]
mod tests {
    use super::precedence::Network;
    use super::*;
    #[test]
    fn nested_blocks_enter_and_leave_in_reverse_order() {
        let a = vec![
            Assignment {
                entry: 2,
                exit: 8,
                ..Assignment::default()
            };
            2
        ];
        let net = Network {
            edges: vec![],
            nested: vec![(1, 0)],
        };
        let ops = operations(&a, &net).unwrap();
        assert!(matches!(ops[&2][0], Operation::Entry { block_id: 1, .. }));
        assert!(matches!(ops[&8][0], Operation::Exit { block_id: 0, .. }));
    }
    #[test]
    fn constrained_earliest_and_latest_schedules() -> Result<()> {
        let mut data: Instance =
            serde_json::from_str(include_str!("../../instances/train/prob_1.json"))?;
        data.blocks.truncate(2);
        for b in &mut data.blocks {
            b.release_time = 2;
            b.processing_time = 4;
            b.due_date = 12;
        }
        let p = crate::prepare::prepare(&data)?;
        let mut a = vec![Assignment::default(); 2];
        let mut net = Network {
            edges: vec![(0, 2, 4), (1, 3, 4), (2, 1, 0)],
            nested: vec![],
        };
        times(&p, &net, &mut a, Timing::Earliest)?;
        assert_eq!((a[0].entry, a[1].exit), (2, 10));
        times(&p, &net, &mut a, Timing::Latest)?;
        assert_eq!((a[0].entry, a[1].exit), (4, 12));
        net.edges.push((3, 0, 0));
        assert!(times(&p, &net, &mut a, Timing::Earliest).is_err());
        Ok(())
    }
}
