//! Quantization tables (DQT) and an IJG-scale quality estimate.
//!
//! The estimate fits the luma table against the ITU-T T.81 Annex K table
//! scaled with the libjpeg (IJG) quality formula. It is a search hint only:
//! it never replaces pixel validation.

use serde::Serialize;

use crate::jpeg::{JpegInventory, SegmentKind};

/// Zigzag position → natural (row-major) index.
const NATURAL_ORDER: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// ITU-T T.81 Annex K.1 luminance table, natural order.
const ANNEX_K_LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, //
    12, 12, 14, 19, 26, 58, 60, 55, //
    14, 13, 16, 24, 40, 57, 69, 56, //
    14, 17, 22, 29, 51, 87, 80, 62, //
    18, 22, 37, 56, 68, 109, 103, 77, //
    24, 35, 55, 64, 81, 104, 113, 92, //
    49, 64, 78, 87, 103, 121, 120, 101, //
    72, 92, 95, 98, 112, 100, 103, 99,
];

/// One quantization table, values in natural (row-major) order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuantTable {
    pub id: u8,
    pub values: [u16; 64],
}

/// Best-fit IJG quality of the luma quantization table.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct QualityEstimate {
    /// IJG quality 1–100 whose scaled Annex K table is closest.
    pub quality: u8,
    /// The table equals an IJG-scaled Annex K table exactly.
    pub exact: bool,
    /// Mean absolute difference per coefficient at the best fit.
    pub mean_abs_error: f64,
}

/// Parse every DQT segment. Returns `None` if any DQT payload is malformed.
/// A later table with the same id replaces an earlier one.
pub fn tables(data: &[u8], inv: &JpegInventory) -> Option<Vec<QuantTable>> {
    let mut out: Vec<QuantTable> = Vec::new();
    for seg in inv
        .segments
        .iter()
        .filter(|s| s.kind == SegmentKind::QuantTable)
    {
        let mut p = data.get(seg.payload.clone())?;
        while let Some((&pq_tq, rest)) = p.split_first() {
            let precision16 = match pq_tq >> 4 {
                0 => false,
                1 => true,
                _ => return None,
            };
            let id = pq_tq & 0x0F;
            if id > 3 {
                return None;
            }
            let len = if precision16 { 128 } else { 64 };
            let body = rest.get(..len)?;
            let mut values = [0u16; 64];
            for (k, &natural) in NATURAL_ORDER.iter().enumerate() {
                values[natural] = if precision16 {
                    u16::from_be_bytes([body[2 * k], body[2 * k + 1]])
                } else {
                    u16::from(body[k])
                };
            }
            if values.contains(&0) {
                return None;
            }
            out.retain(|t| t.id != id);
            out.push(QuantTable { id, values });
            p = &rest[len..];
        }
    }
    Some(out)
}

/// Annex K luma table scaled to `quality` with the IJG formula
/// (`jpeg_quality_scaling` + `jpeg_add_quant_table`, baseline clamp).
pub fn ijg_luma_table(quality: u8) -> [u16; 64] {
    let q = u32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    ANNEX_K_LUMA.map(|base| {
        let v = (u32::from(base) * scale + 50) / 100;
        u16::try_from(v.clamp(1, 255)).unwrap_or(255)
    })
}

/// Estimate the IJG quality of the table used by the first frame component.
/// `None` when the tables cannot be read or the component's table is absent.
pub fn estimate_quality(data: &[u8], inv: &JpegInventory) -> Option<QualityEstimate> {
    let luma_id = inv.frame.components.first()?.quant_table;
    let tables = tables(data, inv)?;
    let luma = tables.iter().find(|t| t.id == luma_id)?;
    Some(fit(&luma.values))
}

fn fit(values: &[u16; 64]) -> QualityEstimate {
    let mut best = (u32::MAX, 0u8);
    for q in 1..=100u8 {
        let err: u32 = ijg_luma_table(q)
            .iter()
            .zip(values)
            .map(|(a, b)| u32::from(a.abs_diff(*b)))
            .sum();
        // `<=` keeps the highest quality among equal fits (conservative).
        if err <= best.0 {
            best = (err, q);
        }
    }
    QualityEstimate {
        quality: best.1,
        exact: best.0 == 0,
        mean_abs_error: f64::from(best.0) / 64.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::minimal_jpeg;

    fn with_dqt(table: &[u8]) -> Vec<u8> {
        // Replace the 1-filled 8-bit table of the minimal JPEG (bytes 7..71).
        let mut d = minimal_jpeg(&[]);
        d[7..71].copy_from_slice(table);
        d
    }

    fn zigzag(natural: &[u16; 64]) -> [u8; 64] {
        let mut z = [0u8; 64];
        for (k, &n) in NATURAL_ORDER.iter().enumerate() {
            z[k] = u8::try_from(natural[n]).expect("8-bit");
        }
        z
    }

    #[test]
    fn ijg_tables_are_recognized_exactly() {
        for q in [30u8, 50, 75, 85, 92, 95] {
            let data = with_dqt(&zigzag(&ijg_luma_table(q)));
            let inv = JpegInventory::parse(&data).expect("parse");
            let e = estimate_quality(&data, &inv).expect("estimate");
            assert!(e.exact, "q{q}: {e:?}");
            assert_eq!(e.quality, q);
        }
    }

    #[test]
    fn q50_is_annex_k_and_all_ones_is_top_quality() {
        assert_eq!(ijg_luma_table(50), ANNEX_K_LUMA);
        let data = minimal_jpeg(&[]); // table of all ones
        let inv = JpegInventory::parse(&data).expect("parse");
        let e = estimate_quality(&data, &inv).expect("estimate");
        assert!(e.exact);
        assert_eq!(e.quality, 100);
    }

    #[test]
    fn malformed_dqt_gives_no_estimate() {
        let mut data = minimal_jpeg(&[]);
        data[6] = 0x05; // table id 5 is invalid
        let inv = JpegInventory::parse(&data).expect("parse");
        assert_eq!(estimate_quality(&data, &inv), None);
        let mut data = minimal_jpeg(&[]);
        data[10] = 0; // zero quantizer
        let inv = JpegInventory::parse(&data).expect("parse");
        assert_eq!(estimate_quality(&data, &inv), None);
    }
}
