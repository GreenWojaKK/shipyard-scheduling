use super::insertion::Placed;
use crate::geometry::{CollisionCache, Pose, Shapes};

pub(super) fn compact(
    shapes: &Shapes,
    cache: &mut CollisionCache,
    placed: &[Placed],
    mut pose: Pose,
    entry: i64,
) -> Pose {
    let [left, top, _, _] = shapes.items[pose.shape].bbox;
    let min_x = (-left).ceil() as i64;
    let min_y = (-top).ceil() as i64;
    let obstacles: Vec<_> = placed.iter().filter(|e| e.exit > entry).collect();
    let mut steps = 0;
    loop {
        let before = steps;
        for (dx, dy) in [(0, -1), (-1, 0)] {
            while steps < 80 {
                let next = Pose::new(pose.shape, pose.x + dx, pose.y + dy);
                if next.x < min_x || next.y < min_y {
                    break;
                }
                let bbox = shapes.bounds(next);
                if obstacles
                    .iter()
                    .any(|e| e.overlaps_box(bbox) && e.intersects(shapes, cache, next))
                {
                    break;
                }
                pose = next;
                steps += 1;
            }
        }
        if before == steps || steps >= 80 {
            return pose;
        }
    }
}
