//! SVG and SVGZ: hostile documents, rendering, sizes and optimization.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::svg::Svg;
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, ImageFormat, OptimizationPolicy, OptimizeOutcome,
    Profile, ReasonCode, ResourceLimits, details, export, formats, inspect, optimize, validate,
};

const NS: &str = "xmlns=\"http://www.w3.org/2000/svg\"";

fn svg(attributes: &str, body: &str) -> Vec<u8> {
    format!("<svg {NS} {attributes}>{body}</svg>").into_bytes()
}

fn square(body: &str) -> Vec<u8> {
    svg("width=\"16\" height=\"16\"", body)
}

/// SVGZ of `data`, written by the engine from an uncompressed gzip seed.
fn gzip(data: &[u8]) -> Vec<u8> {
    let seed = square("");
    let mut stored = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff, 1];
    let length = u16::try_from(seed.len()).expect("small");
    stored.extend_from_slice(&length.to_le_bytes());
    stored.extend_from_slice(&(!length).to_le_bytes());
    stored.extend_from_slice(&seed);
    stored.extend_from_slice(&crc32fast::hash(&seed).to_le_bytes());
    stored.extend_from_slice(&u32::from(length).to_le_bytes());
    Svg::parse(&stored)
        .expect("seed")
        .store(std::str::from_utf8(data).expect("utf-8"))
        .expect("compress")
}

fn policy() -> OptimizationPolicy {
    let mut policy = OptimizationPolicy::default();
    policy.min_savings.percent = 0.;
    policy.min_savings.bytes = 1;
    policy
}

fn skipped(data: &[u8], policy: &OptimizationPolicy) -> ReasonCode {
    match optimize(data, policy, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Skipped(skipped) => skipped.reason,
        OptimizeOutcome::Optimized(out) => {
            panic!("optimized to {}", String::from_utf8_lossy(&out.bytes))
        }
    }
}

fn optimized(data: &[u8], policy: &OptimizationPolicy) -> svelpix_core::Optimized {
    match optimize(data, policy, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Optimized(out) => out,
        OptimizeOutcome::Skipped(skipped) => {
            panic!("{}: {}", skipped.reason.code(), skipped.detail)
        }
    }
}

fn convert(data: &[u8], options: &ExportOptions) -> ExportOutcome {
    export(data, options, &policy(), &AtomicBool::new(false)).outcome
}

fn refused(data: &[u8], options: &ExportOptions) -> ReasonCode {
    match convert(data, options) {
        ExportOutcome::Skipped(skipped) => skipped.reason,
        ExportOutcome::Exported(_) => panic!("converted {}", String::from_utf8_lossy(data)),
    }
}

fn converted(data: &[u8], options: &ExportOptions) -> svelpix_core::Exported {
    match convert(data, options) {
        ExportOutcome::Exported(out) => out,
        ExportOutcome::Skipped(skipped) => panic!("{}: {}", skipped.reason.code(), skipped.detail),
    }
}

fn png_options() -> ExportOptions {
    ExportOptions::conversion(ExportFormat::Png)
}

/// The size and RGBA pixels of an 8-bit PNG.
fn decode_png(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().expect("png");
    let mut pixels = vec![0; reader.output_buffer_size().expect("size")];
    let info = reader.next_frame(&mut pixels).expect("png");
    pixels.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        other => panic!("{other:?}"),
    };
    (info.width, info.height, rgba)
}

/// Every hostile document is refused by inspection, optimizing, converting
/// and previewing, on a thread with a small stack.
fn assert_refused(data: Vec<u8>, reason: ReasonCode) {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let limits = ResourceLimits::default();
            assert_eq!(
                inspect(&data, &limits).capability.reason,
                Some(reason),
                "{:.300}",
                String::from_utf8_lossy(&data)
            );
            assert_eq!(skipped(&data, &policy()), reason);
            assert_eq!(refused(&data, &png_options()), reason);
            let preview =
                formats::preview(ImageFormat::Svg, &data, &limits, &AtomicBool::new(false));
            assert_eq!(preview.err().map(|(reason, _)| reason), Some(reason));
            // The report never fails.
            assert_eq!(details::describe(&data).format, ImageFormat::Svg);
        })
        .expect("thread")
        .join()
        .expect("no panic");
}

fn nested(levels: usize) -> Vec<u8> {
    square(&format!(
        "{}<rect width=\"1\" height=\"1\"/>{}",
        "<g>".repeat(levels),
        "</g>".repeat(levels)
    ))
}

#[test]
fn deep_nesting_is_refused_without_a_crash() {
    for levels in [128, 1_000, 100_000] {
        assert_refused(nested(levels), ReasonCode::ResourceLimit);
    }
    assert!(
        inspect(&nested(100), &ResourceLimits::default())
            .capability
            .reason
            .is_none()
    );
}

fn chain(length: usize) -> Vec<u8> {
    let mut body = String::new();
    for at in 0..length {
        body.push_str(&format!(
            "<clipPath id=\"c{at}\" clip-path=\"url(#c{})\"><rect width=\"9\" height=\"9\"/></clipPath>",
            at + 1
        ));
    }
    body.push_str(&format!(
        "<clipPath id=\"c{length}\"><rect width=\"9\" height=\"9\"/></clipPath>"
    ));
    body.push_str("<rect width=\"4\" height=\"4\" clip-path=\"url(#c0)\"/>");
    square(&body)
}

