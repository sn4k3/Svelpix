//! Rendering with `usvg` and `resvg`, on a thread with a deep stack, with no
//! access to other files and only installed fonts.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use resvg::{tiny_skia, usvg};
use usvg::filtra_types::Primitive;
use usvg::fontdb;

use super::{Error, Svg, guard};

/// The stack the parser and the renderer recurse on.
const STACK_BYTES: usize = 64 << 20;
/// Pixels touched, over all layers, masks, patterns and filters of one view.
const MAX_WORK: u64 = 6_000_000_000;
/// Memory the layers of one view may hold at once, whatever the budget.
const MAX_LAYER_BYTES: u64 = 3 << 30;

/// What the layers of a view of `pixels` may hold at once. Schedulers reserve
/// this before drawing, so it grows with the picture rather than the budget.
pub fn layer_allowance(pixels: u64) -> u64 {
    pixels
        .saturating_mul(16)
        .saturating_add(256 << 20)
        .min(MAX_LAYER_BYTES)
}

/// One picture to draw from a document.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub width: u32,
    pub height: u32,
    /// The part of the intrinsic picture to show: x, y, width and height in
    /// its rounded pixels; `None` for all of it.
    pub crop: Option<[u32; 4]>,
}

/// Premultiplied RGBA, eight bits per channel.
#[derive(Debug, PartialEq, Eq)]
pub struct Rendered {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

static FONTS: LazyLock<Arc<fontdb::Database>> = LazyLock::new(|| {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    Arc::new(database)
});

#[derive(Default)]
struct Found {
    /// Summed pixels of the embedded pictures, once per use.
    pixels: u64,
    problem: Option<Error>,
}

impl Svg {
    /// Draw each view, or say why the document cannot be drawn as a browser
    /// would draw it. `budget` bounds the working memory in bytes.
    pub fn render(
        &self,
        views: &[View],
        budget: u64,
        max_pixels: u64,
        cancel: &AtomicBool,
    ) -> Result<Vec<Rendered>, Error> {
        let facts = self.facts();
        if facts.scripted {
            return Err(Error::Active("the document has scripts"));
        }
        if facts.animated {
            return Err(Error::Active("animation cannot be kept in a picture"));
        }
        if facts.external {
            return Err(Error::External(
                "the document needs a file or address outside itself",
            ));
        }
        if facts.font_faces {
            return Err(Error::Font("the document declares its own font".into()));
        }
        if let Some(why) = facts.unsupported {
            return Err(Error::Unsupported(why));
        }
        let Some((width, height)) = facts.size else {
            return Err(Error::Unsupported("the document has no intrinsic size"));
        };
        for view in views {
            let pixels = u64::from(view.width) * u64::from(view.height);
            if pixels == 0 || pixels > max_pixels || pixels.saturating_mul(8) > budget {
                return Err(Error::Resource("the picture is too large to draw"));
            }
        }
        let text = self.sized_text(width, height)?;
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .name("svg".into())
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, || {
                    draw(&text, (width, height), views, budget, max_pixels, cancel)
                })
                .map_err(|_| Error::Resource("cannot start the renderer"))?
                .join()
                .map_err(|_| Error::Decode("the renderer failed".into()))?
        })
    }

    /// The document with its intrinsic size written out on the root, so that
    /// the renderer and the caller agree on it.
    fn sized_text(&self, width: f64, height: f64) -> Result<String, Error> {
        let document = guard::parse(&self.parse_text)?;
        let root = document.root_element();
        let start = root.range().start;
        let name_end = self.parse_text[start..]
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/'))
            .ok_or(Error::Invalid("unfinished root element"))?
            + start;
        let mut text = self.parse_text.clone();
        let mut old: Vec<_> = root
            .attributes()
            .filter(|a| a.namespace().is_none() && matches!(a.name(), "width" | "height"))
            .map(|a| a.range())
            .collect();
        old.sort_by_key(|range| range.start);
        for range in old.into_iter().rev() {
            text.replace_range(range, "");
        }
        text.insert_str(name_end, &format!(" width=\"{width}\" height=\"{height}\""));
        Ok(text)
    }
}

