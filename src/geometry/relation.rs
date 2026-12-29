use super::{predicates::geom_overlap, Pose, Shapes};

/// Below means the lower block enters first and leaves last during shared occupancy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relation {
    Free,
    Exclusive,
    FirstBelow,
    SecondBelow,
}

impl Relation {
    pub fn reversed(self) -> Self {
        match self {
            Self::FirstBelow => Self::SecondBelow,
            Self::SecondBelow => Self::FirstBelow,
            other => other,
        }
    }
}

pub(super) fn classify(shapes: &Shapes, first: Pose, second: Pose) -> Relation {
    let a = &shapes.items[first.shape];
    let b = &shapes.items[second.shape];
    let mut first_blocked = false;
    let mut second_blocked = false;
    for (i, layer_a) in a.layers.iter().enumerate() {
        let Some(ga) = layer_a else { continue };
        for (j, layer_b) in b.layers.iter().enumerate() {
            let Some(gb) = layer_b else { continue };
            if (j < i || first_blocked) && (i < j || second_blocked) {
                continue;
            }
            if geom_overlap(
                ga,
                first.x as f64,
                first.y as f64,
                gb,
                second.x as f64,
                second.y as f64,
            ) {
                first_blocked |= j >= i;
                second_blocked |= i >= j;
                if first_blocked && second_blocked {
                    return Relation::Exclusive;
                }
            }
        }
    }
    if first_blocked {
        Relation::FirstBelow
    } else if second_blocked {
        Relation::SecondBelow
    } else {
        Relation::Free
    }
}