#[test]
fn long_and_circular_reference_chains_are_refused() {
    assert_refused(chain(5_000), ReasonCode::ResourceLimit);
    assert_refused(chain(64), ReasonCode::ResourceLimit);
    assert!(converted(&chain(8), &png_options()).bytes.len() > 8);
    for body in [
        "<clipPath id=\"a\" clip-path=\"url(#b)\"/><clipPath id=\"b\" clip-path=\"url(#a)\"/>",
        "<g id=\"a\"><use href=\"#a\"/></g>",
        "<linearGradient id=\"a\" href=\"#b\"/><linearGradient id=\"b\" href=\"#a\"/>",
        "<pattern id=\"p\" width=\"4\" height=\"4\"><rect width=\"4\" height=\"4\" fill=\"url(#p)\"/></pattern><rect width=\"4\" height=\"4\" fill=\"url(#p)\"/>",
    ] {
        assert_refused(square(body), ReasonCode::ResourceLimit);
    }
}

#[test]
fn expanding_references_are_refused() {
    // Ten uses of ten uses of ten uses…
    let mut body = String::from("<g id=\"l0\"><rect width=\"1\" height=\"1\"/></g>");
    for level in 1..9 {
        let uses = format!("<use href=\"#l{}\"/>", level - 1).repeat(10);
        body.push_str(&format!("<g id=\"l{level}\">{uses}</g>"));
    }
    assert_refused(square(&body), ReasonCode::ResourceLimit);

    // A marker drawn at each of very many points.
    let marker = format!(
        "<marker id=\"m\">{}</marker>",
        "<rect width=\"1\" height=\"1\"/>".repeat(2_000)
    );
    let points = "1 1 ".repeat(5_000);
    assert_refused(
        square(&format!(
            "{marker}<path d=\"M0 0L{points}\" marker-mid=\"url(#m)\"/>"
        )),
        ReasonCode::ResourceLimit,
    );
    // The same marker inherited from a group, and given by a style sheet.
    for (open, close) in [
        ("<g style=\"marker-mid:url(#m)\">", "</g>"),
        ("<style>path{marker-mid:url(#m)}</style>", ""),
    ] {
        assert_refused(
            square(&format!("{marker}{open}<path d=\"M0 0L{points}\"/>{close}")),
            ReasonCode::ResourceLimit,
        );
    }

    // A large pattern or clip path converted again for every shape.
    let parts = "<rect width=\"1\" height=\"1\"/>".repeat(3_000);
    let shapes = "<circle r=\"2\"/>".repeat(3_000);
    for (resource, attribute) in [
        (
            format!("<pattern id=\"r\" width=\".5\" height=\".5\">{parts}</pattern>"),
            "fill",
        ),
        (
            format!("<clipPath id=\"r\" clipPathUnits=\"objectBoundingBox\">{parts}</clipPath>"),
            "clip-path",
        ),
    ] {
        let body = shapes.replace("r=\"2\"", &format!("r=\"2\" {attribute}=\"url(#r)\""));
        assert_refused(
            square(&format!("{resource}{body}")),
            ReasonCode::ResourceLimit,
        );
    }
}

#[test]
fn references_reached_through_ignored_content_count() {
    // The bomb sits inside `metadata`, and a `use` draws it.
    let mut body = String::from("<g id=\"l0\"><rect width=\"1\" height=\"1\"/></g>");
    for level in 1..9 {
        let uses = format!("<use href=\"#l{}\"/>", level - 1).repeat(10);
        body.push_str(&format!("<g id=\"l{level}\">{uses}</g>"));
    }
    assert_refused(
        square(&format!("<metadata>{body}</metadata><use href=\"#l8\"/>")),
        ReasonCode::ResourceLimit,
    );
    // Too much text, written out or repeated by `tref`.
    let long = "a".repeat(50_001);
    assert_refused(
        square(&format!("<text>{long}</text>")),
        ReasonCode::ResourceLimit,
    );
    let repeated = "<tref href=\"#t\"/>".repeat(60);
    let source = "a".repeat(1_000);
    assert_refused(
        square(&format!(
            "<defs><desc id=\"t\">{source}</desc></defs><text>{repeated}</text>"
        )),
        ReasonCode::ResourceLimit,
    );
}

#[test]
fn markup_bombs_are_refused() {
    // Entity definitions.
    let mut bomb = b"<?xml version=\"1.0\"?><!DOCTYPE svg [<!ENTITY a \"aaaaaaaaaa\">]>".to_vec();
    bomb.extend(square("<desc>&a;</desc>"));
    assert_refused(bomb, ReasonCode::InvalidContainer);
    // Too many elements, attributes and namespaces.
    assert_refused(square(&"<g/>".repeat(200_001)), ReasonCode::ResourceLimit);
    let attributes: String = (0..1_001).map(|at| format!(" a{at}=\"\"")).collect();
    assert_refused(
        square(&format!("<g{attributes}/>")),
        ReasonCode::ResourceLimit,
    );
    let namespaces = "<g xmlns:a=\"urn:a\"/>".repeat(1_001);
    assert_refused(square(&namespaces), ReasonCode::ResourceLimit);
    // Too many filters, and a selector that the renderer would backtrack on.
    assert_refused(square(&"<filter/>".repeat(257)), ReasonCode::ResourceLimit);
    assert_refused(
        square("<style>g g g g g g g g g g rect{fill:red}</style>"),
        ReasonCode::ResourceLimit,
    );
    let rules = "rect{fill:red}".repeat(2_000);
    assert_refused(
        square(&format!("<style>{rules}</style>{}", "<g/>".repeat(100_000))),
        ReasonCode::ResourceLimit,
    );
    // Many elements under one id, each named many times.
    let shared = "<g id=\"a\"/>".repeat(2_000);
    let users = "<rect fill=\"url(#a)\"/>".repeat(1_000);
    assert_refused(
        square(&format!("{shared}{users}")),
        ReasonCode::ResourceLimit,
    );
    // One rule with many declarations, matched against many elements.
    let declarations = "fill:red;".repeat(19_000);
    assert_refused(
        square(&format!(
            "<style>g{{{declarations}}}</style>{}",
            "<g/>".repeat(10_000)
        )),
        ReasonCode::ResourceLimit,
    );
    assert_refused(b"<svg><g></svg>".to_vec(), ReasonCode::InvalidContainer);
}