fn draw(
    text: &str,
    (width, height): (f64, f64),
    views: &[View],
    budget: u64,
    max_pixels: u64,
    cancel: &AtomicBool,
) -> Result<Vec<Rendered>, Error> {
    let cancelled = || cancel.load(Ordering::Relaxed);
    let found = Arc::new(Mutex::new(Found::default()));
    let fonts = Fonts {
        found: found.clone(),
    };
    // Embedded pictures decode to at most this many pixels together.
    let picture_limit = max_pixels.min(budget / 16);
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new({
                let found = found.clone();
                move |_, data, _, _| embedded(&found, picture_limit, data)
            }),
            resolve_string: Box::new({
                let found = found.clone();
                move |_, _, _| {
                    record(&found, Error::External("an external picture"));
                    None
                }
            }),
        },
        font: &fonts,
    };
    let options = usvg::Options {
        resources_dir: None,
        // An empty name stands for "no font family", see `Fonts`.
        font_family: String::new(),
        // A `use` counts as two levels.
        max_depth: guard::MAX_DEPTH * 2,
        ..usvg::Options::default()
    };
    if cancelled() {
        return Err(Error::Cancelled);
    }
    let tree = usvg::Tree::from_str(text, &options, &resolvers).map_err(|error| match error {
        usvg::Error::ElementsLimitReached => {
            Error::Resource("the document expands into too many elements")
        }
        usvg::Error::InvalidSize => Error::Unsupported("the document has no size"),
        error => Error::Decode(error.to_string()),
    })?;
    if let Some(problem) = found
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .problem
        .take()
    {
        return Err(problem);
    }

    let rounded = (width.round().max(1.), height.round().max(1.));
    let tree_size = tree.size();
    views
        .iter()
        .map(|view| {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let [x, y, w, h] = view
                .crop
                .map_or([0., 0., rounded.0, rounded.1], |crop| crop.map(f64::from));
            if w <= 0. || h <= 0. {
                return Err(Error::Unsupported("an empty crop"));
            }
            let scale = (f64::from(view.width) / w, f64::from(view.height) / h);
            let transform = tiny_skia::Transform::from_row(
                (rounded.0 / f64::from(tree_size.width()) * scale.0) as f32,
                0.,
                0.,
                (rounded.1 / f64::from(tree_size.height()) * scale.1) as f32,
                (-x * scale.0) as f32,
                (-y * scale.1) as f32,
            );
            let canvas = (view.width, view.height);
            let pixels = u64::from(view.width) * u64::from(view.height);
            let mut cost = Cost {
                work: 0,
                held: pixels * 4,
                max_held: layer_allowance(pixels).min(budget / 2),
            };
            cost.group(tree.root(), transform, canvas)?;
            let mut pixmap = tiny_skia::Pixmap::new(view.width, view.height)
                .ok_or(Error::Resource("the picture is too large to draw"))?;
            resvg::render(&tree, transform, &mut pixmap.as_mut());
            Ok(Rendered {
                width: view.width,
                height: view.height,
                pixels: pixmap.take(),
            })
        })
        .collect()
}

fn record(found: &Mutex<Found>, problem: Error) {
    let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
    found.problem.get_or_insert(problem);
}

