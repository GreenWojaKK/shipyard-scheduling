use super::{
    mask::pack_rows,
    predicates::{box_contact, point_in, Geom},
};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(crate) struct Pose {
    pub shape: usize,
    pub x: i64,
    pub y: i64,
}

impl Pose {
    pub fn new(shape: usize, x: i64, y: i64) -> Self {
        Self { shape, x, y }
    }
}

pub(crate) struct OrientedShape {
    pub union: Geom,
    pub layers: Vec<Option<Geom>>, // per layer; None when degenerate
    pub bbox: [f64; 4],            // bbox of all layer vertices in local coordinates
    pub ox: i64,
    pub oy: i64,
    pub mh: usize,
    pub bit_stride: usize,
    pub mask_bits: Vec<u64>,
    pub inner_mask_bits: Vec<u64>,
}

pub(crate) struct Shapes {
    pub res: i64,
    pub items: Arc<Vec<OrientedShape>>,
    shape_index: HashMap<(usize, usize), usize>,
}

impl Shapes {
    pub fn new(res: i64) -> Self {
        Self {
            res,
            items: Arc::new(vec![]),
            shape_index: HashMap::new(),
        }
    }

    pub fn id(&self, block: usize, orientation: usize) -> usize {
        self.shape_index[&(block, orientation)]
    }

    /// Remap local block ids without changing pose ids or duplicating polygon masks.
    pub fn subset(&self, ids: &[usize], blocks: &[crate::model::Block]) -> Self {
        let mut shape_index = HashMap::new();
        for (i, (&original, b)) in ids.iter().zip(blocks).enumerate() {
            for k in 0..b.shape.len() {
                shape_index.insert((i, k), self.id(original, k));
            }
        }
        Self {
            res: self.res,
            items: Arc::clone(&self.items),
            shape_index,
        }
    }

    pub fn add(
        &mut self,
        block: usize,
        orientation: usize,
        union: Geom,
        bbox: [f64; 4],
        layers: Vec<Option<Geom>>,
    ) -> usize {
        let (ox, oy, mw, mh) = {
            let ox = (bbox[0] * self.res as f64).floor() as i64;
            let oy = (bbox[1] * self.res as f64).floor() as i64;
            let w = ((bbox[2] * self.res as f64).ceil() as i64 - ox).max(1);
            let h = ((bbox[3] * self.res as f64).ceil() as i64 - oy).max(1);
            (ox, oy, w as usize, h as usize)
        };
        let mut mask = vec![0u8; mh * mw];
        let mut inner_mask = vec![0u8; mh * mw];
        {
            let u = &union;
            let cs = 1.0 / self.res as f64;
            for r in 0..mh {
                let y0 = (oy + r as i64) as f64 * cs;
                let y1 = y0 + cs;
                for c in 0..mw {
                    let x0 = (ox + c as i64) as f64 * cs;
                    let x1 = x0 + cs;
                    let idx = r * mw + c;
                    if u.bb[0] > x1 || u.bb[2] < x0 || u.bb[1] > y1 || u.bb[3] < y0 {
                        continue;
                    }
                    if box_contact(u, x0, y0, x1, y1) {
                        mask[idx] = 1;
                    } else if point_in(u, 0.0, 0.0, x0, y0) {
                        mask[idx] = 1;
                        inner_mask[idx] = 1;
                    }
                }
            }
        }
        let (bit_stride, mask_bits) = pack_rows(&mask, mh, mw);
        let (inner_mask_stride, inner_mask_bits) = pack_rows(&inner_mask, mh, mw);
        debug_assert_eq!(bit_stride, inner_mask_stride);
        let g = OrientedShape {
            union,
            layers,
            bbox,
            ox,
            oy,
            mh,
            bit_stride,
            mask_bits,
            inner_mask_bits,
        };

        let id = self.items.len();
        Arc::get_mut(&mut self.items)
            .expect("shapes are built before sharing")
            .push(g);
        self.shape_index.insert((block, orientation), id);
        id
    }

    pub fn bounds(&self, pose: Pose) -> [f64; 4] {
        let [l, t, r, b] = self.items[pose.shape].bbox;
        [
            l + pose.x as f64,
            t + pose.y as f64,
            r + pose.x as f64,
            b + pose.y as f64,
        ]
    }

    pub fn limits(&self, shape: usize, bay: &crate::model::Bay) -> Option<[i64; 4]> {
        let [l, t, r, b] = self.items[shape].bbox;
        let left = (-l).ceil() as i64;
        let top = (-t).ceil() as i64;
        let right = (bay.width as f64 - r).floor() as i64;
        let bottom = (bay.height as f64 - b).floor() as i64;
        (left <= right && top <= bottom).then_some([left, top, right, bottom])
    }
}
