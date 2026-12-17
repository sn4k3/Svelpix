//! Representative-region selection for the local fidelity check.
//!
//! A global SSIMULACRA2 score averages over the whole image, so a visible
//! artifact in one area (banding in a sky, blocking on skin) can hide behind
//! a passing score. Each lossy candidate is also scored on a few fixed tiles:
//! the smoothest ones, where banding and blocking show first, and the most
//! detailed ones, where texture is lost first. The worst tile must stay within
//! [`REGION_MARGIN`] of the profile threshold.
//!
//! Tile size, tile count and margin are provisional engineering values. They
//! are not calibrated against human ratings yet (docs/ROADMAP.md).

use svelpix_codecs::{DecodedImage, PixelLayout, Rect};

/// Tile edge in pixels.
pub const TILE: u16 = 256;
/// Smoothest tiles checked.
pub const SMOOTH_TILES: usize = 3;
/// Most detailed tiles checked.
pub const DETAILED_TILES: usize = 3;
/// How far below the profile threshold the worst tile may score.
pub const REGION_MARGIN: f64 = 10.0;

/// Mean absolute luma gradient of one tile (activity measure).
fn activity(img: &DecodedImage, r: Rect) -> u64 {
    let ch = img.layout.channels();
    let stride = usize::from(img.width) * ch;
    let luma = |x: usize, y: usize| -> i32 {
        let i = y * stride + x * ch;
        match img.layout {
            PixelLayout::Gray => i32::from(img.pixels[i]),
            // Integer BT.601-style weights; exactness does not matter here.
            PixelLayout::Rgb => {
                (2 * i32::from(img.pixels[i])
                    + 5 * i32::from(img.pixels[i + 1])
                    + i32::from(img.pixels[i + 2]))
                    / 8
            }
        }
    };
    let (x0, y0) = (usize::from(r.x), usize::from(r.y));
    let (x1, y1) = (x0 + usize::from(r.width), y0 + usize::from(r.height));
    let mut sum = 0u64;
    // Sample every second pixel: plenty for ranking tiles.
    for y in (y0..y1 - 1).step_by(2) {
        for x in (x0..x1 - 1).step_by(2) {
            let c = luma(x, y);
            sum += u64::from((c - luma(x + 1, y)).unsigned_abs())
                + u64::from((c - luma(x, y + 1)).unsigned_abs());
        }
    }
    sum
}

/// Pick the regions to check, or none if the image is smaller than 2×2
/// tiles (the global score already covers such images closely).
pub fn select_regions(img: &DecodedImage) -> Vec<Rect> {
    if img.width < 2 * TILE || img.height < 2 * TILE {
        return Vec::new();
    }
    let mut tiles: Vec<(u64, Rect)> = Vec::new();
    for ty in 0..img.height / TILE {
        for tx in 0..img.width / TILE {
            let r = Rect {
                x: tx * TILE,
                y: ty * TILE,
                width: TILE,
                height: TILE,
            };
            tiles.push((activity(img, r), r));
        }
    }
    // Deterministic order: by activity, then position.
    tiles.sort_by_key(|(a, r)| (*a, r.y, r.x));
    let n = tiles.len();
    let mut picked: Vec<Rect> = tiles.iter().take(SMOOTH_TILES).map(|(_, r)| *r).collect();
    for (_, r) in tiles.iter().skip(n.saturating_sub(DETAILED_TILES)) {
        if !picked.contains(r) {
            picked.push(*r);
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use svelpix_codecs::synthetic::photo_like;

    #[test]
    fn small_images_have_no_regions() {
        assert!(select_regions(&photo_like(511, 1024)).is_empty());
    }

    #[test]
    fn picks_smooth_and_detailed_tiles_deterministically() {
        // Left half flat grey, right half the synthetic photo.
        let mut img = photo_like(1024, 512);
        let stride = 1024 * 3;
        for y in 0..512 {
            for x in 0..512 {
                let i = y * stride + x * 3;
                img.pixels[i..i + 3].copy_from_slice(&[128, 128, 128]);
            }
        }
        let a = select_regions(&img);
        assert_eq!(a, select_regions(&img));
        assert_eq!(a.len(), SMOOTH_TILES + DETAILED_TILES.min(8 - SMOOTH_TILES));
        // The smoothest tiles come from the flat half.
        assert!(a.iter().take(SMOOTH_TILES).all(|r| r.x < 512));
        assert!(a.iter().any(|r| r.x >= 512));
    }
}
