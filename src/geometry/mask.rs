pub(crate) fn pack_rows(mask: &[u8], h: usize, w: usize) -> (usize, Vec<u64>) {
    let stride = w.div_ceil(64);
    let mut bits = vec![0u64; h * stride];
    for r in 0..h {
        for c in 0..w {
            if mask[r * w + c] != 0 {
                bits[r * stride + c / 64] |= 1u64 << (c & 63);
            }
        }
    }
    (stride, bits)
}

pub(crate) fn blit_bits(
    src: &[u64],
    src_stride: usize,
    h: usize,
    dst_h: usize,
    dst_w: usize,
    r0: usize,
    c0: usize,
) -> (usize, Vec<u64>) {
    let dst_stride = dst_w.div_ceil(64);
    let mut dst = vec![0u64; dst_h * dst_stride];
    let shift = c0 & 63;
    let word0 = c0 / 64;
    for r in 0..h {
        let db = (r0 + r) * dst_stride + word0;
        let sb = r * src_stride;
        for sw in 0..src_stride {
            let v = src[sb + sw];
            if v == 0 {
                continue;
            }
            let di = db + sw;
            dst[di] |= v << shift;
            if shift != 0 && di + 1 < (r0 + r + 1) * dst_stride {
                dst[di + 1] |= v >> (64 - shift);
            }
        }
    }
    (dst_stride, dst)
}

#[inline]
pub(crate) fn shifted_overlap(
    src: &[u64],
    src_stride: usize,
    h: usize,
    r0: usize,
    c0: usize,
    dst: &[u64],
    dst_stride: usize,
) -> bool {
    // Cell-by-cell overlap of packed rows, including words split by the shift.
    let shift = c0 & 63;
    let word0 = c0 / 64;
    for r in 0..h {
        let db = (r0 + r) * dst_stride + word0;
        let sb = r * src_stride;
        for sw in 0..src_stride {
            let v = src[sb + sw];
            if v == 0 {
                continue;
            }
            let di = db + sw;
            if dst[di] & (v << shift) != 0 {
                return true;
            }
            if shift != 0
                && di + 1 < (r0 + r + 1) * dst_stride
                && dst[di + 1] & (v >> (64 - shift)) != 0
            {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod bitmask_tests {
    use super::{blit_bits, pack_rows, shifted_overlap};

    fn unpack(bits: &[u64], stride: usize, h: usize, w: usize) -> Vec<u8> {
        let mut out = vec![0u8; h * w];
        for r in 0..h {
            for c in 0..w {
                out[r * w + c] = ((bits[r * stride + c / 64] >> (c & 63)) & 1) as u8;
            }
        }
        out
    }

    fn byte_overlap(
        src: &[u8],
        h: usize,
        w: usize,
        r0: usize,
        c0: usize,
        dst: &[u8],
        dst_w: usize,
    ) -> bool {
        for r in 0..h {
            for c in 0..w {
                if src[r * w + c] != 0 && dst[(r0 + r) * dst_w + c0 + c] != 0 {
                    return true;
                }
            }
        }
        false
    }

    #[test]
    fn packed_rows_preserve_every_cell_and_shifted_overlap() {
        let widths = [1usize, 2, 31, 63, 64, 65, 95, 127, 130];
        let shifts = [0usize, 1, 31, 63, 64, 65, 127];
        let mut state = 0x9e37_79b9_7f4a_7c15u64;

        for &w in &widths {
            for h in 1usize..=5 {
                let mut src = vec![0u8; h * w];
                for v in &mut src {
                    state ^= state << 7;
                    state ^= state >> 9;
                    state ^= state << 8;
                    *v = ((state >> 61) == 0) as u8;
                }
                // Always exercise both ends of every packed row.
                for r in 0..h {
                    src[r * w] = 1;
                    src[r * w + w - 1] = 1;
                }

                let (src_stride, src_bits) = pack_rows(&src, h, w);
                assert_eq!(unpack(&src_bits, src_stride, h, w), src);

                for &c0 in &shifts {
                    let r0 = 2usize;
                    let dst_h = h + r0 + 2;
                    let dst_w = c0 + w + 67;
                    let mut dst = vec![0u8; dst_h * dst_w];
                    for v in &mut dst {
                        state ^= state << 7;
                        state ^= state >> 9;
                        state ^= state << 8;
                        *v = ((state >> 60) == 0) as u8;
                    }
                    let (dst_stride, dst_bits) = pack_rows(&dst, dst_h, dst_w);
                    assert_eq!(
                        shifted_overlap(&src_bits, src_stride, h, r0, c0, &dst_bits, dst_stride,),
                        byte_overlap(&src, h, w, r0, c0, &dst, dst_w),
                        "w={w} h={h} c0={c0}",
                    );

                    let (blit_stride, blit) =
                        blit_bits(&src_bits, src_stride, h, dst_h, dst_w, r0, c0);
                    let unpacked = unpack(&blit, blit_stride, dst_h, dst_w);
                    for r in 0..dst_h {
                        for c in 0..dst_w {
                            let expected = if r0 <= r && r < r0 + h && c0 <= c && c < c0 + w {
                                src[(r - r0) * w + c - c0]
                            } else {
                                0
                            };
                            assert_eq!(
                                unpacked[r * dst_w + c],
                                expected,
                                "blit w={w} h={h} c0={c0} r={r} c={c}",
                            );
                        }
                    }
                }
            }
        }
    }
}
