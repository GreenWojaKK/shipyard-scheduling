use crate::model::{Assignment, Block, Plan};
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub enum StartPolicy {
    Free,
    Target,
    TargetWithFloor,
}

#[derive(Clone, Copy, Default)]
pub enum BayPolicy<'a> {
    #[default]
    Free,
    Fixed(&'a [(usize, usize)]),
}

impl BayPolicy<'_> {
    pub fn fixed(&self, i: usize) -> Option<usize> {
        match self {
            Self::Free => None,
            Self::Fixed(moves) => moves.iter().find(|(id, _)| *id == i).map(|&(_, bay)| bay),
        }
    }
}

pub struct PlacementRequest<'a> {
    pub order: &'a [usize],
    pub fixed: Option<&'a [Assignment]>,
    pub starts: StartPolicy,
    pub plan: Option<&'a Plan>,
    pub bays: BayPolicy<'a>,
    pub fast: bool,
    pub top_k: usize,
    pub deadline: Option<Instant>,
}
impl<'a> PlacementRequest<'a> {
    pub fn new(order: &'a [usize], top_k: usize) -> Self {
        Self {
            order,
            top_k,
            fast: false,
            starts: StartPolicy::Free,
            bays: BayPolicy::Free,
            plan: None,
            fixed: None,
            deadline: None,
        }
    }
    pub(super) fn dates(&self, id: usize, block: &Block) -> (i64, Option<i64>) {
        let release = block.release_time;
        match (self.starts, self.plan) {
            (StartPolicy::Free, _) | (_, None) => (release, None),
            (policy, Some(plan)) => {
                let t = plan.start[id];
                if t == i64::MIN {
                    return (release, None);
                }
                (
                    if matches!(policy, StartPolicy::TargetWithFloor) {
                        release.max(t)
                    } else {
                        release
                    },
                    Some(t),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::CollisionCache, model::Instance, placement::construct, prepare::prepare,
    };

    #[test]
    fn targets_and_fixed_bays_are_independent() {
        let data: Instance = serde_json::from_str(
            r#"{
            "bays":[{"width":1,"height":1},{"width":1,"height":1}],
            "weights":{"w1":1,"w2":0,"w3":10},
            "blocks":[{"release_time":2,"due_date":12,"processing_time":3,"workload":1,
            "bay_preferences":[10,0],"shape":[{"layers":[[[0,0],[1,0],[1,1],[0,1]]]}]}]
        }"#,
        )
        .unwrap();
        let problem = prepare(&data).unwrap();
        let plan = Plan {
            start: vec![6],
            bay: vec![1],
        };
        let mut cache = CollisionCache::default();
        for (starts, expected) in [
            (StartPolicy::Free, (2, None)),
            (StartPolicy::Target, (2, Some(6))),
            (StartPolicy::TargetWithFloor, (6, Some(6))),
        ] {
            for (bays, bay) in [(BayPolicy::Free, 0), (BayPolicy::Fixed(&[(0, 1)]), 1)] {
                let request = PlacementRequest {
                    plan: Some(&plan),
                    starts,
                    bays,
                    ..PlacementRequest::new(&[0], 8)
                };
                assert_eq!(request.dates(0, &data.blocks[0]), expected);
                let layout = construct(&problem, &mut cache, request).unwrap();
                assert_eq!((layout[0].bay, layout[0].entry), (bay, expected.0));
            }
        }
    }
}
