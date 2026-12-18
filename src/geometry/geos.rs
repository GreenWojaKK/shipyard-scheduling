//! GEOS is used only while preparing an instance. No GEOS pointers reach workers.
use super::predicates::{build_geom, Geom};
use anyhow::{ensure, Result};
use libloading::Library;
use std::ffi::{c_char, c_void, CString};
type Ptr = *mut c_void;
macro_rules! api {
    ($($field:ident: $name:ident($($arg:ty),*) -> $ret:ty,)*)=>{
        pub struct Geos {
            ctx: Ptr,
            $($field:unsafe extern "C" fn(Ptr,$($arg),*)->$ret,)*
            _lib: Library,
        }
        impl Geos{
            pub fn new()->Result<Self>{
                let lib=crate::native::library("geos")?;
                // SAFETY: all signatures are from geos_c.h, library outlives symbols.
                unsafe{
                    let init=lib.get::<unsafe extern "C" fn()->Ptr>(b"GEOS_init_r")?;
                    $(let $field=*lib.get::<unsafe extern "C" fn(Ptr,$($arg),*)->$ret>(stringify!($name).as_bytes())?;)*
                    let ctx=init();
                    ensure!(!ctx.is_null(),"GEOS init");
                    Ok(Self{ctx,$($field,)*_lib:lib})
                }
            }
        }
    }
}
api! {
    finish:GEOS_finish_r()->(),
    read:GEOSGeomFromWKT_r(*const c_char)->Ptr,
    free:GEOSGeom_destroy_r(Ptr)->(),
    valid:GEOSisValid_r(Ptr)->c_char,
    buffer:GEOSBuffer_r(Ptr,f64,i32)->Ptr,
    area:GEOSArea_r(Ptr,*mut f64)->i32,
    union:GEOSUnaryUnion_r(Ptr)->Ptr,
    count:GEOSGetNumGeometries_r(Ptr)->i32,
    member:GEOSGetGeometryN_r(Ptr,i32)->Ptr,
    outer:GEOSGetExteriorRing_r(Ptr)->Ptr,
    holes:GEOSGetNumInteriorRings_r(Ptr)->i32,
    inner:GEOSGetInteriorRingN_r(Ptr,i32)->Ptr,
    seq:GEOSGeom_getCoordSeq_r(Ptr)->Ptr,
    size:GEOSCoordSeq_getSize_r(Ptr,*mut u32)->i32,
    xy:GEOSCoordSeq_getXY_r(Ptr,u32,*mut f64,*mut f64)->i32,
    collect:GEOSGeom_createCollection_r(i32,*mut Ptr,u32)->Ptr,
}
impl Drop for Geos {
    fn drop(&mut self) {
        unsafe { (self.finish)(self.ctx) }
    }
}
struct Shape<'a>(&'a Geos, Ptr);
impl Drop for Shape<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.free)(self.0.ctx, self.1) }
    }
}
impl Geos {
    fn own(&self, p: Ptr) -> Result<Shape<'_>> {
        ensure!(!p.is_null(), "GEOS failed to construct polygon");
        Ok(Shape(self, p))
    }
    pub fn prepare(&self, layers: &[Vec<[f64; 2]>]) -> Result<(Geom, f64)> {
        let mut parts = vec![];
        let c = self.ctx;
        let mut area = 0.;
        // SAFETY: input is closed, every owned result is checked and freed once.
        // Rings and coordinate sequences are borrowed from the union.
        unsafe {
            for (idx, ring) in layers.iter().enumerate() {
                if ring.len() < 4 {
                    continue;
                }
                let s = ring
                    .iter()
                    .map(|[x, y]| format!("{x} {y}"))
                    .collect::<Vec<_>>()
                    .join(",");
                let wkt = CString::new(format!("POLYGON (({s}))"))?;
                let mut p = self.own((self.read)(c, wkt.as_ptr()))?;
                if (self.valid)(c, p.1) != 1 {
                    p = self.own((self.buffer)(c, p.1, 0., 16))?;
                }
                if idx == 0 {
                    ensure!((self.area)(c, p.1, &mut area) == 1, "layer area");
                }
                parts.push(p)
            }
            ensure!(!parts.is_empty(), "no polygon layers");
            // GEOS takes ownership of its collection members.
            let mut raw = parts
                .into_iter()
                .map(|p| {
                    let q = p.1;
                    std::mem::forget(p);
                    q
                })
                .collect::<Vec<_>>();
            let collection = self.own((self.collect)(c, 7, raw.as_mut_ptr(), raw.len() as u32))?;
            let union = self.own((self.union)(c, collection.1))?;
            let mut xy = vec![];
            let mut starts = vec![0];
            let mut exterior = vec![];
            for i in 0..(self.count)(c, union.1) {
                let part = (self.member)(c, union.1, i);
                ensure!(!part.is_null(), "missing GEOS polygon");
                exterior.push(xy.len() / 2);
                for k in -1..(self.holes)(c, part) {
                    let r = if k < 0 {
                        (self.outer)(c, part)
                    } else {
                        (self.inner)(c, part, k)
                    };
                    ensure!(!r.is_null(), "empty ring");
                    let seq = (self.seq)(c, r);
                    let mut n = 0;
                    ensure!(
                        !seq.is_null() && (self.size)(c, seq, &mut n) == 1 && n >= 4,
                        "invalid ring"
                    );
                    for j in 0..n {
                        let (mut x, mut y) = (0., 0.);
                        ensure!((self.xy)(c, seq, j, &mut x, &mut y) == 1, "invalid vertex");
                        xy.extend([x, y]);
                    }
                    starts.push(xy.len() / 2);
                }
            }
            ensure!(starts.len() > 1, "empty polygon union");
            Ok((build_geom(&xy, &starts, &exterior), area))
        }
    }
}
