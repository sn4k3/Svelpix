use std::sync::atomic::AtomicBool;

use svelpix_codecs::{
    ChromaSampling, DecodedImage, JpegEncodeParams, PixelLayout, QuantTables, encode_jpeg,
    lossless::tiff::{Tiff, TiffDocument},
};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, MinSavings, OptimizationPolicy, OptimizeOutcome,
    Profile, ReasonCode, export, inspect, optimize, validate,
};

struct Fixture {
    bytes: Vec<u8>,
    links: Vec<usize>,
    roots: Vec<usize>,
    strip_offsets: Vec<usize>,
}

type PageSpec<'a> = (u32, u32, u16, u16, u16, &'a [u8]);

// Serialize independent test IFDs with one strip per page.
fn fixture(big: bool, little: bool, pages: &[PageSpec<'_>]) -> Fixture {
    let number = |value: u64, size| {
        if little {
            value.to_le_bytes()[..size].to_vec()
        } else {
            value.to_be_bytes()[8 - size..].to_vec()
        }
    };
    let offset_size = if big { 8 } else { 4 };
    let count_size = if big { 8 } else { 2 };
    let mut bytes = if little {
        b"II".to_vec()
    } else {
        b"MM".to_vec()
    };
    bytes.extend(number(if big { 43 } else { 42 }, 2));
    if big {
        bytes.extend(number(8, 2));
        bytes.extend([0; 2]);
    }
    let mut links = vec![bytes.len()];
    let mut roots = Vec::new();
    let mut strip_offsets = Vec::new();
    bytes.extend(number(0, offset_size));
    for (index, &(w, h, depth, photo, compression, payload)) in pages.iter().enumerate() {
        let start = bytes.len() as u64;
        bytes.extend(payload);
        let mut entries = vec![
            (256, 4, u64::from(w)),
            (257, 4, u64::from(h)),
            (258, 3, u64::from(depth)),
            (259, 3, u64::from(compression)),
            (262, 3, u64::from(photo)),
            (273, if big { 16 } else { 4 }, start),
            (278, 4, u64::from(h)),
            (279, if big { 16 } else { 4 }, payload.len() as u64),
        ];
        if index == 1 {
            let gps = bytes.len();
            bytes.extend(number(1, count_size));
            bytes.extend(number(0, 2));
            bytes.extend(number(1, 2));
            bytes.extend(number(4, offset_size));
            bytes.extend(b"GPS!");
            bytes.resize(bytes.len() + offset_size - 4, 0);
            bytes.extend(number(0, offset_size));
            entries.push((34853, if big { 18 } else { 4 }, gps as u64));
            entries.push((274, 3, 3));
        }
        entries.sort_by_key(|entry| entry.0);
        let root = bytes.len();
        roots.push(root);
        let link = *links.last().expect("header or preceding IFD link");
        bytes[link..link + offset_size].copy_from_slice(&number(root as u64, offset_size));
        bytes.extend(number(entries.len() as u64, count_size));
        for (tag, kind, value) in entries {
            bytes.extend(number(tag, 2));
            bytes.extend(number(kind, 2));
            bytes.extend(number(1, offset_size));
            if tag == 273 {
                strip_offsets.push(bytes.len());
            }
            let size = match kind {
                3 => 2,
                4 => 4,
                _ => 8,
            };
            bytes.extend(number(value, size));
            bytes.resize(bytes.len() + offset_size - size, 0);
        }
        links.push(bytes.len());
        bytes.extend(number(0, offset_size));
    }
    Fixture {
        bytes,
        links,
        roots,
        strip_offsets,
    }
}

fn policy() -> OptimizationPolicy {
    OptimizationPolicy {
        profile: Profile::Lossless,
        min_savings: MinSavings {
            bytes: 1,
            percent: 0.,
        },
        ..Default::default()
    }
}

fn optimized(input: &[u8], policy: &OptimizationPolicy) -> Vec<u8> {
    match optimize(input, policy, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Optimized(output) => output.bytes,
        OptimizeOutcome::Skipped(skipped) => panic!("{skipped:?}"),
    }
}

#[test]
fn optimizes_every_page_or_keeps_its_original_strip() {
    // LZW codes: clear, 0, 1, end of information (9 bits, MSB first).
    let lzw = [0x80, 0, 0, 0x30, 0x10];
    let jpeg = encode_jpeg(
        &DecodedImage {
            width: 16,
            height: 16,
            layout: PixelLayout::Gray,
            pixels: (0..=255).collect(),
        },
        &JpegEncodeParams {
            quality: 90,
            sampling: ChromaSampling::FULL,
            tables: QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("encode grayscale JPEG fixture");
    let gray16: Vec<_> = (0..256 * 32)
        .flat_map(|x| (x % 256u16 * 137).to_le_bytes())
        .collect();
    let packed = vec![0xff; 512 * 128];
    for (big, little) in [(false, true), (false, false), (true, true), (true, false)] {
        let source = fixture(
            big,
            little,
            &[
                (4095, 128, 1, 0, 1, &packed),
                (256, 32, 16, 1, 1, &gray16),
                (4095, 128, 1, 1, 1, &packed),
                (2, 1, 8, 1, 5, &lzw),
                (16, 16, 8, 1, 7, &jpeg),
            ],
        )
        .bytes;
        let output = optimized(&source, &policy());
        assert_eq!(&output[..4], &source[..4]);
        let input = TiffDocument::parse(&source).expect("parse source document");
        let back = TiffDocument::parse(&output).expect("parse optimized document");
        let infos: Vec<_> = back.page_info().collect();
        assert_eq!(
            infos,
            [
                ((4095, 128), 4),
                ((256, 32), 8),
                ((4095, 128), 4),
                ((2, 1), 5),
                ((16, 16), 7),
            ]
        );
        assert!(input.metadata_equal(&back, false));
        assert!(
            input
                .samples_equal(&back, 128 << 20, || false)
                .expect("compare every page")
        );
        assert!(output.windows(jpeg.len()).any(|window| window == jpeg));
        assert!(output.windows(lzw.len()).any(|window| window == lzw));
        assert!(validate(&source, &output, &policy()).passed);
    }
}

#[test]
fn removes_second_page_gps_and_keeps_other_tags() {
    let pixels = [17; 80 * 64];
    for big in [false, true] {
        let source = fixture(
            big,
            true,
            &[(80, 64, 8, 1, 1, &pixels), (64, 80, 8, 1, 1, &pixels)],
        )
        .bytes;
        for policy in [
            OptimizationPolicy {
                strip_location: true,
                ..policy()
            },
            OptimizationPolicy {
                strip_metadata: true,
                ..policy()
            },
        ] {
            let output = optimized(&source, &policy);
            assert!(!output.windows(4).any(|window| window == b"GPS!"));
            assert!(validate(&source, &output, &policy).passed);
            let back = TiffDocument::parse(&output).expect("parse optimized document");
            assert_eq!(
                back.page_info().collect::<Vec<_>>(),
                [((80, 64), 8), ((64, 80), 8)]
            );
            assert!(!back.has_removable_metadata());
        }
    }
}

#[test]
fn limits_and_rejects_hostile_page_chains_before_decoding() {
    let pixels = [0; 100];
    let fixture = fixture(
        false,
        true,
        &[(2, 2, 8, 1, 1, &pixels[..4]), (10, 10, 8, 1, 1, &pixels)],
    );
    let mut cycle = fixture.bytes.clone();
    cycle[fixture.links[2]..][..4].copy_from_slice(&(fixture.roots[0] as u32).to_le_bytes());
    let mut alias = fixture.bytes.clone();
    alias[fixture.strip_offsets[1]..][..4].copy_from_slice(&8u32.to_le_bytes());
    let mut trailing = fixture.bytes.clone();
    trailing.push(1);
    for input in [&cycle, &alias, &trailing] {
        assert_eq!(
            inspect(input, &policy().limits).capability.reason,
            Some(ReasonCode::UnsupportedMetadataLayout)
        );
    }
    for limits in [
        svelpix_core::ResourceLimits {
            max_pixels: 99,
            ..policy().limits
        },
        svelpix_core::ResourceLimits {
            memory_budget_bytes: 4096,
            ..policy().limits
        },
    ] {
        let policy = OptimizationPolicy { limits, ..policy() };
        assert_eq!(
            inspect(&fixture.bytes, &policy.limits).capability.reason,
            Some(ReasonCode::ResourceLimit)
        );
    }
    let page = (1, 1, 8, 1, 1, &pixels[..1]);
    let pages: Vec<_> = std::iter::repeat_n(page, 10_001).collect();
    let too_many = self::fixture(false, true, &pages);
    assert_eq!(
        inspect(&too_many.bytes, &policy().limits).capability.reason,
        Some(ReasonCode::ResourceLimit)
    );
    let huge = (65_536, 65_536, 8, 1, 5, &pixels[..1]);
    let too_large = self::fixture(true, true, &[page, huge]);
    assert_eq!(
        inspect(&too_large.bytes, &policy().limits)
            .capability
            .reason,
        Some(ReasonCode::ResourceLimit)
    );
}

#[test]
fn validation_rejects_page_loss_or_reordering_and_export_refuses_the_document() {
    let pixels_a = [40; 16 * 16];
    let pixels_b = [90; 16 * 16];
    let a = (16, 16, 8, 1, 1, &pixels_a[..]);
    let b = (16, 16, 8, 1, 1, &pixels_b[..]);
    let input = fixture(false, true, &[a, b]).bytes;
    let dropped = fixture(false, true, &[a]).bytes;
    let swapped = fixture(false, true, &[b, a]).bytes;
    assert_eq!(
        validate(&input, &dropped, &policy()).reason,
        Some(ReasonCode::InvalidContainer)
    );
    assert_eq!(
        validate(&input, &swapped, &policy()).pixel_exact,
        Some(false)
    );
    assert!(Tiff::parse(&input).is_err());
    for (format, convert) in [(ExportFormat::Png, true), (ExportFormat::Jpeg, false)] {
        let options = ExportOptions {
            format,
            convert,
            max_width: 4,
            ..Default::default()
        };
        assert!(matches!(
            export(&input, &options, &policy(), &AtomicBool::new(false)).outcome,
            ExportOutcome::Skipped(_)
        ));
    }
}