/// Accept an embedded picture by its own header, never by its declared type.
/// A nested SVG document is refused.
fn embedded(found: &Mutex<Found>, limit: u64, data: Arc<Vec<u8>>) -> Option<usvg::ImageKind> {
    let Some((kind, pixels)) = picture(&data) else {
        record(
            found,
            Error::Unsupported("an embedded picture that is not PNG, JPEG, GIF or WebP"),
        );
        return None;
    };
    if moving(kind, &data) {
        record(
            found,
            Error::Active("an embedded picture is animated, and only one frame would be drawn"),
        );
        return None;
    }
    let mut state = found.lock().unwrap_or_else(PoisonError::into_inner);
    state.pixels = state.pixels.saturating_add(pixels);
    if state.pixels > limit {
        state
            .problem
            .get_or_insert(Error::Resource("the embedded pictures are too large"));
        return None;
    }
    drop(state);
    Some(match kind {
        Kind::Png => usvg::ImageKind::PNG(data),
        Kind::Jpeg => usvg::ImageKind::JPEG(data),
        Kind::Gif => usvg::ImageKind::GIF(data),
        Kind::Webp => usvg::ImageKind::WEBP(data),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Png,
    Jpeg,
    Gif,
    Webp,
}

/// The kind of a raster picture and the pixels its header declares.
fn picture(data: &[u8]) -> Option<(Kind, u64)> {
    let be16 = |at: usize| {
        data.get(at..)?
            .first_chunk()
            .map(|b| u16::from_be_bytes(*b))
    };
    let le16 = |at: usize| {
        data.get(at..)?
            .first_chunk()
            .map(|b| u16::from_le_bytes(*b))
    };
    let area = |w: u32, h: u32| u64::from(w) * u64::from(h);
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        if data.get(12..16)? != b"IHDR" {
            return None;
        }
        let side = |at: usize| {
            data.get(at..)?
                .first_chunk()
                .map(|b| u32::from_be_bytes(*b))
        };
        return Some((Kind::Png, area(side(16)?, side(20)?)));
    }
    if data.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        loop {
            if *data.get(at)? != 0xff {
                return None;
            }
            let marker = *data.get(at + 1)?;
            match marker {
                0xff => at += 1,
                0x01 | 0xd0..=0xd8 => at += 2,
                0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                    let pixels = area(be16(at + 7)?.into(), be16(at + 5)?.into());
                    return Some((Kind::Jpeg, pixels));
                }
                0xd9 | 0xda => return None,
                _ => at += 2 + usize::from(be16(at + 2)?),
            }
        }
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        let screen = area(le16(6)?.into(), le16(8)?.into());
        let flags = *data.get(10)?;
        let mut at = 13;
        if flags & 0x80 != 0 {
            at += 3 << ((flags & 7) + 1);
        }
        // The renderer draws the first frame at the frame's own size.
        loop {
            match *data.get(at)? {
                0x21 => {
                    at += 2;
                    while *data.get(at)? != 0 {
                        at += usize::from(*data.get(at)?) + 1;
                    }
                    at += 1;
                }
                0x2c => {
                    let frame = area(le16(at + 5)?.into(), le16(at + 7)?.into());
                    return Some((Kind::Gif, screen.max(frame)));
                }
                _ => return None,
            }
        }
    }
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        let decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(data)).ok()?;
        let (w, h) = decoder.dimensions();
        return Some((Kind::Webp, area(w, h)));
    }
    None
}

/// Whether a browser would animate the picture.
fn moving(kind: Kind, data: &[u8]) -> bool {
    match kind {
        Kind::Png => {
            let mut at = 8;
            // An animation is announced ahead of the picture data.
            while let Some(chunk) = data.get(at..).and_then(|rest| rest.first_chunk::<8>()) {
                let [a, b, c, d, name @ ..] = *chunk;
                if matches!(&name, b"acTL" | b"IDAT") {
                    return &name == b"acTL";
                }
                at = at.saturating_add(12 + u32::from_be_bytes([a, b, c, d]) as usize);
            }
            false
        }
        Kind::Gif => gif_frames(data) > 1,
        Kind::Webp => image_webp::WebPDecoder::new(std::io::Cursor::new(data))
            .is_ok_and(|decoder| decoder.is_animated()),
        Kind::Jpeg => false,
    }
}

/// The frames of a GIF, counting no further than two.
fn gif_frames(data: &[u8]) -> u32 {
    // Past a colour table named by `flags`.
    let table = |flags: u8| {
        if flags & 0x80 != 0 {
            3 << ((flags & 7) + 1)
        } else {
            0
        }
    };
    let Some(&flags) = data.get(10) else {
        return 0;
    };
    let mut at = 13 + table(flags);
    let mut frames = 0;
    while frames < 2 {
        match data.get(at) {
            Some(0x21) => at += 2,
            Some(0x2c) => {
                let Some(&flags) = data.get(at + 9) else {
                    break;
                };
                frames += 1;
                // The descriptor, its colour table and the code size.
                at += 11 + table(flags);
            }
            _ => break,
        }
        // The data blocks that follow either one.
        while let Some(&length) = data.get(at) {
            at += usize::from(length) + 1;
            if length == 0 {
                break;
            }
        }
    }
    frames
}