#[test]
fn compressed_bombs_and_trailing_data_are_refused() {
    let bomb = gzip(&square(&" ".repeat(65 << 20)));
    assert!(bomb.len() < 100_000);
    assert_refused(bomb, ReasonCode::ResourceLimit);
    let mut trailing = gzip(&square(""));
    trailing.extend_from_slice(b"more");
    assert_refused(trailing, ReasonCode::UnknownAuxiliaryData);
    assert_refused(square(&" ".repeat(16 << 20)), ReasonCode::ResourceLimit);
}

#[test]
fn drawing_that_would_take_too_much_is_refused() {
    let options = ExportOptions {
        max_width: 4_000,
        max_height: 4_000,
        ..png_options()
    };
    // A hundred nested layers, each as large as the picture.
    let layers = format!(
        "{}<rect width=\"16\" height=\"16\"/>{}",
        "<g opacity=\".5\">".repeat(100),
        "</g>".repeat(100)
    );
    assert_eq!(
        refused(&square(&layers), &options),
        ReasonCode::ResourceLimit
    );
    // Thousands of shapes, each covering the whole picture.
    let shapes = "<rect width=\"16\" height=\"16\"/>".repeat(2_000);
    assert_eq!(
        refused(&square(&shapes), &options),
        ReasonCode::ResourceLimit
    );
    // A huge pattern tile and a huge convolution.
    for body in [
        "<pattern id=\"p\" width=\"100000\" height=\"100000\" patternUnits=\"userSpaceOnUse\"><rect width=\"1\" height=\"1\"/></pattern><rect width=\"16\" height=\"16\" fill=\"url(#p)\"/>".to_string(),
        format!(
            "<filter id=\"f\"><feConvolveMatrix order=\"200\" kernelMatrix=\"{}\"/></filter><rect width=\"16\" height=\"16\" filter=\"url(#f)\"/>",
            "1 ".repeat(40_000)
        ),
    ] {
        assert_eq!(refused(&square(&body), &options), ReasonCode::ResourceLimit);
    }
}

#[test]
fn nothing_outside_the_document_is_read() {
    let secret = std::env::temp_dir().join(format!("svelpix-svg-{}.png", std::process::id()));
    let mut red = Vec::new();
    let mut encoder = png::Encoder::new(&mut red, 16, 16);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().expect("png");
    writer
        .write_image_data(&[255, 0, 0].repeat(256))
        .expect("png");
    writer.finish().expect("png");
    std::fs::write(&secret, red).expect("write");
    let path = secret.to_string_lossy().replace('\\', "/");
    for body in [
        format!("<image width=\"16\" height=\"16\" href=\"{path}\"/>"),
        format!("<image width=\"16\" height=\"16\" href=\"file:///{path}\"/>"),
        "<image width=\"16\" height=\"16\" href=\"https://example.invalid/a.png\"/>".to_string(),
        "<use href=\"other.svg#a\"/>".to_string(),
        "<filter id=\"f\"><feImage href=\"secret.png\"/></filter><rect width=\"9\" height=\"9\" filter=\"url(#f)\"/>".to_string(),
        "<style>@import url(a.css);</style>".to_string(),
        "<rect width=\"9\" height=\"9\" fill=\"url(other.svg#g)\"/>".to_string(),
    ] {
        let data = square(&body);
        assert_eq!(
            refused(&data, &png_options()),
            ReasonCode::ExternalReference,
            "{body}"
        );
    }
    let mut styled = b"<?xml-stylesheet href=\"a.css\"?>".to_vec();
    styled.extend(square(""));
    assert_eq!(
        refused(&styled, &png_options()),
        ReasonCode::ExternalReference
    );
    // A plain link is not fetched and does not matter.
    let linked =
        square("<a href=\"https://example.invalid/\"><rect width=\"16\" height=\"16\"/></a>");
    converted(&linked, &png_options());
    std::fs::remove_file(secret).expect("remove");
}

#[test]
fn scripts_and_animation() {
    for body in [
        "<script>alert(1)</script>",
        "<rect width=\"1\" height=\"1\" onclick=\"go()\"/>",
        "<a href=\" java\nscript:go()\"><rect width=\"1\" height=\"1\"/></a>",
        "<x:script xmlns:x=\"http://www.w3.org/1999/xhtml\">1</x:script>",
    ] {
        assert_refused(square(body), ReasonCode::ActiveContent);
    }
    for body in [
        "<rect width=\"9\" height=\"9\"><animate attributeName=\"x\" from=\"0\" to=\"1\" dur=\"1s\"/></rect>",
        "<style>@keyframes a{to{fill:red}} rect{animation:a 1s}</style><rect width=\"9\" height=\"9\"/>",
    ] {
        let data = square(&format!("\n  <!-- note -->\n  {body}\n  "));
        assert_eq!(refused(&data, &png_options()), ReasonCode::ActiveContent);
        // Optimized with every number as it was.
        let out = optimized(&data, &policy());
        assert_eq!(out.bytes, square(body));
    }
}

