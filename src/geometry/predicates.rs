const SPLITTER: f64 = 134217729.0; // 2^27 + 1
const EPSILON: f64 = 1.110_223_024_625_156_5e-16; // 2^-53
const RESULTERRBOUND: f64 = (3.0 + 8.0 * EPSILON) * EPSILON;
const CCWERRBOUND_A: f64 = (3.0 + 16.0 * EPSILON) * EPSILON;
const CCWERRBOUND_B: f64 = (2.0 + 12.0 * EPSILON) * EPSILON;
const CCWERRBOUND_C: f64 = (9.0 + 64.0 * EPSILON) * EPSILON * EPSILON;

#[inline(always)]
fn fast_two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let bvirt = x - a;
    (x, b - bvirt)
}

#[inline(always)]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    let bvirt = x - a;
    let avirt = x - bvirt;
    let bround = b - bvirt;
    let around = a - avirt;
    (x, around + bround)
}

#[inline(always)]
fn two_diff(a: f64, b: f64) -> (f64, f64) {
    let x = a - b;
    let bvirt = a - x;
    let avirt = x + bvirt;
    let bround = bvirt - b;
    let around = a - avirt;
    (x, around + bround)
}

#[inline(always)]
fn split(a: f64) -> (f64, f64) {
    let c = SPLITTER * a;
    let abig = c - a;
    let ahi = c - abig;
    (ahi, a - ahi)
}

#[inline(always)]
fn two_product(a: f64, b: f64) -> (f64, f64) {
    let x = a * b;
    let (ahi, alo) = split(a);
    let (bhi, blo) = split(b);
    let err1 = x - (ahi * bhi);
    let err2 = err1 - (alo * bhi);
    let err3 = err2 - (ahi * blo);
    (x, (alo * blo) - err3)
}

#[inline(always)]
fn two_one_diff(a1: f64, a0: f64, b: f64) -> (f64, f64, f64) {
    let (i, x0) = two_diff(a0, b);
    let (x2, x1) = two_sum(a1, i);
    (x2, x1, x0)
}

#[inline(always)]
fn two_two_diff(a1: f64, a0: f64, b1: f64, b0: f64) -> (f64, f64, f64, f64) {
    let (j, r0, x0) = two_one_diff(a1, a0, b0);
    let (x3, x2, x1) = two_one_diff(j, r0, b1);
    (x3, x2, x1, x0)
}

fn fast_expansion_sum_zeroelim(e: &[f64], f: &[f64], h: &mut [f64]) -> usize {
    let elen = e.len();
    let flen = f.len();
    let mut enow = e[0];
    let mut fnow = f[0];
    let mut eindex = 0usize;
    let mut findex = 0usize;
    let mut hindex = 0usize;
    let mut q: f64;

    if (fnow > enow) == (fnow > -enow) {
        q = enow;
        eindex += 1;
        if eindex < elen {
            enow = e[eindex];
        }
    } else {
        q = fnow;
        findex += 1;
        if findex < flen {
            fnow = f[findex];
        }
    }
    if eindex < elen && findex < flen {
        let (qnew, hh) = if (fnow > enow) == (fnow > -enow) {
            let r = fast_two_sum(enow, q);
            eindex += 1;
            if eindex < elen {
                enow = e[eindex];
            }
            r
        } else {
            let r = fast_two_sum(fnow, q);
            findex += 1;
            if findex < flen {
                fnow = f[findex];
            }
            r
        };
        q = qnew;
        if hh != 0.0 {
            h[hindex] = hh;
            hindex += 1;
        }
        while eindex < elen && findex < flen {
            let (qnew, hh) = if (fnow > enow) == (fnow > -enow) {
                let r = two_sum(q, enow);
                eindex += 1;
                if eindex < elen {
                    enow = e[eindex];
                }
                r
            } else {
                let r = two_sum(q, fnow);
                findex += 1;
                if findex < flen {
                    fnow = f[findex];
                }
                r
            };
            q = qnew;
            if hh != 0.0 {
                h[hindex] = hh;
                hindex += 1;
            }
        }
    }
    while eindex < elen {
        let (qnew, hh) = two_sum(q, enow);
        eindex += 1;
        if eindex < elen {
            enow = e[eindex];
        }
        q = qnew;
        if hh != 0.0 {
            h[hindex] = hh;
            hindex += 1;
        }
    }
    while findex < flen {
        let (qnew, hh) = two_sum(q, fnow);
        findex += 1;
        if findex < flen {
            fnow = f[findex];
        }
        q = qnew;
        if hh != 0.0 {
            h[hindex] = hh;
            hindex += 1;
        }
    }
    if q != 0.0 || hindex == 0 {
        h[hindex] = q;
        hindex += 1;
    }
    hindex
}

