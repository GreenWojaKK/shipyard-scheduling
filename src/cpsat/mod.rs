//! OR-Tools CP-SAT over the public C API. No Python runtime in the solver.
mod plan_bays;
mod proto;
mod window;
use anyhow::{bail, ensure, Result};
use libloading::Library;
pub use plan_bays::plan_bays;
use prost::Message;
use proto::*;
use std::ffi::c_void;
pub use window::repair;

type Solve = unsafe extern "C" fn(*const u8, i32, *const u8, i32, *mut *mut u8, *mut i32);
extern "C" {
    fn free(p: *mut c_void);
}
pub struct Sat {
    solve: Solve,
    _lib: Library,
}
impl Sat {
    pub fn load() -> Result<Self> {
        let lib = crate::native::library("ortools")?;
        let solve = unsafe { *lib.get::<Solve>(b"SolveCpModelWithParameters")? };
        Ok(Self { solve, _lib: lib })
    }
    fn run(&self, m: Model, seconds: f64) -> Result<Option<Vec<i64>>> {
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
type Terms = Vec<(i32, i64)>;
const INF: i64 = i64::MAX;
impl Model {
    fn var(&mut self, l: i64, h: i64) -> i32 {
        let k = self.vars.len() as i32;
        self.vars.push(Variable { domain: vec![l, h] });
        k
    }
    fn bit(&mut self) -> i32 {
        self.var(0, 1)
    }
    fn hint(&mut self, x: i32, value: i64) {
        let h = self.hint.get_or_insert_default();
        h.vars.push(x);
        h.values.push(value);
    }
    fn constraint(&mut self, terms: Terms, lo: i64, hi: i64, when: &[i32]) {
        let (vars, coeffs) = terms.into_iter().unzip();
        self.constraints.push(Constraint {
            enforcement: when.to_vec(),
            linear: Some(Linear {
                vars,
                coeffs,
                domain: vec![lo, hi],
            }),
        })
    }
    fn exactly_one(&mut self, terms: &[i32]) {
        self.constraint(terms.iter().map(|&v| (v, 1)).collect(), 1, 1, &[])
    }
    fn minimize(&mut self, terms: Terms) {
        let (vars, coeffs) = terms.into_iter().filter(|t| t.1 != 0).unzip();
        self.objective = Some(Objective { vars, coeffs })
    }
    fn balance(&mut self, loads: Vec<Terms>, fixed: &[i64], w: i64, objective: &mut Terms) {
        let bound =
            loads.iter().flatten().map(|t| t.1.abs()).sum::<i64>() + fixed.iter().sum::<i64>() + 1;
        let vars = loads
            .into_iter()
            .enumerate()
            .map(|(i, mut row)| {
                let x = self.var(0, bound);
                row.push((x, -1));
                self.constraint(row, -fixed[i], -fixed[i], &[]);
                x
            })
            .collect::<Vec<_>>();
        let z = self.var(0, bound);
        for &a in &vars {
            for &b in &vars {
                if a != b {
                    self.constraint(vec![(z, 1), (a, -1), (b, 1)], 0, INF, &[]);
                }
            }
        }
        objective.push((z, w));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry,
        model::*,
        placement::{self, Request},
        scheduling::{self, Timing},
    };
    #[test]
    fn native_bay_assignment_and_window_models() -> Result<()> {
        let sat = match Sat::load() {
            Ok(s) => s,
            Err(err) if std::env::var_os("YARD_ORTOOLS_LIB").is_none() => {
                eprintln!("Optional OR-Tools integration unavailable: {err}");
                return Ok(());
            }
            Err(err) => return Err(err),
        };
        let data: Instance =
            serde_json::from_str(include_str!("../../instances/train/prob_1.json"))?;
        let p = geometry::prepare::prepare(&data)?;
        let mut e = p.engine.clone();
        let order: Vec<_> = (0..p.blocks.len()).collect();
        let a = placement::construct(
            &p,
            &mut e,
            Request {
                order: &order,
                fixed: None,
                plan: None,
                lock_bays: false,
                enforce_start_floor: false,
                fast: true,
                base_top_k: 1,
                deadline: None,
                fixed_width: true,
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