#[test]
fn a_picture_that_would_differ_is_not_drawn() {
    for (body, reason) in [
        (
            "<foreignObject width=\"9\" height=\"9\"/>",
            ReasonCode::UnsupportedOperation,
        ),
        ("<flowRoot/>", ReasonCode::UnsupportedOperation),
        (
            "<style>@media print{rect{fill:red}}</style>",
            ReasonCode::UnsupportedOperation,
        ),
        (
            "<rect width=\"9\" height=\"9\" style=\"fill:var(--a)\"/>",
            ReasonCode::UnsupportedOperation,
        ),
        (
            "<style>@font-face{font-family:a;src:url(data:font/woff;base64,AA==)}</style>",
            ReasonCode::FontUnavailable,
        ),
        (
            "<text y=\"9\" font-family=\"NoSuchFontAtAll\">a</text>",
            ReasonCode::FontUnavailable,
        ),
        ("<text y=\"9\">\u{e000}</text>", ReasonCode::FontUnavailable),
        (
            "<image width=\"9\" height=\"9\" href=\"data:image/svg+xml;base64,PHN2Zy8+\"/>",
            ReasonCode::UnsupportedOperation,
        ),
    ] {
        assert_eq!(refused(&square(body), &png_options()), reason, "{body}");
    }
    for attributes in ["", "width=\"100%\" height=\"100%\"", "width=\"20\""] {
        let data = svg(attributes, "<rect width=\"9\" height=\"9\"/>");
        assert_eq!(
            refused(&data, &png_options()),
            ReasonCode::UnsupportedOperation,
            "{attributes}"
        );
    }
}

const HALVES: &str = "<rect width=\"8\" height=\"16\" fill=\"#ff0000\"/><rect x=\"8\" width=\"8\" height=\"16\" fill=\"#0000ff\" fill-opacity=\"0.5\"/>";

#[test]
fn converts_at_the_intrinsic_size() {
    let out = converted(&square(HALVES), &png_options());
    let (width, height, pixels) = decode_png(&out.bytes);
    assert_eq!((width, height), (16, 16));
    assert_eq!(&pixels[..4], [255, 0, 0, 255]);
    assert_eq!(&pixels[15 * 4..16 * 4], [0, 0, 255, 128]);
    // Units are taken at 96 dpi.
    let inches = svg(
        "width=\"0.5in\" height=\"12pt\" viewBox=\"0 0 48 16\"",
        "<rect width=\"48\" height=\"16\"/>",
    );
    let (width, height, _) = decode_png(&converted(&inches, &png_options()).bytes);
    assert_eq!((width, height), (48, 16));
}

#[test]
fn size_rules_may_enlarge_a_vector() {
    let data = svg(
        "viewBox=\"0 0 20 10\"",
        "<rect width=\"10\" height=\"10\"/>",
    );
    let size = |options: ExportOptions| {
        let (width, height, _) = decode_png(&converted(&data, &options).bytes);
        (width, height)
    };
    assert_eq!(size(png_options()), (20, 10));
    let mut long = png_options();
    long.rules.long_edge = 400;
    assert_eq!(size(long), (400, 200));
    assert_eq!(
        size(ExportOptions {
            max_width: 100,
            ..png_options()
        }),
        (100, 50)
    );
    let mut boxed = png_options();
    (boxed.rules.max_width, boxed.rules.max_height) = (60, 60);
    assert_eq!(size(boxed), (60, 30));
    let mut cropped = png_options();
    cropped.rules.aspect = Some(svelpix_core::AspectRatio {
        width: 1,
        height: 1,
    });
    cropped.rules.long_edge = 30;
    let out = converted(&data, &cropped);
    let (width, height, pixels) = decode_png(&out.bytes);
    assert_eq!((width, height), (30, 30));
    // The centre of the picture: half of the filled half, half empty.
    assert_eq!(pixels[3], 255);
    assert_eq!(pixels[29 * 4 + 3], 0);
    assert!(out.validation.checks.iter().any(|check| {
        check.id == "resize"
            && check
                .detail
                .as_deref()
                .is_some_and(|d| d.contains("vector"))
    }));
}

/// Four coloured quarters of a square.
fn quarters(edge: u32) -> Vec<u8> {
    let half = edge / 2;
    let body: String = [
        (0, 0, "#f00"),
        (half, 0, "#0f0"),
        (0, half, "#00f"),
        (half, half, "#000"),
    ]
    .map(|(x, y, fill)| {
        format!("<rect x=\"{x}\" y=\"{y}\" width=\"{half}\" height=\"{half}\" fill=\"{fill}\"/>")
    })
    .concat();
    svg(&format!("viewBox=\"0 0 {edge} {edge}\""), &body)
}

/// The icon is cut from the rendered picture once, whatever size it was
/// rendered at.
#[test]
fn an_icon_shows_the_whole_vector_after_the_size_rules() {
    // Enlarged, shrunk, and drawn at 256 when no size is set, from a smaller
    // and from a larger document. A box counts as a set size.
    for (edge, long_edge, box_width, largest) in [
        (16, 256, 0, 256),
        (512, 64, 0, 64),
        (24, 0, 0, 256),
        (4000, 0, 0, 256),
        (24, 0, 48, 48),
    ] {
        let mut options = ExportOptions::conversion(ExportFormat::Ico);
        options.rules.long_edge = long_edge;
        options.max_width = box_width;
        let out = converted(&quarters(edge), &options);
        assert_eq!(out.width as usize, largest, "{edge}");
        let icon = svelpix_codecs::lossless::ico::Icon::parse(&out.bytes).expect("icon");
        for entry in icon.entries() {
            let samples = entry.picture.samples(1 << 26).expect("entry");
            let size = samples.width as usize;
            assert!(size <= largest, "{size} of {largest}");
            let at = |x: usize, y: usize| -> Vec<u16> {
                samples.data[(y * size + x) * 4..][..3].to_vec()
            };
            let (near, far) = (size / 4, size - 1 - size / 4);
            assert_eq!(at(near, near), [u16::MAX, 0, 0], "{edge}: {size}");
            assert_eq!(at(far, near), [0, u16::MAX, 0], "{edge}: {size}");
            assert_eq!(at(near, far), [0, 0, u16::MAX], "{edge}: {size}");
            assert_eq!(at(far, far), [0, 0, 0], "{edge}: {size}");
        }
        assert_eq!(usize::from(out.width), largest);
    }
}

