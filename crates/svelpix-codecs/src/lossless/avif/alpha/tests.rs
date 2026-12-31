use super::super::{Avif, encode_with_alpha};
use super::*;
use crate::lossless::Metadata;

/// A small xorshift, so every run sees the same "random" bytes.
fn random() -> impl FnMut() -> u32 {
    let mut state = 0x9e37_79b9u32;
    move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    }
}

fn pattern(kind: usize, width: u16, height: u16) -> Vec<u8> {
    let mut noise = random();
    let (w, h) = (u32::from(width), u32::from(height));
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            match kind {
                0 => noise() as u8,
                1 => ((x * 255 + y * 3) / w.max(1)) as u8,
                // Hard edges between clear and opaque.
                2 => (((x / 5 + y / 5) % 2) * 255) as u8,
                // A soft round edge.
                _ => {
                    let (dx, dy) = (x.abs_diff(w / 2), y.abs_diff(h / 2));
                    let radius = f64::from(dx * dx + dy * dy).sqrt();
                    (255.0 - (radius - f64::from(w.min(h)) / 3.0) * 40.0).clamp(0.0, 255.0) as u8
                }
            }
        })
        .collect()
}

/// `encode` itself refuses a plane that does not decode to the source, with a
/// decoder that shares no code with the encoder.
#[test]
fn alpha_planes_are_exact_at_every_size() {
    // Wider or taller than one AV1 tile may be, as well as tiny and odd.
    let sizes = [
        (1, 1),
        (1, 17),
        (17, 1),
        (2, 2),
        (63, 65),
        (131, 67),
        (4161, 11),
        (11, 4161),
    ];
    for (width, height) in sizes {
        for kind in 0..4 {
            let source = pattern(kind, width, height);
            let coded = CodedAlpha::encode(&source, width, height)
                .unwrap_or_else(|e| panic!("{width}x{height} pattern {kind}: {e}"));
            let back: Vec<u8> = coded.expected().map(crate::resize::to8).collect();
            assert_eq!(back, source, "{width}x{height} pattern {kind}");
        }
    }
}

/// Every block and transform edge of small planes, on noise.
#[test]
fn every_small_size_is_exact() {
    for width in 1..=24 {
        for height in 1..=24 {
            CodedAlpha::encode(&pattern(0, width, height), width, height)
                .unwrap_or_else(|e| panic!("{width}x{height}: {e}"));
        }
    }
}

#[test]
fn oversized_and_mismatched_planes_are_refused_before_coding() {
    for (width, height) in [(8192, 4353), (8193, 1), (0, 1), (1, 8193)] {
        assert!(matches!(
            CodedAlpha::encode(&[], width, height),
            Err(Error::Resource(_))
        ));
    }
    assert!(matches!(
        CodedAlpha::encode(&[0; 3], 2, 2),
        Err(Error::Invalid(_))
    ));
}

fn image(width: u16, height: u16) -> crate::DecodedImage {
    crate::synthetic::photo_like(width, height)
}

fn file(metadata: &Metadata) -> Vec<u8> {
    let alpha = CodedAlpha::encode(&pattern(3, 64, 48), 64, 48).expect("alpha");
    encode_with_alpha(&image(64, 48), 40, 10, metadata, Some(&alpha)).expect("encode")
}

/// The written file with `alpha` swapped for another coded plane.
fn with_plane(alpha: CodedAlpha) -> Vec<u8> {
    encode_with_alpha(&image(64, 48), 40, 10, &Metadata::default(), Some(&alpha)).expect("encode")
}

fn foreign(colour: Av1Color, depth: BitDepth, width: u16, height: u16) -> CodedAlpha {
    let count = usize::from(width) * usize::from(height);
    let planes = Planar16::from_planes_subsampled(
        Dimensions::new(width.into(), height.into()).expect("size"),
        ChromaSubsampling::Cs400,
        depth,
        [vec![1; count], Vec::new(), Vec::new()],
    )
    .expect("plane");
    let still =
        encode_still16(&planes, &Av1EncodeConfig::lossless().with_color(colour)).expect("encode");
    let mut coded = CodedAlpha::encode(&pattern(1, 64, 48), 64, 48).expect("alpha");
    coded.payload = still.obus;
    coded
}

fn refused(data: &[u8]) -> String {
    Avif::parse(data).expect_err("refused").to_string()
}

fn position(data: &[u8], tag: &[u8]) -> usize {
    data.windows(tag.len())
        .position(|w| w == tag)
        .unwrap_or_else(|| panic!("{tag:?}"))
}

fn replaced(data: &[u8], tag: &[u8], with: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    let at = position(data, tag);
    out[at..at + with.len()].copy_from_slice(with);
    out
}