/// Installed fonts only. A missing family or glyph fails the whole picture
/// instead of drawing something else.
struct Fonts {
    found: Arc<Mutex<Found>>,
}

impl Fonts {
    fn face(&self, key: usvg::FontKey) -> Option<fontdb::ID> {
        let index = usize::try_from(key.0).ok()?;
        FONTS.faces().nth(index).map(|face| face.id)
    }
}

impl usvg::FontResolver for Fonts {
    fn select_font(&self, font: &usvg::Font) -> Option<usvg::FontKey> {
        use usvg::FontFamily as Family;
        let first = font.families().first()?;
        // The first family is the one the author asked for.
        let named = match first {
            Family::Named(name) if !name.is_empty() => Some(
                FONTS
                    .faces()
                    .flat_map(|face| face.families.iter())
                    .find(|(family, _)| family.eq_ignore_ascii_case(name))
                    .map(|(family, _)| family.as_str()),
            ),
            _ => None,
        };
        let families = match named {
            Some(Some(name)) => vec![fontdb::Family::Name(name)],
            Some(None) => Vec::new(),
            None => vec![
                match first {
                    Family::SansSerif => fontdb::Family::SansSerif,
                    Family::Cursive => fontdb::Family::Cursive,
                    Family::Fantasy => fontdb::Family::Fantasy,
                    Family::Monospace => fontdb::Family::Monospace,
                    _ => fontdb::Family::Serif,
                },
                fontdb::Family::Serif,
                fontdb::Family::SansSerif,
            ],
        };
        let face = (!families.is_empty())
            .then(|| {
                FONTS.query(&fontdb::Query {
                    families: &families,
                    weight: fontdb::Weight(font.weight()),
                    stretch: font.stretch().into(),
                    style: font.style().into(),
                })
            })
            .flatten();
        let key = face.and_then(|id| {
            let index = FONTS.faces().position(|face| face.id == id)?;
            Some(usvg::FontKey(index as u64))
        });
        if key.is_none() {
            record(
                &self.found,
                Error::Font(format!("the font {first} is not installed")),
            );
        }
        key
    }

    fn select_fallback(
        &self,
        c: char,
        _: &usvg::Font,
        _: &[usvg::FontKey],
    ) -> Option<usvg::FontKey> {
        record(
            &self.found,
            Error::Font(format!(
                "the chosen font has no glyph for U+{:04X}",
                u32::from(c)
            )),
        );
        None
    }

    fn load(&self, key: usvg::FontKey) -> Option<usvg::FontData> {
        let data = FONTS.with_face_data(self.face(key)?, |data, index| {
            usvg::FontData::new(data.to_vec(), index)
        });
        if data.is_none() {
            record(&self.found, Error::Font("a font cannot be read".into()));
        }
        data
    }
}

/// What drawing the tree would take, summed before it is drawn: the renderer
/// cannot be interrupted and does not limit its own layers.
struct Cost {
    work: u64,
    held: u64,
    max_held: u64,
}

/// Pixels of `rect` under `transform` that fall on the canvas.
fn covered(rect: tiny_skia::Rect, transform: tiny_skia::Transform, canvas: (u32, u32)) -> u64 {
    let Some(rect) = rect.transform(transform) else {
        return u64::from(canvas.0) * u64::from(canvas.1);
    };
    let side = |low: f32, high: f32, limit: u32| {
        let limit = limit as f32;
        (high.clamp(0., limit) - low.clamp(0., limit)).ceil() as u64 + 1
    };
    side(rect.left(), rect.right(), canvas.0).saturating_mul(side(
        rect.top(),
        rect.bottom(),
        canvas.1,
    ))
}

