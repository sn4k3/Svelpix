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
    /// Positions of the leftover headers of appended pages.
    leftovers: Vec<usize>,
}

type PageSpec<'a> = (u32, u32, u16, u16, u16, &'a [u8]);

// Serialize independent test IFDs with one strip per page.
fn fixture(big: bool, little: bool, pages: &[PageSpec<'_>]) -> Fixture {
    build(big, little, pages, false)
}

/// With `appended`, each later page follows a few zero bytes and the header of
/// the file it was, as Pillow writes pages.
fn build(big: bool, little: bool, pages: &[PageSpec<'_>], appended: bool) -> Fixture {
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
    let mut leftovers = Vec::new();
    bytes.extend(number(0, offset_size));
    let header = bytes.clone();
    for (index, &(w, h, depth, photo, compression, payload)) in pages.iter().enumerate() {
        let leftover = (appended && index > 0).then(|| {
            bytes.resize(bytes.len() + 4, 0);
            leftovers.push(bytes.len());
            bytes.extend(&header);
            bytes.len() - header.len()
        });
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
        if let Some(at) = leftover {
            let value = at + header.len() - offset_size;
            bytes[value..value + offset_size]
                .copy_from_slice(&number((root - at) as u64, offset_size));
        }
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
        leftovers,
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
fn accepts_only_the_leftover_header_that_points_at_its_appended_page() {
    let pixels = [17; 80 * 64];
    let page = (80, 64, 8, 1, 1, &pixels[..]);
    for (big, little) in [(false, true), (false, false), (true, true), (true, false)] {
        let source = build(big, little, &[page, page, page], true);
        let header = if big { 16 } else { 8 };
        let output = optimized(&source.bytes, &policy());
        let back = TiffDocument::parse(&output).expect("parse optimized document");
        assert_eq!(back.page_info().len(), 3);
        assert!(
            TiffDocument::parse(&source.bytes)
                .expect("parse appended pages")
                .samples_equal(&back, 128 << 20, || false)
                .expect("compare every page")
        );
        assert!(validate(&source.bytes, &output, &policy()).passed);
        let marks = output
            .windows(4)
            .filter(|w| w[..2] == source.bytes[..2] && w[2..] == source.bytes[2..4])
            .count();
        assert_eq!(marks, 1, "leftover headers are not carried over");

        let at = source.leftovers[1];
        let refused = |edit: &dyn Fn(&mut Vec<u8>)| {
            let mut bytes = source.bytes.clone();
            edit(&mut bytes);
            assert_eq!(
                inspect(&bytes, &policy().limits).capability.reason,
                Some(ReasonCode::UnsupportedMetadataLayout)
            );
        };
        // The least significant byte of the leftover header's pointer.
        let low = if little {
            at + if big { 8 } else { 4 }
        } else {
            at + header - 1
        };
        // A pointer that misses the directory, or names another page's.
        refused(&|bytes| bytes[low] ^= 2);
        refused(&|bytes| {
            let earlier = source.leftovers[0];
            bytes.copy_within(earlier..earlier + header, at);
        });
        // Another byte order, or another version.
        refused(&|bytes| bytes[at..at + 2].copy_from_slice(if little { b"MM" } else { b"II" }));
        refused(&|bytes| bytes[at + 2..at + 4].fill(7));
        // Not directly ahead of the page, though the pointer still agrees.
        refused(&|bytes| {
            bytes.copy_within(at..at + header, at - 2);
            bytes[at + header - 2..at + header].fill(0);
            bytes[low - 2] += 2;
        });
        // Anything else beside it.
        refused(&|bytes| bytes[at - 1] = 1);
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

/// A little-endian TIFF of 64 by 64 pages, each with its own extra ASCII tags.
/// `jpeg` replaces the uncompressed pixels of every page.
fn tagged(pages: &[&[(u16, &str)]], jpeg: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = b"II*\0\0\0\0\0".to_vec();
    let mut link = 4;
    for tags in pages {
        let strip = bytes.len() as u32;
        match jpeg {
            Some(jpeg) => bytes.extend_from_slice(jpeg),
            None => bytes.extend(std::iter::repeat_n(17, 64 * 64)),
        }
        let size = bytes.len() as u32 - strip;
        let compression = if jpeg.is_some() { 7 } else { 1 };
        let mut entries: Vec<(u16, u16, u32, u32)> = vec![
            (256, 4, 1, 64),
            (257, 4, 1, 64),
            (258, 3, 1, 8),
            (259, 3, 1, compression),
            (262, 3, 1, 1),
            (273, 4, 1, strip),
            (278, 4, 1, 64),
            (279, 4, 1, size),
        ];
        for &(tag, text) in *tags {
            let at = bytes.len() as u32;
            bytes.extend_from_slice(text.as_bytes());
            bytes.push(0);
            entries.push((tag, 2, text.len() as u32 + 1, at));
        }
        entries.sort_by_key(|entry| entry.0);
        if !bytes.len().is_multiple_of(2) {
            bytes.push(0);
        }
        let root = (bytes.len() as u32).to_le_bytes();
        bytes[link..link + 4].copy_from_slice(&root);
        bytes.extend((entries.len() as u16).to_le_bytes());
        for (tag, kind, count, value) in entries {
            bytes.extend(tag.to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            bytes.extend(count.to_le_bytes());
            bytes.extend(value.to_le_bytes());
        }
        link = bytes.len();
        bytes.extend([0; 4]);
    }
    bytes
}

/// Review 5: the option removes what describes the picture, on every page.
#[test]
fn stripping_removes_descriptive_tags_from_every_page() {
    let tags: &[(u16, &str)] = &[
        (270, "secret description"),
        (305, "secret software"),
        (315, "secret artist"),
        (316, "secret computer"),
        (33432, "secret owner"),
    ];
    let strip = OptimizationPolicy {
        strip_metadata: true,
        ..policy()
    };
    let has = |bytes: &[u8]| bytes.windows(6).any(|window| window == b"secret");
    for pages in [&[tags][..], &[&[], tags][..], &[tags, tags][..]] {
        let source = tagged(pages, None);
        let kept = optimized(&source, &policy());
        assert!(has(&kept), "kept without the option");
        let output = optimized(&source, &strip);
        assert!(!has(&output), "{} pages", pages.len());
        assert!(validate(&source, &output, &strip).passed);
        assert!(!validate(&source, &kept, &strip).passed);
    }
}

/// Review 5: a comment inside a JPEG strip cannot be cut out.
#[test]
fn stripping_refuses_a_comment_inside_a_jpeg_page() {
    let jpeg = encode_jpeg(
        &DecodedImage {
            width: 64,
            height: 64,
            layout: PixelLayout::Gray,
            pixels: vec![90; 64 * 64],
        },
        &JpegEncodeParams {
            quality: 90,
            sampling: ChromaSampling::FULL,
            tables: QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("encode grayscale JPEG fixture");
    let mut commented = jpeg[..2].to_vec();
    commented.extend_from_slice(b"\xff\xfe\0\x08secret");
    commented.extend_from_slice(&jpeg[2..]);
    let source = tagged(&[&[], &[]], Some(&commented));
    let strip = OptimizationPolicy {
        strip_metadata: true,
        ..policy()
    };
    match optimize(&source, &strip, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Skipped(skipped) => {
            assert_eq!(skipped.reason, ReasonCode::UnsupportedMetadataLayout);
        }
        OptimizeOutcome::Optimized(_) => panic!("the comment would stay"),
    }
}

/// The report's size figures count every page, not the first one.
#[test]
fn the_report_counts_the_pixels_of_every_page() {
    let gray = [0; 100 * 100];
    let small = [0; 20 * 10];
    let source = fixture(
        false,
        true,
        &[(100, 100, 8, 1, 1, &gray), (20, 10, 8, 1, 1, &small)],
    )
    .bytes;
    let report = format!("{:?}", svelpix_core::details::describe(&source));
    // 10,000 and 200 bytes of 8-bit gray samples, each page in one strip.
    for row in [
        "Key(\"inspect-raw-bytes\"), value: Bytes(10200)",
        "Key(\"inspect-coded-bytes\"), value: Bytes(10200)",
        "Key(\"inspect-strips\"), value: Number { value: 2.0",
    ] {
        assert!(report.contains(row), "{row}: {report}");
    }
}