/// Give the alpha item its own `ispe` of another size.
fn with_alpha_size(data: &[u8], width: u32, height: u32) -> Vec<u8> {
    let size = [[0; 4], width.to_be_bytes(), height.to_be_bytes()].concat();
    let mut ispe = 20u32.to_be_bytes().to_vec();
    ispe.extend_from_slice(b"ispe");
    ispe.extend(size);
    let mut out = data.to_vec();
    let ipco = position(data, b"ipco") - 4;
    let length = u32::from_be_bytes(data[ipco..ipco + 4].try_into().expect("size")) as usize;
    let mut properties = 0;
    let mut at = ipco + 8;
    while at < ipco + length {
        at += u32::from_be_bytes(data[at..at + 4].try_into().expect("size")) as usize;
        properties += 1;
    }
    // Every enclosing box grows, and the data moves with them.
    for tag in [b"meta", b"iprp", b"ipco"] {
        let at = position(data, tag) - 4;
        let old = u32::from_be_bytes(data[at..at + 4].try_into().expect("size"));
        out[at..at + 4].copy_from_slice(&(old + 20).to_be_bytes());
    }
    let iloc = position(data, b"iloc") + 4;
    for item in 0..usize::from(data[iloc + 7]) {
        let at = iloc + 8 + item * 22 + 6;
        let old = u64::from_be_bytes(data[at..at + 8].try_into().expect("offset"));
        out[at..at + 8].copy_from_slice(&(old + 20).to_be_bytes());
    }
    // The alpha entry is the last: id, count, then `ispe` first.
    let ipma = position(data, b"ipma") - 4;
    let length = u32::from_be_bytes(data[ipma..ipma + 4].try_into().expect("size")) as usize;
    out[ipma + length - 4] = properties + 1;
    out.splice(
        ipco + u32::from_be_bytes(data[ipco..ipco + 4].try_into().expect("size")) as usize
            ..ipco + u32::from_be_bytes(data[ipco..ipco + 4].try_into().expect("size")) as usize,
        ispe,
    );
    out
}

#[test]
fn only_a_straight_full_range_plane_of_the_same_size_is_read() {
    let good = file(&Metadata::default());
    let parsed = Avif::parse(&good).expect("parse");
    assert!(parsed.has_alpha());
    assert!(parsed.decode().expect("decode").alpha().is_some());

    let premultiplied = replaced(&good, b"auxl", b"prem");
    assert_eq!(refused(&premultiplied), "premultiplied AVIF alpha");
    for relation in [b"thmb", b"cdsc", b"dimg"] {
        refused(&replaced(&good, b"auxl", relation));
    }
    let depth_map = replaced(&good, b"auxiliary:alpha", b"auxiliary:depth");
    assert_eq!(refused(&depth_map), "AVIF auxiliary image");
    // Without its `auxC` the second image is just another image.
    refused(&replaced(&good, b"auxC", b"free"));

    let limited = foreign(
        Av1Color::monochrome().with_range(gamut_color::cicp::ColorRange::Limited),
        BitDepth::Ten,
        64,
        48,
    );
    assert_eq!(refused(&with_plane(limited)), "limited-range AVIF alpha");
    let eight = foreign(Av1Color::monochrome(), BitDepth::Eight, 64, 48);
    assert_eq!(
        refused(&with_plane(eight)),
        "AVIF alpha depth differs from the image"
    );
    let small = foreign(Av1Color::monochrome(), BitDepth::Ten, 32, 24);
    assert_eq!(
        refused(&with_plane(small)),
        "AVIF coded dimensions or picture sequence"
    );
    assert_eq!(
        refused(&with_alpha_size(&good, 32, 24)),
        "AVIF alpha size differs from the image"
    );
    // The same surgery with the right size is accepted, so it is sound.
    Avif::parse(&with_alpha_size(&good, 64, 48)).expect("own size property");

    // A third image: the EXIF item declared as one more AV1 still.
    let exif = file(&Metadata {
        exif: Some(b"II*\0\x08\0\0\0\0\0\0\0".to_vec()),
        ..Metadata::default()
    });
    let third = replaced(&exif, b"Exif", b"av01");
    assert_eq!(refused(&third), "AVIF auxiliary or additional image");
}

#[test]
fn truncated_and_damaged_files_are_refused_without_panicking() {
    let good = file(&Metadata::default());
    for length in 0..good.len() {
        assert!(Avif::parse(&good[..length]).is_err(), "{length} bytes");
    }
    let mut noise = random();
    for _ in 0..3000 {
        let mut damaged = good.clone();
        for _ in 0..1 + noise() % 4 {
            let at = noise() as usize % damaged.len();
            damaged[at] ^= 1 << (noise() % 8);
        }
        if let Ok(avif) = Avif::parse(&damaged) {
            // Callers bound the dimensions before decoding.
            if avif.dimensions == (64, 48) {
                let _ = avif.decode();
            }
        }
    }
}