impl Cost {
    fn work(&mut self, pixels: u64) -> Result<(), Error> {
        self.work = self.work.saturating_add(pixels).saturating_add(64);
        if self.work > MAX_WORK {
            return Err(Error::Resource("drawing the document would take too long"));
        }
        Ok(())
    }

    fn hold(&mut self, bytes: u64) -> Result<u64, Error> {
        self.held = self.held.saturating_add(bytes);
        if self.held > self.max_held {
            return Err(Error::Resource(
                "drawing the document needs too much memory",
            ));
        }
        Ok(bytes)
    }

    fn group(
        &mut self,
        group: &usvg::Group,
        transform: tiny_skia::Transform,
        canvas: (u32, u32),
    ) -> Result<(), Error> {
        for node in group.children() {
            match node {
                usvg::Node::Group(child) => self.layer(child, transform, canvas)?,
                usvg::Node::Path(path) => self.path(path, transform, canvas)?,
                usvg::Node::Image(image) => {
                    let pixels = match image.kind() {
                        usvg::ImageKind::JPEG(data)
                        | usvg::ImageKind::PNG(data)
                        | usvg::ImageKind::GIF(data)
                        | usvg::ImageKind::WEBP(data) => picture(data).map_or(0, |found| found.1),
                        usvg::ImageKind::SVG(_) => {
                            return Err(Error::Unsupported("a nested SVG picture"));
                        }
                    };
                    let area = u64::from(canvas.0) * u64::from(canvas.1);
                    self.work(pixels.saturating_add(area))?;
                    let held = self.hold(pixels.saturating_add(area).saturating_mul(4))?;
                    self.held -= held;
                }
                usvg::Node::Text(text) => self.layer(text.flattened(), transform, canvas)?,
            }
        }
        Ok(())
    }

    fn layer(
        &mut self,
        group: &usvg::Group,
        transform: tiny_skia::Transform,
        canvas: (u32, u32),
    ) -> Result<(), Error> {
        let transform = transform.pre_concat(group.transform());
        self.work(0)?;
        if !group.should_isolate() {
            return self.group(group, transform, canvas);
        }
        let Some(bounds) = group.layer_bounding_box() else {
            return Ok(());
        };
        let bounds = bounds.to_rect();
        let area = if group.filters().is_empty() {
            covered(bounds, transform, canvas)
        } else {
            // A filtered layer may reach two canvases past each side.
            let limit = (u64::from(canvas.0) * u64::from(canvas.1)).saturating_mul(25);
            bounds.transform(transform).map_or(limit, |r| {
                ((f64::from(r.width()).ceil() * f64::from(r.height()).ceil()) as u64).min(limit)
            })
        };
        let size = bounds.transform(transform).map_or(canvas, |r| {
            let side = |v: f32, limit: u32| {
                (v.ceil() as u32)
                    .saturating_add(4)
                    .min(limit.saturating_mul(5))
            };
            (side(r.width(), canvas.0), side(r.height(), canvas.1))
        });
        let bytes = area.saturating_mul(4);
        let mut held = self.hold(bytes)?;
        self.work(area)?;
        for filter in group.filters() {
            let region = filter
                .rect()
                .to_rect()
                .transform(transform)
                .map_or(area, |r| {
                    let limit = (u64::from(canvas.0) * u64::from(canvas.1)).saturating_mul(25);
                    ((f64::from(r.width()).ceil() * f64::from(r.height()).ceil()) as u64).min(limit)
                });
            for node in filter.nodes() {
                // Every result is kept until the filter is done.
                held = held.saturating_add(self.hold(region.saturating_mul(4))?);
                let weight = match &node.primitive {
                    Primitive::ConvolveMatrix(matrix) => {
                        u64::from(matrix.order_x).saturating_mul(u64::from(matrix.order_y))
                    }
                    Primitive::Turbulence(noise) => 8 * noise.num_octaves.clamp(1, 16) as u64,
                    Primitive::Morphology(_) => 16,
                    Primitive::GaussianBlur(_)
                    | Primitive::DropShadow(_)
                    | Primitive::DiffuseLighting(_)
                    | Primitive::SpecularLighting(_) => 8,
                    Primitive::Image(content) => {
                        self.group(content, transform, size)?;
                        2
                    }
                    _ => 2,
                };
                self.work(region.saturating_mul(weight))?;
            }
        }
        let mut clip = group.clip_path();
        while let Some(path) = clip {
            held = held.saturating_add(self.hold(bytes)?);
            self.work(area)?;
            self.group(path.root(), transform.pre_concat(path.transform()), size)?;
            clip = path.clip_path();
        }
        let mut mask = group.mask();
        while let Some(current) = mask {
            held = held.saturating_add(self.hold(bytes.saturating_mul(2))?);
            self.work(area.saturating_mul(2))?;
            self.group(current.root(), transform, size)?;
            mask = current.mask();
        }
        self.group(group, transform, size)?;
        self.held -= held;
        Ok(())
    }

