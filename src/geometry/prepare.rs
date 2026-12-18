use super::{geos::Geos, predicates::build_geom};
use crate::{
    model::*,
    placement::engine::{BlockMeta, Engine},
};
use anyhow::{ensure, Context, Result};

pub(crate) fn prepare(data: &Instance) -> Result<Prepared<'_>> {
    let n = data.blocks.len();
    let m = data.bays.len();
    ensure!(n > 0 && m > 0, "instance needs bays and blocks");
    ensure!(
        data.bays.iter().all(|b| b.width > 0 && b.height > 0),
        "bay dimensions must be positive"
    );
    let avg = data.bays.iter().map(Bay::area).sum::<f64>() / m as f64;
    let mut engine = Engine::new(
        2,
        data.bays.iter().map(|b| b.width).collect(),
        data.bays.iter().map(|b| b.height).collect(),
    );
    let geos = Geos::new()?;
    let (mut meta, mut area, mut fits, mut bbox_area) = (vec![], vec![], vec![], vec![]);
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
                unique.push(k as i32)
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
            for (j, bay) in data.bays.iter().enumerate() {
                ok[j] |= (-bb[0]).ceil() <= (bay.width as f64 - bb[2]).floor()
                    && (-bb[1]).ceil() <= (bay.height as f64 - bb[3]).floor();
            }
            engine.add_geo(i as i32, k as i32, Some(union), bb);
            for l in layers {
                let shape =
                    (l.len() >= 4).then(|| build_geom(l.as_flattened(), &[0, l.len()], &[0]));
                engine.add_layer(i as i32, k as i32, shape);
            }
        }
        let choices: Vec<_> = (0..m).filter(|&j| ok[j]).collect();
        ensure!(!choices.is_empty(), "block {i} fits no bay");
        fits.push(choices);
        meta.push(BlockMeta {
            r: b.release_time,
            d: b.due_date,
            p: b.processing_time,
            wl: b.workload,
            prefs: b.bay_preferences.clone(),
            oi_uniq: unique,
            n_orient: b.shape.len(),
        })
    }
    let demand_ratio = crate::selector::demand_ratio(data, &area);
    Ok(Prepared {
        data,
        meta,
        engine,
        area,
        fits,
        bbox_area,
        scale: data.bays.iter().map(|b| avg / b.area()).collect(),
        demand_ratio,
    })
}
