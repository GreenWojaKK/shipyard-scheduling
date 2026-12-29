use crate::{
    geometry::{geos::Geos, predicates::build_geom, Shapes},
    model::*,
};
use anyhow::{ensure, Context, Result};

/// The validator treats the first vertex of the first nonempty layer as the placement origin.
pub(crate) fn anchored(data: &Instance) -> Result<Instance> {
    let mut normalized = Instance {
        bays: data.bays.clone(),
        blocks: data.blocks.clone(),
        weights: data.weights.clone(),
    };
    for shape in normalized.blocks.iter_mut().flat_map(|b| &mut b.shape) {
        shape.layers.retain(|layer| !layer.is_empty());
        let [x, y] = *shape
            .layers
            .iter()
            .flatten()
            .next()
            .context("empty orientation")?;
        for p in shape.layers.iter_mut().flatten() {
            p[0] -= x;
            p[1] -= y;
        }
    }
    Ok(normalized)
}
pub(crate) struct Prepared<'a> {
    pub data: &'a Instance,
    pub orientations: Vec<Vec<usize>>,
    pub shapes: Shapes,
    pub area: Vec<f64>,
    pub fits: Vec<Vec<usize>>,
    pub bbox_area: Vec<f64>,
    pub scale: Vec<f64>,
    pub demand_ratio: f64,
}

impl std::ops::Deref for Prepared<'_> {
    type Target = Instance;
    fn deref(&self) -> &Instance {
        self.data
    }
}

pub(crate) fn prepare(data: &Instance) -> Result<Prepared<'_>> {
    let n = data.blocks.len();
    let m = data.bays.len();
    ensure!(n > 0 && m > 0, "instance needs bays and blocks");
    ensure!(
        data.bays.iter().all(|b| b.width > 0 && b.height > 0),
        "bay dimensions must be positive"
    );
    let avg = data.bays.iter().map(Bay::area).sum::<f64>() / m as f64;
    let mut shapes = Shapes::new(2);
    let geos = Geos::new()?;
    let (mut orientations, mut area, mut fits, mut bbox_area) = (vec![], vec![], vec![], vec![]);
    for (i, b) in data.blocks.iter().enumerate() {
        ensure!(
            b.release_time >= 0
                && b.processing_time > 0
                && b.bay_preferences.len() == m
                && !b.shape.is_empty(),
            "invalid block {i}"
        );
        let mut ok = vec![false; m];
        let mut unique = vec![];
        for (k, s) in b.shape.iter().enumerate() {
            if !b.shape[..k].contains(s) {
                unique.push(k)
            }
            let mut layers = s.layers.clone();
            layers.retain(|l| !l.is_empty());
            for l in &mut layers {
                if l.first() != l.last() {
                    l.push(l[0]);
                }
            }
            let (union, a) = geos
                .prepare(&layers)
                .with_context(|| format!("block {i}, orientation {k}"))?;
            let mut bb = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for &[x, y] in layers.iter().flatten() {
                bb[0] = bb[0].min(x);
                bb[1] = bb[1].min(y);
                bb[2] = bb[2].max(x);
                bb[3] = bb[3].max(y);
            }
            if k == 0 {
                area.push(a);
                bbox_area.push((bb[2] - bb[0]) * (bb[3] - bb[1]));
            }
            let polygons = layers
                .into_iter()
                .map(|l| (l.len() >= 4).then(|| build_geom(l.as_flattened(), &[0, l.len()], &[0])))
                .collect();
            let id = shapes.add(i, k, union, bb, polygons);
            for (j, bay) in data.bays.iter().enumerate() {
                ok[j] |= shapes.limits(id, bay).is_some();
            }
        }
        let choices: Vec<_> = (0..m).filter(|&j| ok[j]).collect();
        ensure!(!choices.is_empty(), "block {i} fits no bay");
        fits.push(choices);
        orientations.push(unique);
    }
    let demand_ratio = crate::selector::demand_ratio(data, &area);
    Ok(Prepared {
        data,
        orientations,
        shapes,
        area,
        fits,
        bbox_area,
        scale: data.bays.iter().map(|b| avg / b.area()).collect(),
        demand_ratio,
    })
}

impl Prepared<'_> {
    pub fn subset<'a>(&self, data: &'a Instance, ids: &[usize]) -> Prepared<'a> {
        assert_eq!(ids.len(), data.blocks.len());
        let area: Vec<_> = ids.iter().map(|&i| self.area[i]).collect();
        Prepared {
            data,
            demand_ratio: crate::selector::demand_ratio(data, &area),
            shapes: self.shapes.subset(ids, &data.blocks),
            orientations: ids.iter().map(|&i| self.orientations[i].clone()).collect(),
            fits: ids.iter().map(|&i| self.fits[i].clone()).collect(),
            bbox_area: ids.iter().map(|&i| self.bbox_area[i]).collect(),
            scale: self.scale.clone(),
            area,
        }
    }

    pub fn score(&self, a: &[Assignment]) -> Score {
        self.data.score_layout(&self.scale, a)
    }

    pub fn candidate(&self, layout: Layout) -> Candidate {
        Candidate {
            score: self.score(&layout),
            layout,
        }
    }
}