    fn path(
        &mut self,
        path: &usvg::Path,
        transform: tiny_skia::Transform,
        canvas: (u32, u32),
    ) -> Result<(), Error> {
        let segments = path.data().len() as u64;
        self.work(segments.saturating_mul(16))?;
        if !path.is_visible() {
            return Ok(());
        }
        let bounds = path.data().bounds();
        if let Some(fill) = path.fill() {
            self.work(covered(bounds, transform, canvas))?;
            self.paint(fill.paint(), transform)?;
        }
        if let Some(stroke) = path.stroke() {
            let reach = stroke.width().get() * stroke.miterlimit().get().max(1.) / 2.;
            let widened = tiny_skia::Rect::from_ltrb(
                bounds.left() - reach,
                bounds.top() - reach,
                bounds.right() + reach,
                bounds.bottom() + reach,
            )
            .unwrap_or(bounds);
            self.work(covered(widened, transform, canvas))?;
            self.paint(stroke.paint(), transform)?;
            if let Some(dashes) = stroke.dasharray() {
                let interval: f32 = dashes.iter().sum();
                let length: f32 = path
                    .data()
                    .points()
                    .windows(2)
                    .map(|p| (p[1].x - p[0].x).hypot(p[1].y - p[0].y))
                    .sum();
                // The renderer gives up past a million dashes per path.
                let count = (length / interval * dashes.len() as f32 / 2.).min(1e6);
                self.work((count as u64).saturating_mul(64))?;
            }
        }
        Ok(())
    }

    /// A pattern is drawn into its own picture for every path that uses it.
    fn paint(&mut self, paint: &usvg::Paint, transform: tiny_skia::Transform) -> Result<(), Error> {
        let usvg::Paint::Pattern(pattern) = paint else {
            return Ok(());
        };
        let (sx, sy) = transform.pre_concat(pattern.transform()).get_scale();
        let width = (pattern.rect().width() * sx).round() as u32;
        let height = (pattern.rect().height() * sy).round() as u32;
        if width == 0 || height == 0 {
            return Ok(());
        }
        let area = u64::from(width) * u64::from(height);
        let held = self.hold(area.saturating_mul(4))?;
        self.work(area)?;
        let scale = tiny_skia::Transform::from_scale(
            width as f32 / pattern.rect().width(),
            height as f32 / pattern.rect().height(),
        );
        self.group(pattern.root(), scale, (width, height))?;
        self.held -= held;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_headers_give_their_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&30_000_u32.to_be_bytes());
        png.extend_from_slice(&30_000_u32.to_be_bytes());
        assert_eq!(picture(&png), Some((Kind::Png, 900_000_000)));
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0, 2, 0xff, 0xc0, 0, 11, 8, 0, 7, 0, 5,
        ];
        assert_eq!(picture(&jpeg), Some((Kind::Jpeg, 35)));
        // A frame larger than the screen is what gets decoded.
        let gif = b"GIF89a\x01\0\x01\0\0\0\0\x2c\0\0\0\0\x10\0\x20\0\0";
        assert_eq!(picture(gif), Some((Kind::Gif, 512)));
        assert_eq!(picture(b"<svg/>"), None);
    }
}
