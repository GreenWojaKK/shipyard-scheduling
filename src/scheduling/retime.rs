use super::precedence::Network;
use crate::model::*;
use crate::prepare::Prepared;
use anyhow::{bail, ensure, Result};

#[derive(Clone, Copy, PartialEq)]
pub enum Timing {
    Earliest,
    Latest,
    Keep,
}

pub(super) fn times(p: &Prepared, net: &Network, a: &mut [Assignment], mode: Timing) -> Result<()> {
    if mode == Timing::Keep {
        return Ok(());
    }
    let n = a.len();
    let latest = mode == Timing::Latest;
    let mut t = vec![0; n * 2];
    for (i, b) in p.blocks.iter().enumerate() {
        (t[i], t[i + n]) = if latest {
            (b.due_date - b.processing_time, b.due_date)
        } else {
            (b.release_time, b.release_time + b.processing_time)
        };
    }
    for _ in 0..=2 * n {
        let mut changed = false;
        for &(i, j, d) in &net.edges {
            if t[j] < t[i] + d {
                if latest {
                    t[i] = t[j] - d
                } else {
                    t[j] = t[i] + d
                }
                changed = true;
            }
        }
        if !changed {
            for (i, x) in a.iter_mut().enumerate() {
                ensure!(
                    t[i] >= p.blocks[i].release_time,
                    "latest schedule violates release"
                );
                x.entry = t[i];
                x.exit = t[i + n];
            }
            return Ok(());
        }
    }
    bail!("positive cycle in event graph")
}