/// Found by fuzzing: sizing the layer of an enormous shape overflowed.
#[test]
fn an_enormous_shape_in_a_layer_does_not_overflow() {
    let data = square(concat!(
        "<marker id=\"m\" markerWidth=\"3\" markerHeight=\"8\">",
        "<path d=\"M0 0L3 322222222222222222222\"/></marker>",
        "<filter id=\"f\"><feGaussianBlur stdDeviation=\"2\"/></filter>",
        "<g filter=\"url(#f)\"><polyline marker-end=\"url(#m)\" stroke=\"#000\" ",
        "points=\"1,1 5,5 9,1\"/></g>",
    ));
    if let ExportOutcome::Skipped(skipped) = convert(&data, &png_options()) {
        assert_eq!(
            skipped.reason,
            ReasonCode::ResourceLimit,
            "{}",
            skipped.detail
        );
    }
}

#[test]
fn transparency_needs_a_background_where_the_target_has_none() {
    let data = square(HALVES);
    let jpeg = ExportOptions::conversion(ExportFormat::Jpeg);
    assert_eq!(
        refused(&data, &jpeg),
        ReasonCode::ConversionAlphaUnsupported
    );
    converted(
        &data,
        &ExportOptions {
            background: Some([255, 255, 255]),
            // Hard colour edges cost the lossy formats some of their score.
            always_convert: true,
            ..jpeg
        },
    );
    for format in [ExportFormat::Webp, ExportFormat::Tiff, ExportFormat::Auto] {
        converted(
            &data,
            &ExportOptions {
                always_convert: true,
                ..ExportOptions::conversion(format)
            },
        );
    }
}

const RDF: &str = "<metadata><rdf:RDF><cc:Work rdf:about=\"\"><dc:rights>Example rights</dc:rights></cc:Work></rdf:RDF></metadata>";
const RDF_NAMESPACES: &str = "xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:cc=\"http://creativecommons.org/ns#\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"";

#[test]
fn rights_are_carried_as_xmp() {
    let data = svg(
        &format!("width=\"8\" height=\"8\" {RDF_NAMESPACES}"),
        &format!("{RDF}<rect width=\"8\" height=\"8\"/>"),
    );
    let has = |bytes: &[u8]| bytes.windows(14).any(|window| window == b"Example rights");
    assert!(has(&converted(&data, &png_options()).bytes));
    let mut strip = policy();
    strip.strip_metadata = true;
    let stripped = export(&data, &png_options(), &strip, &AtomicBool::new(false)).outcome;
    assert!(
        matches!(&stripped, ExportOutcome::Exported(out) if !has(&out.bytes)),
        "{stripped:?}"
    );
    assert_eq!(
        refused(&data, &ExportOptions::conversion(ExportFormat::Bmp)),
        ReasonCode::UnsupportedMetadataLayout
    );
    assert!(
        details::describe(&data)
            .sections
            .iter()
            .any(|section| format!("{section:?}").contains("Example rights"))
    );
    // Stripping removes the block from the SVG itself.
    let out = optimized(&data, &strip);
    assert!(!has(&out.bytes));
    assert!(has(&optimized(
        &svg(
            &format!("width=\"8\" height=\"8\" {RDF_NAMESPACES}"),
            &format!("\n  {RDF}\n  <rect width=\"8\" height=\"8\"/>\n")
        ),
        &policy()
    )
    .bytes));
}

/// An Inkscape-style document of our own.
fn inkscape() -> Vec<u8> {
    br##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<!-- Created with a drawing program -->
<!-- Copyright (c) Example -->
<svg
   xmlns="http://www.w3.org/2000/svg"
   xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
   xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
   width="64.000000mm" height="64.000000mm" viewBox="0 0 64.000000 64.000000"
   version="1.1" inkscape:version="1.3" sodipodi:docname="example.svg">
  <sodipodi:namedview id="base" pagecolor="#ffffff" inkscape:zoom="2.8">
    <inkscape:grid type="xygrid" />
  </sodipodi:namedview>
  <defs id="defs1">
    <linearGradient id="g" x1="0.000000" y1="0" x2="1.000000" y2="0">
      <stop offset="0" style="stop-color:#ff8800" />
      <stop offset="1" style="stop-color:#0088ff" />
    </linearGradient>
  </defs>
  <g inkscape:label="Layer 1" inkscape:groupmode="layer" id="layer1"
     transform="translate(0.500000,0.500000)">
    <path
       style="fill:url(#g);stroke:#000000;stroke-width:0.500000"
       d="M 4.1234567,4.7654321 C 20.000000,2.0000000 40.111111,2.2222222 59.987654,4.3333333 L 59.5,59.5 a 8.000000,8.000000 0 0 1 -8.000000,0.000000 l -43.123456,0.000000 z"
       id="path1" sodipodi:nodetypes="cccc" />
    <circle cx="32.000000" cy="32.000000" r="10.500000" fill="#228822" />
  </g>
</svg>
"##
    .to_vec()
}

