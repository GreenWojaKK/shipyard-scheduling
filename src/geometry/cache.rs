use super::{predicates::geom_intersects, relation::classify, Pose, Relation, Shapes};
use std::collections::HashMap;
const MEMO_CAP: usize = 262_144;

#[derive(Default)]
pub(crate) struct CollisionCache {
    intersections: HashMap<(Pose, Pose), bool>,
    relations: HashMap<(Pose, Pose), Relation>,
}

impl CollisionCache {
    pub fn intersects(&mut self, shapes: &Shapes, a: Pose, b: Pose) -> bool {
        if let Some(&v) = self.intersections.get(&(a, b)) {
            return v;
        }
        let v = geom_intersects(
            &shapes.items[a.shape].union,
            a.x as f64,
            a.y as f64,
            &shapes.items[b.shape].union,
            b.x as f64,
            b.y as f64,
        );
        if self.intersections.len() >= MEMO_CAP {
            self.intersections.clear()
        }
        self.intersections.insert((a, b), v);
        v
    }

    pub fn relation(&mut self, shapes: &Shapes, a: Pose, b: Pose) -> Relation {
        if let Some(&v) = self.relations.get(&(a, b)) {
            return v;
        }
        let v = classify(shapes, a, b);
        if self.relations.len() >= MEMO_CAP {
            self.relations.clear()
        }
        self.relations.insert((a, b), v);
        v
    }
}
