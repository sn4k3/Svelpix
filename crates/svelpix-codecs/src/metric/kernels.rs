//! The metric's inner loops.
//!
//! Each loop is written once, with plain Rust arithmetic, and compiled as is.
//! On x86-64 it is compiled a second time with AVX2 and FMA enabled and that
//! copy runs when the CPU has both. `f32::mul_add` rounds once by definition,
//! whether it is an instruction or a library call, and the compiler never
//! reorders or fuses other floating-point operations, so both copies return
//! the same bits. Without FMA each `mul_add` is a function call, which also
//! prevents vectorization: the AVX2 copy makes a score about 3x faster.

use super::gauss::*;

/// Whether the AVX2 and FMA copies may run on this CPU.
#[cfg(target_arch = "x86_64")]
fn accelerated() -> bool {
    #[cfg(test)]
    if FORCE_PORTABLE.with(std::cell::Cell::get) {
        return false;
    }
    is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")
}

#[cfg(test)]
thread_local! {
    /// Makes this thread use the portable copies, to compare both.
    static FORCE_PORTABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Defines each kernel as a safe function that picks the fastest copy.
///
/// The body is repeated inside both copies, so that compiling it for AVX2 does
/// not depend on the compiler inlining a shared function.
macro_rules! kernels {
    ($($(#[$doc:meta])* fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $body:block)*) => {
        $(
            $(#[$doc])*
            pub(super) fn $name($($arg: $ty),*) {
                #[cfg(target_arch = "x86_64")]
                if accelerated() {
                    // SAFETY: the function is safe Rust compiled for AVX2 and
                    // FMA; `accelerated` has just confirmed that this CPU
                    // supports both, which is its only requirement.
                    #[allow(unsafe_code)]
                    return unsafe { avx2::$name($($arg),*) };
                }
                portable::$name($($arg),*);
            }
        )*

        mod portable {
            use super::*;
            $(pub(super) fn $name($($arg: $ty),*) $body)*
        }

        #[cfg(target_arch = "x86_64")]
        mod avx2 {
            use super::*;
            $(
                #[target_feature(enable = "avx2,fma")]
                pub(super) fn $name($($arg: $ty),*) $body
            )*
        }
    };
}

/// The five blurred rows of one output row: s11, s22, s12, mu1, mu2.
pub(super) type Blurred<'a> = [&'a [f32]; 5];

/// Pixels handled per block by the loops that load into arrays.
const BLOCK: usize = 64;

// The constants and arithmetic of `xyb` and `cbrt` are those of yuvxyb
// 0.4.2 and yuvxyb-math 0.1.1 (Copyright (c) 2022 Josh Holmer, MIT; see
// THIRD_PARTY_NOTICES.md). The crate's own functions cannot be compiled
// for another instruction set from here.
const K_M02: f32 = 0.078;
const K_M00: f32 = 0.30;
const K_M01: f32 = 1.0 - K_M02 - K_M00;
const K_M12: f32 = 0.078;
const K_M10: f32 = 0.23;
const K_M11: f32 = 1.0 - K_M12 - K_M10;
const K_M20: f32 = 0.243_422_69;
const K_M21: f32 = 0.204_767_45;
const K_M22: f32 = 1.0 - K_M20 - K_M21;
const K_B: f32 = 0.003_793_073_4;

/// Cube root of a non-negative number; a port of FreeBSD's `cbrtf`:
///
/// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
///
/// Developed at SunPro, a Sun Microsystems, Inc. business.
/// Permission to use, copy, modify, and distribute this
/// software is freely granted, provided that this notice
/// is preserved.
#[inline(always)]
fn cbrt(x: f32) -> f32 {
    const B1: u32 = 709_958_130;
    let start = f32::from_bits((x.to_bits() & 0x7fff_ffff) / 3 + B1);
    let x = f64::from(x);
    let mut t = f64::from(start);
    // Two Newton steps, written out: a loop here would not vectorize.
    let r = t * t * t;
    t = t * (x + x + r) / (x + r + r);
    let r = t * t * t;
    t = t * (x + x + r) / (x + r + r);
    t as f32
}

/// `v.powi(4)` as the two multiplications it stands for; the call itself
/// keeps loops from vectorizing.
#[inline(always)]
fn fourth(v: f64) -> f64 {
    let square = v * v;
    square * square
}

kernels! {
    /// Horizontal recursive Gaussian of one row.
    fn horizontal(input: &[f32], output: &mut [f32]) {
        let w = input.len() as isize;
        let r = RADIUS as isize;
        let (mut prev_1, mut prev_3, mut prev_5) = (0f32, 0f32, 0f32);
        let (mut prev2_1, mut prev2_3, mut prev2_5) = (0f32, 0f32, 0f32);
        let mut n = -r + 1;
        while n < w {
            let left = n - r - 1;
            let right = n + r - 1;
            let left_val = if left >= 0 { input[left as usize] } else { 0.0 };
            let right_val = if right < w {
                input[right as usize]
            } else {
                0.0
            };
            let sum = left_val + right_val;

            let mut out_1 = sum * MUL_IN_1;
            let mut out_3 = sum * MUL_IN_3;
            let mut out_5 = sum * MUL_IN_5;

            out_1 = MUL_PREV2_1.mul_add(prev2_1, out_1);
            out_3 = MUL_PREV2_3.mul_add(prev2_3, out_3);
            out_5 = MUL_PREV2_5.mul_add(prev2_5, out_5);
            prev2_1 = prev_1;
            prev2_3 = prev_3;
            prev2_5 = prev_5;

            out_1 = MUL_PREV_1.mul_add(prev_1, out_1);
            out_3 = MUL_PREV_3.mul_add(prev_3, out_3);
            out_5 = MUL_PREV_5.mul_add(prev_5, out_5);
            prev_1 = out_1;
            prev_3 = out_3;
            prev_5 = out_5;

            if n >= 0 {
                output[n as usize] = out_1 + out_3 + out_5;
            }
            n += 1;
        }
    }

    /// One step of the vertical recursive Gaussian for a whole row. `prev` and
    /// `prev2` hold three rows of state each. Before the first output row, `output`
    /// is scratch.
    fn vertical(
        top: &[f32],
        bottom: &[f32],
        prev: &mut [f32],
        prev2: &mut [f32],
        output: &mut [f32],
    ) {
        let w = top.len();
        let bottom = &bottom[..w];
        let (p1, rest) = prev.split_at_mut(w);
        let (p3, p5) = rest.split_at_mut(w);
        let p5 = &mut p5[..w];
        let (q1, rest) = prev2.split_at_mut(w);
        let (q3, q5) = rest.split_at_mut(w);
        let q5 = &mut q5[..w];
        let output = &mut output[..w];
        for x in 0..w {
            let sum = top[x] + bottom[x];
            let out1 = p1[x].mul_add(VERT_MUL_PREV_1, q1[x]);
            let out3 = p3[x].mul_add(VERT_MUL_PREV_3, q3[x]);
            let out5 = p5[x].mul_add(VERT_MUL_PREV_5, q5[x]);
            let out1 = sum.mul_add(VERT_MUL_IN_1, -out1);
            let out3 = sum.mul_add(VERT_MUL_IN_3, -out3);
            let out5 = sum.mul_add(VERT_MUL_IN_5, -out5);
            q1[x] = p1[x];
            q3[x] = p3[x];
            q5[x] = p5[x];
            p1[x] = out1;
            p3[x] = out3;
            p5[x] = out5;
            output[x] = out1 + out3 + out5;
        }
    }

    /// Adds one row to the SSIM and edge-difference sums. The per-pixel maps are
    /// computed a block at a time so they vectorize; the sums then run pixel by
    /// pixel, because their order affects rounding.
    fn accumulate(
        blurred: Blurred<'_>,
        reference: &[f32],
        distorted: &[f32],
        ssim: &mut [f64; 2],
        edge: &mut [f64; 4],
    ) {
        const C2: f32 = 0.0009f32;
        let w = reference.len();
        for start in (0..w).step_by(BLOCK) {
            let n = BLOCK.min(w - start);
            let load = |row: &[f32]| {
                let mut block = [0f32; BLOCK];
                block[..n].copy_from_slice(&row[start..start + n]);
                block
            };
            let [s11, s22, s12, m1, m2] = blurred.map(load);
            let (a, b) = (load(reference), load(distorted));
            let (mut error, mut error4) = ([0f64; BLOCK], [0f64; BLOCK]);
            for x in 0..BLOCK {
                // ssim_map
                let (mu1, mu2) = (m1[x], m2[x]);
                let mu11 = mu1 * mu1;
                let mu22 = mu2 * mu2;
                let mu12 = mu1 * mu2;
                let mu_diff = mu1 - mu2;
                let num_m = mu_diff.mul_add(-mu_diff, 1.0f32);
                let num_s = 2f32.mul_add(s12[x] - mu12, C2);
                let denom_s = (s11[x] - mu11) + (s22[x] - mu22) + C2;
                let d = (1.0f64 - f64::from((num_m * num_s) / denom_s)).max(0.0);
                error[x] = d;
                error4[x] = fourth(d);
            }
            let (mut artifact, mut artifact4) = ([0f64; BLOCK], [0f64; BLOCK]);
            let (mut lost, mut lost4) = ([0f64; BLOCK], [0f64; BLOCK]);
            for x in 0..BLOCK {
                // edge_diff_map
                let d1 = (1.0 + f64::from((b[x] - m2[x]).abs()))
                    / (1.0 + f64::from((a[x] - m1[x]).abs()))
                    - 1.0;
                let (more, less) = (d1.max(0.0), (-d1).max(0.0));
                artifact[x] = more;
                artifact4[x] = fourth(more);
                lost[x] = less;
                lost4[x] = fourth(less);
            }
            for x in 0..n {
                ssim[0] += error[x];
                ssim[1] += error4[x];
                edge[0] += artifact[x];
                edge[1] += artifact4[x];
                edge[2] += lost[x];
                edge[3] += lost4[x];
            }
        }
    }

    /// 2x2 box downscale of one band (edge pixels repeated).
    fn downscale(linear: &[[f32; 3]], width: usize, rows: usize, out: &mut [[f32; 3]]) {
        let out_w = width.div_ceil(2);
        let normalize = 1f32 / 4.0;
        for (oy, out_row) in out.chunks_exact_mut(out_w).enumerate() {
            let r = [2 * oy, (2 * oy + 1).min(rows - 1)];
            for (ox, o) in out_row.iter_mut().enumerate() {
                let cols = [2 * ox, (2 * ox + 1).min(width - 1)];
                for c in 0..3 {
                    let mut sum = 0f32;
                    for &yy in &r {
                        for &xx in &cols {
                            sum += linear[yy * width + xx][c];
                        }
                    }
                    o[c] = sum * normalize;
                }
            }
        }
    }

    /// Linear RGB to planar XYB, made positive as in the reference.
    fn xyb(linear: &[[f32; 3]], x: &mut [f32], y: &mut [f32], b: &mut [f32]) {
        let bias = -cbrt(K_B);
        for (((rgb, xs), ys), bs) in linear
            .chunks(BLOCK)
            .zip(x.chunks_mut(BLOCK))
            .zip(y.chunks_mut(BLOCK))
            .zip(b.chunks_mut(BLOCK))
        {
            let n = rgb.len();
            let mut planes = [[0f32; BLOCK]; 3];
            for (i, p) in rgb.iter().enumerate() {
                for c in 0..3 {
                    planes[c][i] = p[c];
                }
            }
            let [red, green, blue] = planes;
            let [mut l, mut m, mut s] = [[0f32; BLOCK]; 3];
            for i in 0..BLOCK {
                let mix = |kr: f32, kg: f32, kb: f32| {
                    kr.mul_add(red[i], kg.mul_add(green[i], kb.mul_add(blue[i], K_B)))
                };
                l[i] = mix(K_M00, K_M01, K_M02);
                m[i] = mix(K_M10, K_M11, K_M12);
                s[i] = mix(K_M20, K_M21, K_M22);
            }
            for plane in [&mut l, &mut m, &mut s] {
                for v in plane.iter_mut() {
                    *v = cbrt(if *v < 0.0 { 0.0 } else { *v }) + bias;
                }
            }
            let mut out = [[0f32; BLOCK]; 3];
            for i in 0..BLOCK {
                let (vx, vy) = (0.5f32 * (l[i] - m[i]), 0.5f32 * (l[i] + m[i]));
                // make_positive_xyb
                out[0][i] = vx.mul_add(14.0, 0.42);
                out[1][i] = vy + 0.01;
                out[2][i] = (s[i] - vy) + 0.55;
            }
            xs[..n].copy_from_slice(&out[0][..n]);
            ys[..n].copy_from_slice(&out[1][..n]);
            bs[..n].copy_from_slice(&out[2][..n]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `f` with the CPU's best copies, then with the portable ones.
    fn both<R>(f: impl Fn() -> R) -> [R; 2] {
        let fast = f();
        FORCE_PORTABLE.with(|force| force.set(true));
        let portable = f();
        FORCE_PORTABLE.with(|force| force.set(false));
        [fast, portable]
    }

    fn row(seed: u32, len: usize) -> Vec<f32> {
        let mut state = seed;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / (1u32 << 24) as f32
            })
            .collect()
    }

    fn bits(values: &[f32]) -> Vec<u32> {
        values.iter().map(|v| v.to_bits()).collect()
    }

    /// The accelerated and portable copies agree to the last bit, on row
    /// lengths around the vector and block sizes.
    #[test]
    fn accelerated_and_portable_copies_are_identical() {
        for w in [1usize, 7, 8, 9, 31, 63, 64, 65, 131, 1000] {
            let rows: Vec<Vec<f32>> = (0..7).map(|i| row(i * 77 + 1, w)).collect();
            let [a, b] = both(|| {
                let mut out = vec![0f32; w];
                horizontal(&rows[0], &mut out);
                bits(&out)
            });
            assert_eq!(a, b, "horizontal {w}");
            let [a, b] = both(|| {
                let (mut prev, mut prev2) = (row(9, 3 * w), row(10, 3 * w));
                let mut out = vec![0f32; w];
                vertical(&rows[0], &rows[1], &mut prev, &mut prev2, &mut out);
                vertical(&rows[2], &rows[3], &mut prev, &mut prev2, &mut out);
                [bits(&out), bits(&prev), bits(&prev2)]
            });
            assert_eq!(a, b, "vertical {w}");
            let [a, b] = both(|| {
                let (mut ssim, mut edge) = ([0f64; 2], [0f64; 4]);
                let blurred = [0, 1, 2, 3, 4].map(|i| rows[i].as_slice());
                accumulate(blurred, &rows[5], &rows[6], &mut ssim, &mut edge);
                (ssim.map(f64::to_bits), edge.map(f64::to_bits))
            });
            assert_eq!(a, b, "accumulate {w}");
            let rgb: Vec<[f32; 3]> = (0..w)
                .map(|i| [rows[0][i], rows[1][i], rows[2][i]])
                .collect();
            let [a, b] = both(|| {
                let mut out = [vec![0f32; w], vec![0f32; w], vec![0f32; w]];
                let [x, y, b] = &mut out;
                xyb(&rgb, x, y, b);
                let mut half = vec![[0f32; 3]; w.div_ceil(2)];
                downscale(&rgb, w, 1, &mut half);
                (
                    out.map(|plane| bits(&plane)),
                    half.iter().map(|p| p.map(f32::to_bits)).collect::<Vec<_>>(),
                )
            });
            assert_eq!(a, b, "xyb and downscale {w}");
        }
    }
}
