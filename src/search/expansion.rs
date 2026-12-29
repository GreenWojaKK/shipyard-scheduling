use crate::{
    geometry::{CollisionCache, Pose, Relation},
    model::{Assignment, Instance, Layout, Plan},
    placement::{self, PlacementRequest},
    prepare::Prepared,
    scheduling::{earliest_slot, retime, Timing},
    worker::Budget,
};

/// Local block ids stay fixed as the active prefix grows.
pub struct Expansion {
    pub order: Vec<usize>,
    pub data: Instance,
}

impl Expansion {
    pub fn new(p: &Prepared, plan: &Plan, areas: &[f64]) -> Self {
        let mut order: Vec<_> = (0..p.blocks.len()).collect();
        let volume = |i: usize| areas[i] * p.blocks[i].processing_time as f64;
        order.sort_by(|&a, &b| {
            plan.start[a]
                .cmp(&plan.start[b])
                .then_with(|| volume(b).total_cmp(&volume(a)))
                .then(a.cmp(&b))
        });
        Self {
            order,
            data: Instance {
                bays: p.bays.clone(),
                blocks: Vec::with_capacity(p.blocks.len()),
                weights: p.weights.clone(),
            },
        }
    }

    pub fn extend(&mut self, p: &Prepared, end: usize) {
        let added = &self.order[self.data.blocks.len()..end];
        self.data
            .blocks
            .extend(added.iter().map(|&id| p.blocks[id].clone()));
        self.data.weights.w2 = if end == self.order.len() {
            p.weights.w2
        } else {
            0.
        };
    }

    pub fn restore(&self, layout: Layout) -> Layout {
        assert_eq!(layout.len(), self.order.len());
        let mut full = vec![Assignment::default(); layout.len()];
        for (&id, a) in self.order.iter().zip(layout) {
            full[id] = a;
        }
        full
    }
}

/// The LR plan supplies the admission order only. Verify every extended layout
/// against the layer relations before giving it to the annealer.
pub(crate) fn sequential(
    p: &Prepared,
    cache: &mut CollisionCache,
    mut base: Layout,
    top_k: usize,
    budget: Budget,
) -> anyhow::Result<Option<(Layout, bool)>> {
    let ids: Vec<_> = (base.len()..p.blocks.len()).collect();
    base.resize(p.blocks.len(), Assignment::default());
    let Some(layout) = placement::construct(
        p,
        cache,
        PlacementRequest {
            fixed: Some(&base),
            deadline: budget.until,
            ..PlacementRequest::new(&ids, top_k)
        },
    ) else {
        return Ok(None);
    };
    schedule_batch(p, cache, layout, &ids).map(Some)
}

fn schedule_batch(
    p: &Prepared,
    cache: &mut CollisionCache,
    mut layout: Layout,
    ids: &[usize],
) -> anyhow::Result<(Layout, bool)> {
    if let Ok((layout, _)) = retime(p, cache, layout.clone(), Timing::Earliest) {
        return Ok((layout, false));
    }
    // A mask/union conflict list can miss a layer constraint. Keep every
    // placement and rebuild the new intervals directly from the exact pairs.
    let pose = |i: usize, a: Assignment| Pose::new(p.shapes.id(i, a.orientation), a.x, a.y);
    for &i in ids {
        let a = layout[i];
        let mut conflicts = Vec::new();
        for (j, &b) in layout[..i].iter().enumerate() {
            if b.bay != a.bay {
                continue;
            }
            let relation = cache.relation(&p.shapes, pose(j, b), pose(i, a));
            if relation != Relation::Free {
                conflicts.push((b.entry, b.exit, relation));
            }
        }
        let block = &p.blocks[i];
        (layout[i].entry, layout[i].exit) =
            earliest_slot(block.release_time, block.processing_time, &conflicts);
    }
    Ok((retime(p, cache, layout, Timing::Earliest)?.0, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_keeps_positions_and_separates_conflicting_intervals() {
        let mut instance: Instance = serde_json::from_str(
            r#"{
            "bays":[{"width":4,"height":3}],
            "weights":{"w1":1,"w2":1,"w3":1},
            "blocks":[{"release_time":0,"due_date":6,"processing_time":3,"workload":1,
            "bay_preferences":[1],"shape":[{"layers":[[[0,0],[2,0],[2,2],[0,2]]]}]}]
        }"#,
        )
        .unwrap();
        instance.blocks.push(instance.blocks[0].clone());
        let p = crate::prepare::prepare(&instance).unwrap();
        let mut cache = CollisionCache::default();
        let overlap = vec![
            Assignment {
                x: 1,
                y: 1,
                entry: 0,
                exit: 3,
                ..Default::default()
            };
            2
        ];
        let (layout, repaired) = schedule_batch(&p, &mut cache, overlap, &[1]).unwrap();
        assert!(repaired);
        assert_eq!((layout[0].entry, layout[0].exit), (0, 3));
        assert_eq!((layout[1].entry, layout[1].exit), (3, 6));
        assert!(layout
            .iter()
            .all(|a| (a.x, a.y, a.orientation, a.bay) == (1, 1, 0, 0)));
        assert!(!schedule_batch(&p, &mut cache, layout, &[1]).unwrap().1);
    }
}