#[test]
fn editor_leftovers_are_removed_without_a_visible_change() {
    let data = inkscape();
    let original = data.clone();
    let mut lossless = policy();
    lossless.profile = Profile::Lossless;
    let exact = optimized(&data, &lossless);
    let text = String::from_utf8(exact.bytes.clone()).expect("utf-8");
    for gone in ["sodipodi", "inkscape", "Created with", ".000000", "\n  <g"] {
        assert!(!text.contains(gone), "{gone} stays in {text}");
    }
    for kept in [
        "Copyright (c) Example",
        "<!DOCTYPE svg PUBLIC",
        "4.1234567",
        "width=\"64mm\"",
        "url(#g)",
        "id=\"path1\"",
    ] {
        assert!(text.contains(kept), "{kept} is missing from {text}");
    }
    assert_eq!(exact.validation.checks.len(), 5, "{:?}", exact.validation);

    let rounded = optimized(&data, &policy());
    assert!(rounded.output_bytes < exact.output_bytes);
    let text = String::from_utf8(rounded.bytes.clone()).expect("utf-8");
    assert!(!text.contains("4.1234567"), "{text}");
    // The gradient's own coordinates are fractions: never rounded.
    assert!(text.contains("x2=\"1\""), "{text}");
    assert!(validate(&data, &rounded.bytes, &policy()).passed);
    assert!(!validate(&data, &rounded.bytes, &lossless).passed);
    // Only the rounded copy is marked, so nothing calls it lossless.
    let marked = |report: &svelpix_core::ValidationReport| {
        report
            .checks
            .iter()
            .any(|check| check.id == formats::SVG_NUMBERS_ROUNDED)
    };
    assert!(marked(&rounded.validation));
    assert!(!marked(&exact.validation));
    assert_eq!(data, original);

    // Both draw the same at the size asked for.
    let mut options = png_options();
    options.rules.long_edge = 1024;
    let before = decode_png(&converted(&data, &options).bytes).2;
    let after = decode_png(&converted(&exact.bytes, &options).bytes).2;
    assert_eq!(before, after);
    // Rounded numbers leave only a few edge pixels different.
    let after = decode_png(&converted(&rounded.bytes, &options).bytes).2;
    let changed = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a.abs_diff(**b) > 3);
    assert!(changed.count() < before.len() / 1000);
    // A second pass has nothing left to do.
    assert_eq!(
        skipped(&rounded.bytes, &policy()),
        ReasonCode::InsufficientSavings
    );
}

#[test]
fn a_changed_document_fails_validation() {
    let data = square("\n  <rect width=\"8\" height=\"8\" fill=\"red\"/>\n  <title>a</title>\n");
    for candidate in [
        "<rect width=\"9\" height=\"8\" fill=\"red\"/><title>a</title>",
        "<rect width=\"8\" height=\"8\" fill=\"blue\"/><title>a</title>",
        "<rect width=\"8\" height=\"8\" fill=\"red\"/><title>b</title>",
        "<rect width=\"8\" height=\"8\" fill=\"red\"/>",
    ] {
        let report = validate(&data, &square(candidate), &policy());
        assert!(!report.passed, "{candidate}");
        assert_eq!(report.reason, Some(ReasonCode::QualityThresholdNotMet));
    }
    let same = square("<rect width=\"8\" height=\"8\" fill=\"red\"/><title>a</title>");
    assert!(validate(&data, &same, &policy()).passed);
    // The two containers are not interchangeable.
    assert!(!validate(&data, &gzip(&same), &policy()).passed);
}

#[test]
fn text_stays_as_it_is() {
    let data = square(
        "\n  <text x=\"1.000000\" y=\"9\" font-family=\"sans-serif\"> <tspan>a</tspan> <tspan>b</tspan> </text>\n",
    );
    let out = optimized(&data, &policy());
    assert_eq!(
        out.bytes,
        square(
            "<text x=\"1\" y=\"9\" font-family=\"sans-serif\"> <tspan>a</tspan> <tspan>b</tspan> </text>"
        )
    );
}

#[test]
fn compressed_documents_stay_compressed() {
    let data = gzip(&inkscape());
    let out = optimized(&data, &policy());
    assert!(out.bytes.starts_with(&[0x1f, 0x8b]));
    assert!(
        !Svg::parse(&out.bytes)
            .expect("svgz")
            .text()
            .contains("inkscape")
    );
    let (width, height, _) = decode_png(&converted(&data, &png_options()).bytes);
    assert_eq!((width, height), (242, 242));
}

#[test]
fn a_location_is_removed_or_the_file_is_skipped() {
    let exif = "<metadata><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:exif=\"http://ns.adobe.com/exif/1.0/\" exif:GPSLatitude=\"41,8.5N\" exif:GPSLongitude=\"8,36.6W\"/></rdf:RDF></x:xmpmeta></metadata>";
    let data = square(&format!("\n  {exif}\n  <rect width=\"8\" height=\"8\"/>\n"));
    let mut strip = policy();
    strip.strip_location = true;
    let out = optimized(&data, &strip);
    let text = String::from_utf8(out.bytes).expect("utf-8");
    assert!(
        !text.contains("41,8.5N") && !text.contains("8,36.6W"),
        "{text}"
    );
    assert!(
        out.validation
            .checks
            .iter()
            .any(|check| check.id == "location_removed")
    );
}