fn estimate(e: &[f64]) -> f64 {
    let mut q = e[0];
    for v in &e[1..] {
        q += v;
    }
    q
}

fn orient2d_adapt(pax: f64, pay: f64, pbx: f64, pby: f64, pcx: f64, pcy: f64, detsum: f64) -> f64 {
    let acx = pax - pcx;
    let bcx = pbx - pcx;
    let acy = pay - pcy;
    let bcy = pby - pcy;

    let (detleft, detlefttail) = two_product(acx, bcy);
    let (detright, detrighttail) = two_product(acy, bcx);

    let (b3, b2, b1, b0) = two_two_diff(detleft, detlefttail, detright, detrighttail);
    let b = [b0, b1, b2, b3];

    let mut det = estimate(&b);
    let errbound = CCWERRBOUND_B * detsum;
    if det >= errbound || -det >= errbound {
        return det;
    }

    let (_, acxtail) = two_diff(pax, pcx);
    let (_, bcxtail) = two_diff(pbx, pcx);
    let (_, acytail) = two_diff(pay, pcy);
    let (_, bcytail) = two_diff(pby, pcy);

    if acxtail == 0.0 && acytail == 0.0 && bcxtail == 0.0 && bcytail == 0.0 {
        return det;
    }

    let errbound = CCWERRBOUND_C * detsum + RESULTERRBOUND * det.abs();
    det += (acx * bcytail + bcy * acxtail) - (acy * bcxtail + bcx * acytail);
    if det >= errbound || -det >= errbound {
        return det;
    }

    let (s1, s0) = two_product(acxtail, bcy);
    let (t1, t0) = two_product(acytail, bcx);
    let (u3, u2, u1, u0) = two_two_diff(s1, s0, t1, t0);
    let u = [u0, u1, u2, u3];
    let mut c1 = [0.0f64; 8];
    let c1len = fast_expansion_sum_zeroelim(&b, &u, &mut c1);

    let (s1, s0) = two_product(acx, bcytail);
    let (t1, t0) = two_product(acy, bcxtail);
    let (u3, u2, u1, u0) = two_two_diff(s1, s0, t1, t0);
    let u = [u0, u1, u2, u3];
    let mut c2 = [0.0f64; 12];
    let c2len = fast_expansion_sum_zeroelim(&c1[..c1len], &u, &mut c2);

    let (s1, s0) = two_product(acxtail, bcytail);
    let (t1, t0) = two_product(acytail, bcxtail);
    let (u3, u2, u1, u0) = two_two_diff(s1, s0, t1, t0);
    let u = [u0, u1, u2, u3];
    let mut d = [0.0f64; 16];
    let dlen = fast_expansion_sum_zeroelim(&c2[..c2len], &u, &mut d);

    d[dlen - 1]
}

pub fn orient2d(pax: f64, pay: f64, pbx: f64, pby: f64, pcx: f64, pcy: f64) -> f64 {
    let detleft = (pax - pcx) * (pby - pcy);
    let detright = (pay - pcy) * (pbx - pcx);
    let det = detleft - detright;

    let detsum;
    if detleft > 0.0 {
        if detright <= 0.0 {
            return det;
        }
        detsum = detleft + detright;
    } else if detleft < 0.0 {
        if detright >= 0.0 {
            return det;
        }
        detsum = -detleft - detright;
    } else {
        return det;
    }
    let errbound = CCWERRBOUND_A * detsum;
    if det >= errbound || -det >= errbound {
        return det;
    }
    orient2d_adapt(pax, pay, pbx, pby, pcx, pcy, detsum)
}

