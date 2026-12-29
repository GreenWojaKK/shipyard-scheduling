//! OR-Tools CP-SAT over the public C API.
mod model;
pub(crate) use model::INF;
pub(crate) use proto::Model;
mod proto;
use anyhow::{bail, ensure, Result};
use libloading::Library;
use prost::Message;
use proto::*;
use std::ffi::c_void;

type Solve = unsafe extern "C" fn(*const u8, i32, *const u8, i32, *mut *mut u8, *mut i32);
extern "C" {
    fn free(p: *mut c_void);
}

pub struct CpSatSolver {
    solve: Solve,
    _lib: Library,
}

impl CpSatSolver {
    pub fn load() -> Result<Self> {
        let lib = crate::native::library("ortools")?;
        let solve = unsafe { *lib.get::<Solve>(b"SolveCpModelWithParameters")? };
        Ok(Self { solve, _lib: lib })
    }
    pub(crate) fn run(&self, m: Model, seconds: f64) -> Result<Option<Vec<i64>>> {
        if seconds < 0.001 {
            return Ok(None);
        }
        let request = m.encode_to_vec();
        let params = Parameters {
            wall: Some(seconds),
            deterministic: Some(seconds.max(0.05)),
            seed: Some(0),
            workers: Some(1),
        }
        .encode_to_vec();
        let (mut res, mut size) = (std::ptr::null_mut(), 0);
        // SAFETY: the C API borrows both request buffers for this call, returning
        // a malloc-allocated response. Decode before releasing with the matching CRT.
        let decoded = unsafe {
            (self.solve)(
                request.as_ptr(),
                request.len().try_into()?,
                params.as_ptr(),
                params.len().try_into()?,
                &mut res,
                &mut size,
            );
            ensure!(!res.is_null(), "CP-SAT returned no buffer");
            let v = Response::decode(std::slice::from_raw_parts(res, size.max(0) as usize));
            free(res.cast());
            v?
        };
        match decoded.status {
            2 | 4 => {
                ensure!(
                    decoded.solution.len() == m.vars.len(),
                    "wrong assignment size"
                );
                Ok(Some(decoded.solution))
            }
            0 | 3 => Ok(None),
            _ => bail!("CP-SAT model error: {}", decoded.info),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::CollisionCache,
        model::*,
        placement::{self, PlacementRequest},
        scheduling::{self, Timing},
        search::{reassignment::plan_bays, window::model::repair},
    };
    #[test]
    fn native_bay_assignment_and_window_models() -> Result<()> {
        let sat = match CpSatSolver::load() {
            Ok(s) => s,
            Err(err) if std::env::var_os("YARD_ORTOOLS_LIB").is_none() => {
                eprintln!("Optional OR-Tools integration unavailable: {err}");
                return Ok(());
            }
            Err(err) => return Err(err),
        };
        let data: Instance =
            serde_json::from_str(include_str!("../../instances/train/prob_1.json"))?;
        let p = crate::prepare::prepare(&data)?;
        let mut e = CollisionCache::default();
        let order: Vec<_> = (0..p.blocks.len()).collect();
        let a = placement::construct(
            &p,
            &mut e,
            PlacementRequest {
                fast: true,
                ..PlacementRequest::new(&order, 1)
            },
        )
        .unwrap();
        let bays = plan_bays(&sat, &p, &a, 2.)?.expect("feasible assignment");
        for (i, j) in bays.iter().enumerate() {
            assert!(p.fits[i].contains(j));
        }
        let new = repair(&sat, &p, &mut e, &a, &[0, 1, 2], &[], 2.)?.expect("window solution");
        assert_eq!(new[3..], a[3..]);
        scheduling::retime(&p, &mut e, new, Timing::Keep)?;
        Ok(())
    }
}
