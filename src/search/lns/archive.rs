use crate::model::*;
use crate::prepare::Prepared;
use rand::Rng;
use std::collections::BTreeMap;

type Cell = [i32; 8];

pub struct Archive {
    reference: Candidate,
    cells: BTreeMap<Cell, Candidate>,
}

impl Archive {
    pub fn new(c: &Candidate) -> Self {
        Self {
            reference: c.clone(),
            cells: BTreeMap::from([([0; 8], c.clone())]),
        }
    }

    pub fn select(&self, rng: &mut impl Rng) -> Candidate {
        self.cells
            .values()
            .nth(rng.gen_range(0..self.cells.len()))
            .unwrap()
            .clone()
    }

    pub fn offer(&mut self, p: &Prepared, c: &Candidate) {
        let mut cell = [0; 8];
        let mut sum = vec![0; p.bays.len()];
        let mut worst = (0, 0);
        for (i, (x, y)) in self.reference.layout.iter().zip(&c.layout).enumerate() {
            let b = &p.blocks[i];
            let desc = |a: &Assignment| {
                let bay = &p.bays[a.bay];
                let t = (a.exit - b.due_date).max(0);
                let q = (a.entry - b.release_time).max(0);
                (
                    (4 * a.x / bay.width, 4 * a.y / bay.height, a.orientation),
                    ((4 * t + b.processing_time - 1) / b.processing_time).min(4),
                    (4 * q / (b.due_date - b.processing_time - b.release_time).max(1)).min(4),
                )
            };
            let (pos1, t1, q1) = desc(x);
            let (pos2, t2, q2) = desc(y);
            cell[0] += i32::from(x.bay != y.bay);
            cell[1] += i32::from((t1 > 0) != (t2 > 0));
            cell[2] += i32::from(t1 != t2);
            cell[3] += i32::from(q1 != q2);
            cell[4] += i32::from(pos1 != pos2);
            cell[5] += i32::from(t2 > 0) - i32::from(t1 > 0);
            let late = (y.exit - b.due_date).max(0);
            sum[y.bay] += late;
            if late > worst.0 {
                worst = (late, i)
            }
        }
        for v in &mut cell[..6] {
            *v = v.signum()
                * ((8. * (v.abs() as f64).ln_1p() / (p.blocks.len() as f64).ln_1p()) as i32)
                    .clamp(1, 7);
        }
        if worst.0 > 0 {
            cell[6] = sum.iter().enumerate().max_by_key(|(_, v)| *v).unwrap().0 as i32 + 1;
            let rank = p
                .blocks
                .iter()
                .filter(|b| b.due_date < p.blocks[worst.1].due_date)
                .count();
            cell[7] = (rank * 4 / p.blocks.len()) as i32 + 1;
        }
        if self
            .cells
            .get(&cell)
            .is_none_or(|v| c.score.objective < v.score.objective)
        {
            self.cells.insert(cell, c.clone());
        }
    }
}