/// A `data:` address of a PNG whose EXIF has a GPS directory.
fn located_picture() -> String {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().expect("png");
    writer.write_image_data(&[0, 128, 0]).expect("png");
    writer.finish().expect("png");
    // One entry pointing at a GPS directory that holds the latitude reference.
    let exif: &[u8] = b"II*\0\x08\0\0\0\x01\0\x25\x88\x04\0\x01\0\0\0\x1a\0\0\0\0\0\0\0\x01\0\x01\0\x02\0\x02\0\0\0N\0\0\0\0\0\0\0";
    let mut chunk = u32::try_from(exif.len())
        .expect("small")
        .to_be_bytes()
        .to_vec();
    chunk.extend_from_slice(b"eXIf");
    chunk.extend_from_slice(exif);
    chunk.extend_from_slice(&crc32fast::hash(&chunk[4..]).to_be_bytes());
    // After the header chunk.
    png.splice(33..33, chunk);
    let escaped: String = png.iter().map(|byte| format!("%{byte:02X}")).collect();
    format!("data:image/png,{escaped}")
}

#[test]
fn an_embedded_location_is_never_left_behind_silently() {
    let data = square(&format!(
        "\n  <image width=\"16\" height=\"16\" href=\"{}\"/>\n",
        located_picture()
    ));
    // Nothing asked for: the picture is kept as it is.
    optimized(&data, &policy());
    for (strip_metadata, strip_location) in [(true, false), (false, true), (true, true)] {
        let mut policy = policy();
        policy.strip_metadata = strip_metadata;
        policy.strip_location = strip_location;
        assert_eq!(
            skipped(&data, &policy),
            ReasonCode::UnsupportedMetadataLayout,
            "{strip_metadata} {strip_location}"
        );
    }
    // A converted picture holds pixels only.
    converted(&data, &png_options());
}

/// Review 1: an outside style sheet may select on anything, and so may rules
/// the optimizer does not read.
#[test]
fn style_sheets_that_could_stop_matching_leave_the_document_alone() {
    let rect = "<rect width=\"10.000\" height=\"4\"/>";
    let mut linked = b"<?xml-stylesheet href=\"a.css\"?>".to_vec();
    linked.extend(square(rect));
    for data in [
        linked,
        square(&format!("<style>@import url(a.css);</style>{rect}")),
        square(&format!(
            "<link xmlns=\"http://www.w3.org/1999/xhtml\" rel=\"stylesheet\" href=\"a.css\"/>{rect}"
        )),
    ] {
        assert_eq!(skipped(&data, &policy()), ReasonCode::ExternalReference);
    }
    // Where an element sits changes when editor leftovers and space go.
    for style in [
        "rect:nth-child(2){fill:red}",
        "rect:last-child{fill:red}",
        "metadata + rect{fill:red}",
        "g:empty{display:none}",
        "@media screen{rect:nth-of-type(2){fill:red}}",
    ] {
        let data = square(&format!(
            "<style>{style}</style>\n  <metadata/>\n  {rect}\n"
        ));
        assert_eq!(
            skipped(&data, &policy()),
            ReasonCode::UnsupportedOperation,
            "{style}"
        );
    }
    // A rule inside a media query still sees the value as written.
    let data = square(&format!(
        "\n  <style>@media screen{{rect[width=\"10.000\"]{{fill:red}}}}</style>\n  {rect}\n"
    ));
    let out = optimized(&data, &policy());
    assert!(
        String::from_utf8_lossy(&out.bytes).contains("width=\"10.000\""),
        "{}",
        String::from_utf8_lossy(&out.bytes)
    );
    // A dark-mode icon is still optimized.
    optimized(
        &square(
            "\n  <style>@media (prefers-color-scheme: dark){path{fill:#fff}}</style>\n  <path d=\"M 1.000 1.000 L 9 9\"/>\n",
        ),
        &policy(),
    );
}

fn percent(mime: &str, bytes: &[u8]) -> String {
    let escaped: String = bytes.iter().map(|byte| format!("%{byte:02X}")).collect();
    format!("data:{mime},{escaped}")
}

/// Review 2: a browser reads these addresses, so the location check must too.
#[test]
fn a_location_in_any_spelling_of_an_embedded_picture_is_noticed() {
    let located = located_picture();
    let after = located.strip_prefix("data:").expect("data address");
    let image = |href: &str| {
        square(&format!(
            "\n  <image width=\"16\" height=\"16\" href=\"{href}\"/>\n"
        ))
    };
    let mut strip = policy();
    strip.strip_location = true;
    let clean = percent("image/gif", &gif(1));
    for data in [
        image(&format!("DATA:{after}")),
        image(&format!(" Da&#9;ta:{after}")),
        svg(
            "width=\"16\" height=\"16\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"",
            &format!(
                "<image width=\"16\" height=\"16\" href=\"{clean}\" xlink:href=\"{located}\"/>"
            ),
        ),
        square(&format!(
            "\n  <rect width=\"8\" height=\"8\" style=\"background-image:url(DATA:{after})\"/>\n"
        )),
        square(&format!(
            "\n  <style>rect{{background:url('{located}')}}</style>\n  <rect width=\"8\" height=\"8\"/>\n"
        )),
        // What cannot be read cannot be cleared.
        image("data:image/png;base64,@@@@"),
        image("data:image/x-unknown,abc"),
    ] {
        assert_eq!(
            skipped(&data, &strip),
            ReasonCode::UnsupportedMetadataLayout,
            "{:.200}",
            String::from_utf8_lossy(&data)
        );
    }
    // Nothing asked for: kept as it is. A clean picture or a font does not matter.
    optimized(&image(&format!("DATA:{after}")), &policy());
    optimized(&image(&clean), &strip);
    optimized(
        &square(
            "\n  <style>@font-face{font-family:a;src:url(data:font/woff;base64,AA==)}</style>\n  <rect width=\"8\" height=\"8\"/>\n",
        ),
        &strip,
    );
}