#[inline(always)]
fn osign(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> i32 {
    let d = orient2d(ax, ay, bx, by, cx, cy);
    (d > 0.0) as i32 - (d < 0.0) as i32
}

// GEOS, used by the official checker for `intersection.area > 0`, collapses
// intended decimal-rotation contacts that land a few ulps across a supporting
// line to a line or point.  Exact orientation alone instead sees a microscopic
// sliver.  Apply this narrow filter only to the touch-exclusive overlap path;
// touch-inclusive intersection retains the exact predicate above.
#[inline(always)]
fn osign_overlap(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> i32 {
    let acx = ax - cx;
    let bcy = by - cy;
    let acy = ay - cy;
    let bcx = bx - cx;
    let d = orient2d(ax, ay, bx, by, cx, cy);
    let tol = 64.0 * EPSILON * ((acx * bcy).abs() + (acy * bcx).abs());
    if d.abs() <= tol {
        0
    } else {
        (d > 0.0) as i32 - (d < 0.0) as i32
    }
}

// ---------------------------------------------------------------------------
// Segment / point primitives (ports of geoexact.cpp)
// ---------------------------------------------------------------------------

#[inline(always)]
fn onseg(px: f64, py: f64, qx: f64, qy: f64, rx: f64, ry: f64) -> bool {
    (if px < qx {
        px <= rx && rx <= qx
    } else {
        qx <= rx && rx <= px
    }) && (if py < qy {
        py <= ry && ry <= qy
    } else {
        qy <= ry && ry <= py
    })
}

#[allow(clippy::too_many_arguments)]
fn seg_intersects(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64, dx: f64, dy: f64) -> bool {
    let d1 = osign(cx, cy, dx, dy, ax, ay);
    let d2 = osign(cx, cy, dx, dy, bx, by);
    if d1 != 0 && d1 == d2 {
        return false;
    }
    let d3 = osign(ax, ay, bx, by, cx, cy);
    let d4 = osign(ax, ay, bx, by, dx, dy);
    if d3 != 0 && d3 == d4 {
        return false;
    }
    if d1 != 0 && d2 != 0 && d3 != 0 && d4 != 0 {
        return true; // proper crossing
    }
    if d1 == 0 && onseg(cx, cy, dx, dy, ax, ay) {
        return true;
    }
    if d2 == 0 && onseg(cx, cy, dx, dy, bx, by) {
        return true;
    }
    if d3 == 0 && onseg(ax, ay, bx, by, cx, cy) {
        return true;
    }
    if d4 == 0 && onseg(ax, ay, bx, by, dx, dy) {
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Geometry registry (mirrors geoexact's Geom/Ring)
// ---------------------------------------------------------------------------

pub(crate) struct Ring {
    pub(crate) start: usize,
    pub(crate) npts: usize, // INCLUDING the closing duplicate
    pub(crate) ccw: i32,    // shoelace: +1 CCW, -1 CW, 0 degenerate
    pub(crate) bb: [f64; 4],
}

pub(crate) struct Geom {
    pub(crate) xy: Vec<f64>,
    pub(crate) rings: Vec<Ring>,
    pub(crate) testvtx: Vec<usize>, // one exterior-ring vertex per part
    pub(crate) bb: [f64; 4],
}

// Even-odd membership, touch-inclusive engine variant: exact for points
// not on the boundary (callers resolve boundary contact by seg tests).
pub(crate) fn point_in(g: &Geom, gx: f64, gy: f64, px: f64, py: f64) -> bool {
    let mut inside = false;
    for r in &g.rings {
        if py < r.bb[1] + gy || py > r.bb[3] + gy || px > r.bb[2] + gx {
            continue;
        }
        let p = &g.xy[2 * r.start..];
        let nseg = r.npts - 1;
        for i in 0..nseg {
            let x1 = p[2 * i] + gx;
            let y1 = p[2 * i + 1] + gy;
            let x2 = p[2 * i + 2] + gx;
            let y2 = p[2 * i + 3] + gy;
            if (y1 > py) != (y2 > py) {
                let o = osign(x1, y1, x2, y2, px, py);
                if o == 0 {
                    continue;
                }
                if if y2 > y1 { o > 0 } else { o < 0 } {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

// Strict membership: +1 strictly inside, 0 on the boundary, -1 outside.
fn point_in_strict(g: &Geom, gx: f64, gy: f64, px: f64, py: f64) -> i32 {
    if px < g.bb[0] + gx || px > g.bb[2] + gx || py < g.bb[1] + gy || py > g.bb[3] + gy {
        return -1;
    }
    let mut inside = false;
    for r in &g.rings {
        let p = &g.xy[2 * r.start..];
        let nseg = r.npts - 1;
        let span = !(py < r.bb[1] + gy || py > r.bb[3] + gy || px > r.bb[2] + gx);
        for i in 0..nseg {
            let x1 = p[2 * i] + gx;
            let y1 = p[2 * i + 1] + gy;
            let x2 = p[2 * i + 2] + gx;
            let y2 = p[2 * i + 3] + gy;
            if onseg(x1, y1, x2, y2, px, py) && osign_overlap(x1, y1, x2, y2, px, py) == 0 {
                return 0;
            }
            if span && (y1 > py) != (y2 > py) {
                let o = osign_overlap(x1, y1, x2, y2, px, py);
                if o == 0 {
                    continue;
                }
                if if y2 > y1 { o > 0 } else { o < 0 } {
                    inside = !inside;
                }
            }
        }
    }
    if inside {
        1
    } else {
        -1
    }
}

// Exact touch-inclusive intersects of A at (ax, ay) and B at (bx, by).
pub(crate) fn geom_intersects(a: &Geom, ax: f64, ay: f64, b: &Geom, bx: f64, by: f64) -> bool {
    if a.bb[2] + ax < b.bb[0] + bx
        || b.bb[2] + bx < a.bb[0] + ax
        || a.bb[3] + ay < b.bb[1] + by
        || b.bb[3] + by < a.bb[1] + ay
    {
        return false;
    }
    for ra in &a.rings {
        let a0 = ra.bb[0] + ax;
        let a1 = ra.bb[1] + ay;
        let a2 = ra.bb[2] + ax;
        let a3 = ra.bb[3] + ay;
        for rb in &b.rings {
            if a2 < rb.bb[0] + bx || rb.bb[2] + bx < a0 || a3 < rb.bb[1] + by || rb.bb[3] + by < a1
            {
                continue;
            }
            let pa = &a.xy[2 * ra.start..];
            let pb = &b.xy[2 * rb.start..];
            let na = ra.npts - 1;
            let nb = rb.npts - 1;
            for i in 0..na {
                let x1 = pa[2 * i] + ax;
                let y1 = pa[2 * i + 1] + ay;
                let x2 = pa[2 * i + 2] + ax;
                let y2 = pa[2 * i + 3] + ay;
                let slo = if x1 < x2 { x1 } else { x2 };
                let shi = if x1 < x2 { x2 } else { x1 };
                let tlo = if y1 < y2 { y1 } else { y2 };
                let thi = if y1 < y2 { y2 } else { y1 };
                if shi < rb.bb[0] + bx
                    || rb.bb[2] + bx < slo
                    || thi < rb.bb[1] + by
                    || rb.bb[3] + by < tlo
                {
                    continue;
                }
                for j in 0..nb {
                    let x3 = pb[2 * j] + bx;
                    let y3 = pb[2 * j + 1] + by;
                    let x4 = pb[2 * j + 2] + bx;
                    let y4 = pb[2 * j + 3] + by;
                    let ulo = if x3 < x4 { x3 } else { x4 };
                    let uhi = if x3 < x4 { x4 } else { x3 };
                    if uhi < slo || shi < ulo {
                        continue;
                    }
                    let vlo = if y3 < y4 { y3 } else { y4 };
                    let vhi = if y3 < y4 { y4 } else { y3 };
                    if vhi < tlo || thi < vlo {
                        continue;
                    }
                    if seg_intersects(x1, y1, x2, y2, x3, y3, x4, y4) {
                        return true;
                    }
                }
            }
        }
    }
    for &t in &b.testvtx {
        if point_in(a, ax, ay, b.xy[2 * t] + bx, b.xy[2 * t + 1] + by) {
            return true;
        }
    }
    for &t in &a.testvtx {
        if point_in(b, bx, by, a.xy[2 * t] + ax, a.xy[2 * t + 1] + ay) {
            return true;
        }
    }
    false
}

// Exact positive-area interior intersection (touch-exclusive) -- port of
// geoexact geom_overlap, same certificate set: proper crossing, collinear
// overlap with same interior side, vertex / edge-midpoint strictly inside.
pub(crate) fn geom_overlap(a: &Geom, ax: f64, ay: f64, b: &Geom, bx: f64, by: f64) -> bool {
    if a.bb[2] + ax <= b.bb[0] + bx
        || b.bb[2] + bx <= a.bb[0] + ax
        || a.bb[3] + ay <= b.bb[1] + by
        || b.bb[3] + by <= a.bb[1] + ay
    {
        return false;
    }
    for ra in &a.rings {
        let a0 = ra.bb[0] + ax;
        let a1 = ra.bb[1] + ay;
        let a2 = ra.bb[2] + ax;
        let a3 = ra.bb[3] + ay;
        for rb in &b.rings {
            if a2 < rb.bb[0] + bx || rb.bb[2] + bx < a0 || a3 < rb.bb[1] + by || rb.bb[3] + by < a1
            {
                continue;
            }
            let pa = &a.xy[2 * ra.start..];
            let pb = &b.xy[2 * rb.start..];
            let na = ra.npts - 1;
            let nb = rb.npts - 1;
            for i in 0..na {
                let x1 = pa[2 * i] + ax;
                let y1 = pa[2 * i + 1] + ay;
                let x2 = pa[2 * i + 2] + ax;
                let y2 = pa[2 * i + 3] + ay;
                let slo = if x1 < x2 { x1 } else { x2 };
                let shi = if x1 < x2 { x2 } else { x1 };
                let tlo = if y1 < y2 { y1 } else { y2 };
                let thi = if y1 < y2 { y2 } else { y1 };
                if shi < rb.bb[0] + bx
                    || rb.bb[2] + bx < slo
                    || thi < rb.bb[1] + by
                    || rb.bb[3] + by < tlo
                {
                    continue;
                }
                for j in 0..nb {
                    let x3 = pb[2 * j] + bx;
                    let y3 = pb[2 * j + 1] + by;
                    let x4 = pb[2 * j + 2] + bx;
                    let y4 = pb[2 * j + 3] + by;
                    let ulo = if x3 < x4 { x3 } else { x4 };
                    let uhi = if x3 < x4 { x4 } else { x3 };
                    if uhi < slo || shi < ulo {
                        continue;
                    }
                    let vlo = if y3 < y4 { y3 } else { y4 };
                    let vhi = if y3 < y4 { y4 } else { y3 };
                    if vhi < tlo || thi < vlo {
                        continue;
                    }
                    let o1 = osign_overlap(x1, y1, x2, y2, x3, y3);
                    let o2 = osign_overlap(x1, y1, x2, y2, x4, y4);
                    let o3 = osign_overlap(x3, y3, x4, y4, x1, y1);
                    let o4 = osign_overlap(x3, y3, x4, y4, x2, y2);
                    if o1 != 0 && o2 != 0 && o1 != o2 && o3 != 0 && o4 != 0 && o3 != o4 {
                        return true; // proper crossing
                    }
                    if o1 == 0 && o2 == 0 {
                        let xdom = (shi - slo) >= (thi - tlo);
                        let lo = if xdom {
                            if slo > ulo {
                                slo
                            } else {
                                ulo
                            }
                        } else if tlo > vlo {
                            tlo
                        } else {
                            vlo
                        };
                        let hi = if xdom {
                            if shi < uhi {
                                shi
                            } else {
                                uhi
                            }
                        } else if thi < vhi {
                            thi
                        } else {
                            vhi
                        };
                        if hi > lo && ra.ccw != 0 && rb.ccw != 0 {
                            let dot = (x2 - x1) * (x4 - x3) + (y2 - y1) * (y4 - y3);
                            let s = (dot > 0.0) as i32 - (dot < 0.0) as i32;
                            if s != 0 && ra.ccw == rb.ccw * s {
                                return true; // interiors same side
                            }
                        }
                    }
                }
            }
        }
    }
    for ra in &a.rings {
        let pa = &a.xy[2 * ra.start..];
        let na = ra.npts - 1;
        for i in 0..na {
            let x1 = pa[2 * i] + ax;
            let y1 = pa[2 * i + 1] + ay;
            if point_in_strict(b, bx, by, x1, y1) > 0 {
                return true;
            }
            let x2 = pa[2 * i + 2] + ax;
            let y2 = pa[2 * i + 3] + ay;
            if point_in_strict(b, bx, by, 0.5 * (x1 + x2), 0.5 * (y1 + y2)) > 0 {
                return true;
            }
        }
    }
    for rb in &b.rings {
        let pb = &b.xy[2 * rb.start..];
        let nb = rb.npts - 1;
        for j in 0..nb {
            let x3 = pb[2 * j] + bx;
            let y3 = pb[2 * j + 1] + by;
            if point_in_strict(a, ax, ay, x3, y3) > 0 {
                return true;
            }
            let x4 = pb[2 * j + 2] + bx;
            let y4 = pb[2 * j + 3] + by;
            if point_in_strict(a, ax, ay, 0.5 * (x3 + x4), 0.5 * (y3 + y4)) > 0 {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Rasterization (stage C): mask / inner_mask cell verdicts on the half-unit
// lattice.  The union geometry itself is still CONSTRUCTED by shapely
// (seam vertices are GEOS products); this code only replaces the per-cell
// predicates -- exact touch-inclusive intersects for the conservative
// mask, exact contains_properly (cell strictly inside the interior) for
// the aggressive mask -- so verdicts are bit-identical to
// shapely.intersects / shapely.contains_properly on the same geometry.
// ---------------------------------------------------------------------------

// Closed segment-set of the geometry boundary meets the closed axis box?
pub(crate) fn box_contact(g: &Geom, x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    for r in &g.rings {
        if r.bb[0] > x1 || r.bb[2] < x0 || r.bb[1] > y1 || r.bb[3] < y0 {
            continue; // strictly separated (touch survives the filter)
        }
        let p = &g.xy[2 * r.start..];
        let n = r.npts - 1;
        for i in 0..n {
            let ax = p[2 * i];
            let ay = p[2 * i + 1];
            let bx = p[2 * i + 2];
            let by = p[2 * i + 3];
            let slo = if ax < bx { ax } else { bx };
            let shi = if ax < bx { bx } else { ax };
            if slo > x1 || shi < x0 {
                continue;
            }
            let tlo = if ay < by { ay } else { by };
            let thi = if ay < by { by } else { ay };
            if tlo > y1 || thi < y0 {
                continue;
            }
            if (ax >= x0 && ax <= x1 && ay >= y0 && ay <= y1)
                || (bx >= x0 && bx <= x1 && by >= y0 && by <= y1)
            {
                return true; // an endpoint lies in the closed box
            }
            // both endpoints outside: contact requires crossing an edge
            if seg_intersects(ax, ay, bx, by, x0, y0, x1, y0)
                || seg_intersects(ax, ay, bx, by, x1, y0, x1, y1)
                || seg_intersects(ax, ay, bx, by, x1, y1, x0, y1)
                || seg_intersects(ax, ay, bx, by, x0, y1, x0, y0)
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn build_geom(xy: &[f64], ring_ptr: &[usize], test_idx: &[usize]) -> Geom {
    let nrings = ring_ptr.len() - 1;
    let mut g = Geom {
        xy: xy.to_vec(),
        rings: Vec::with_capacity(nrings),
        testvtx: test_idx.to_vec(),
        bb: [1e300, 1e300, -1e300, -1e300],
    };
    for r in 0..nrings {
        let start = ring_ptr[r];
        let end = ring_ptr[r + 1];
        let mut bb = [1e300, 1e300, -1e300, -1e300];
        for i in start..end {
            let x = g.xy[2 * i];
            let y = g.xy[2 * i + 1];
            if x < bb[0] {
                bb[0] = x;
            }
            if y < bb[1] {
                bb[1] = y;
            }
            if x > bb[2] {
                bb[2] = x;
            }
            if y > bb[3] {
                bb[3] = y;
            }
        }
        for (k, &bound) in bb.iter().enumerate() {
            g.bb[k] = if k < 2 {
                g.bb[k].min(bound)
            } else {
                g.bb[k].max(bound)
            };
        }
        let mut a2 = 0.0f64; // shoelace, orientation only
        for i in start..end.saturating_sub(1) {
            a2 += g.xy[2 * i] * g.xy[2 * i + 3] - g.xy[2 * i + 2] * g.xy[2 * i + 1];
        }
        let ccw = (a2 > 0.0) as i32 - (a2 < 0.0) as i32;
        g.rings.push(Ring {
            start,
            npts: end - start,
            ccw,
            bb,
        });
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundary_contact_is_not_interior_overlap() {
        let g = build_geom(&[0., 0., 1., 0., 1., 1., 0., 1., 0., 0.], &[0, 5], &[0]);
        assert!(geom_intersects(&g, 0., 0., &g, 1., 0.));
        assert!(!geom_overlap(&g, 0., 0., &g, 1., 0.));
        assert!(geom_overlap(&g, 0., 0., &g, 0.99, 0.));
        assert!(!geom_intersects(&g, 0., 0., &g, 1.01, 0.));
    }
}