/// Review 3: what one drawing may hold is part of what a batch reserves.
#[test]
fn layers_stay_within_the_reserved_memory() {
    let options = ExportOptions {
        max_width: 4_000,
        max_height: 4_000,
        ..png_options()
    };
    let layers = |levels: usize| {
        square(&format!(
            "{}<rect width=\"16\" height=\"16\"/>{}",
            "<g opacity=\".5\">".repeat(levels),
            "</g>".repeat(levels)
        ))
    };
    converted(&layers(2), &options);
    assert_eq!(refused(&layers(16), &options), ReasonCode::ResourceLimit);
    let reserved = svelpix_core::Inspection::raster_memory(ImageFormat::Svg, 16, 16, 1_000);
    assert!(reserved >= 256 << 20, "{reserved}");
}

/// A GIF of `frames` pictures, one pixel each.
fn gif(frames: usize) -> Vec<u8> {
    let mut bytes = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
    for frame in 0..frames {
        bytes.extend_from_slice(b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02");
        // Colour 0 and colour 1 in turn.
        bytes.push([0x44, 0x4c][frame % 2]);
        bytes.extend_from_slice(b"\x01\0");
    }
    bytes.push(0x3b);
    bytes
}

fn apng() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_animated(2, 0).expect("animation");
    let mut writer = encoder.write_header().expect("png");
    writer.write_image_data(&[255, 0, 0]).expect("first");
    writer.write_image_data(&[0, 0, 255]).expect("second");
    writer.finish().expect("png");
    bytes
}

/// Review 6: a picture that moves would be drawn as its first frame.
#[test]
fn moving_embedded_pictures_are_not_drawn() {
    let webp = converted(&gif(2), &ExportOptions::conversion(ExportFormat::Webp)).bytes;
    assert!(svelpix_codecs::lossless::webp::has_animation_flag(&webp));
    for href in [
        percent("image/gif", &gif(2)),
        percent("image/png", &apng()),
        percent("image/webp", &webp),
    ] {
        let data = square(&format!(
            "<image width=\"16\" height=\"16\" href=\"{href}\"/>"
        ));
        assert_eq!(
            refused(&data, &png_options()),
            ReasonCode::ActiveContent,
            "{href:.60}"
        );
    }
    let still = percent("image/gif", &gif(1));
    converted(
        &square(&format!(
            "<image width=\"16\" height=\"16\" href=\"{still}\"/>"
        )),
        &png_options(),
    );
}

/// Review 6: browsers draw XHTML and MathML, which the renderer hides.
#[test]
fn content_a_browser_shows_is_not_silently_left_out() {
    for extension in [
        "http://www.w3.org/1999/xhtml",
        "http://www.w3.org/1998/Math/MathML",
    ] {
        for body in [
            format!("<foreignObject requiredExtensions=\"{extension}\" width=\"9\" height=\"9\"/>"),
            format!("<g requiredExtensions=\"{extension}\"><rect width=\"9\" height=\"9\"/></g>"),
        ] {
            assert_eq!(
                refused(&square(&body), &png_options()),
                ReasonCode::UnsupportedOperation,
                "{body}"
            );
        }
    }
    // Adobe Illustrator's wrapper: no browser draws the first branch.
    let adobe = square(
        "<switch><foreignObject requiredExtensions=\"http://ns.adobe.com/AdobeIllustrator/10.0/\" width=\"1\" height=\"1\"><i:pgfRef xmlns:i=\"http://ns.adobe.com/AdobeIllustrator/10.0/\" href=\"#a\"/></foreignObject><g><rect width=\"16\" height=\"16\" fill=\"#ff0000\"/></g></switch>",
    );
    let (_, _, pixels) = decode_png(&converted(&adobe, &png_options()).bytes);
    assert_eq!(&pixels[..4], [255, 0, 0, 255]);
    let empty = square("<foreignObject requiredExtensions=\"\" width=\"9\" height=\"9\"/>");
    converted(&empty, &png_options());
}

/// Review 9: the size rules may not enlarge past the caller's pixel limit.
#[test]
fn an_enlarged_vector_keeps_to_the_pixel_limit() {
    let data = square(HALVES);
    let mut small = policy();
    small.limits.max_pixels = 10_000;
    let mut options = png_options();
    let mut run = |long_edge| {
        options.rules.long_edge = long_edge;
        export(&data, &options, &small, &AtomicBool::new(false)).outcome
    };
    assert!(matches!(run(100), ExportOutcome::Exported(_)));
    match run(1_000) {
        ExportOutcome::Skipped(skipped) => assert_eq!(skipped.reason, ReasonCode::ResourceLimit),
        ExportOutcome::Exported(out) => panic!("{}x{}", out.width, out.height),
    }
    let limits = ResourceLimits {
        max_pixels: 100,
        ..Default::default()
    };
    let preview = formats::preview(ImageFormat::Svg, &data, &limits, &AtomicBool::new(false))
        .expect("a smaller preview");
    assert!(preview.samples.width * preview.samples.height <= 100);
}

#[test]
fn inspection_and_preview() {
    let data = square(HALVES);
    let inspection = inspect(&data, &ResourceLimits::default());
    assert_eq!(inspection.format, ImageFormat::Svg);
    assert_eq!(inspection.dimensions, Some((16, 16)));
    assert!(inspection.capability.optimize_same_format);
    let preview = formats::preview(
        ImageFormat::Svg,
        &data,
        &ResourceLimits::default(),
        &AtomicBool::new(false),
    )
    .expect("preview");
    assert_eq!((preview.samples.width, preview.samples.height), (16, 16));
    assert_eq!(details::describe(&data).format, ImageFormat::Svg);
    // Resizing in its own format does not apply.
    assert_eq!(
        refused(&data, &ExportOptions::default()),
        ReasonCode::UnsupportedOperation
    );
}
