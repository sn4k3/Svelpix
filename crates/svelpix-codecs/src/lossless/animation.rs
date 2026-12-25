//! Animations as a sequence of whole RGBA canvases: animated WebP encoding
//! through libwebp, an independent decoder to check the result, and a
//! comparison of what two animations show over time.

mod libwebp;

use std::io::Cursor;

use image_webp::{LoopCount, WebPDecoder};

use super::{Error, Metadata};

pub use super::webp::{encode_webp_frames, with_animation_metadata};

/// Total canvas pixels visited across all frames of one animation.
pub const PIXEL_LIMIT: u64 = 1_000_000_000;
/// Total canvas pixels allowed per trial of a lossy animation search.
pub const SEARCH_PIXEL_LIMIT: u64 = 150_000_000;

/// One displayed state of an animation: 8-bit RGBA, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    pub rgba: Vec<u8>,
    /// Milliseconds, as stored in the file.
    pub duration: u32,
}

/// How many times the whole animation plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plays {
    Forever,
    Times(u16),
}

impl Plays {
    /// The WebP loop count: 0 plays forever, otherwise the number of plays.
    fn webp_loop_count(self) -> Result<u16, Error> {
        match self {
            Self::Forever => Ok(0),
            Self::Times(0) => Err(Error::Invalid("animation play count")),
            Self::Times(n) => Ok(n),
        }
    }
}

/// How long browsers show a frame: Chrome, Firefox and Safari show frames
/// of 10 ms or less for 100 ms, in GIF and WebP alike.
pub fn shown_duration(duration: u32) -> u32 {
    if duration <= 10 { 100 } else { duration }
}

/// Encode whole canvases as an animated WebP. `lossless` keeps every pixel;
/// otherwise every frame is lossy at `quality` and alpha stays exact.
pub fn encode_webp(
    width: u32,
    height: u32,
    plays: Plays,
    lossless: bool,
    quality: u8,
    frames: impl IntoIterator<Item = Result<Canvas, Error>>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    let mut encoder =
        libwebp::Encoder::new(width, height, plays.webp_loop_count()?, lossless, quality)?;
    let mut count = 0usize;
    for frame in frames {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let frame = frame?;
        encoder.add(&frame.rgba, frame.duration)?;
        count += 1;
    }
    if count == 0 {
        return Err(Error::Invalid("animation without frames"));
    }
    if cancelled() {
        return Err(Error::Cancelled);
    }
    encoder.finish()
}

/// An animated WebP from [`encode_webp`] with `xmp` appended as an `XMP `
/// chunk and flagged in its VP8X header.
pub fn with_xmp(mut webp: Vec<u8>, xmp: &[u8]) -> Result<Vec<u8>, Error> {
    const INVALID: Error = Error::Invalid("WebP");
    const XMP_FLAG: u8 = 0x04;
    let riff = webp
        .get(4..8)
        .and_then(|size| size.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or(INVALID)?;
    if webp.get(..4) != Some(b"RIFF")
        || webp.get(8..16) != Some(b"WEBPVP8X")
        || webp.len() < 30
        || riff as usize + 8 != webp.len()
        || webp[20] & XMP_FLAG != 0
    {
        return Err(INVALID);
    }
    let too_large = || Error::Unsupported("XMP too large for WebP");
    let len = u32::try_from(xmp.len()).map_err(|_| too_large())?;
    webp[20] |= XMP_FLAG;
    webp.extend_from_slice(b"XMP ");
    webp.extend_from_slice(&len.to_le_bytes());
    webp.extend_from_slice(xmp);
    if xmp.len() % 2 == 1 {
        webp.push(0);
    }
    let riff = u32::try_from(webp.len() - 8).map_err(|_| too_large())?;
    webp[4..8].copy_from_slice(&riff.to_le_bytes());
    Ok(webp)
}

/// The canvases an animated WebP shows, decoded by `image-webp` (pure Rust,
/// memory-limited) rather than libwebp, which wrote it.
pub struct WebpFrames<'a> {
    decoder: WebPDecoder<Cursor<&'a [u8]>>,
    pub width: u32,
    pub height: u32,
    pub plays: Plays,
    pub frames: u32,
    /// ICC, EXIF and XMP chunks, as stored.
    pub metadata: Metadata,
    read: u32,
    alpha: bool,
}

impl std::fmt::Debug for WebpFrames<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebpFrames")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("plays", &self.plays)
            .field("frames", &self.frames)
            .field("read", &self.read)
            .finish_non_exhaustive()
    }
}

fn decode_error(error: image_webp::DecodingError) -> Error {
    Error::Decode(error.to_string())
}

/// Whether `data` is an animated WebP.
pub fn is_animated_webp(data: &[u8]) -> bool {
    WebPDecoder::new(Cursor::new(data)).is_ok_and(|decoder| decoder.is_animated())
}

/// Refuse chunks an animated WebP copy could not carry and data after the
/// RIFF payload, as the still-image parser does.
fn check_chunks(data: &[u8]) -> Result<(), Error> {
    const INVALID: Error = Error::Invalid("WebP");
    let (header, mut rest) = data.split_first_chunk::<12>().ok_or(INVALID)?;
    let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if &header[..4] != b"RIFF" || &header[8..] != b"WEBP" || size < 4 {
        return Err(INVALID);
    }
    if size + 8 != data.len() {
        return Err(if size + 8 < data.len() {
            Error::Auxiliary("data after the WebP payload")
        } else {
            INVALID
        });
    }
    while !rest.is_empty() {
        let (chunk, tail) = rest.split_first_chunk::<8>().ok_or(INVALID)?;
        let len = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as usize;
        let padded = len.checked_add(len % 2).ok_or(INVALID)?;
        if !matches!(
            &chunk[..4],
            b"VP8X" | b"ICCP" | b"ANIM" | b"ANMF" | b"EXIF" | b"XMP "
        ) {
            return Err(Error::Auxiliary("unknown WebP chunk"));
        }
        rest = tail.get(padded..).ok_or(INVALID)?;
    }
    Ok(())
}

impl<'a> WebpFrames<'a> {
    /// `budget` caps the decoder's allocations in bytes.
    pub fn new(data: &'a [u8], budget: u64) -> Result<Self, Error> {
        let mut decoder = WebPDecoder::new(Cursor::new(data)).map_err(decode_error)?;
        decoder.set_memory_limit(usize::try_from(budget).unwrap_or(usize::MAX));
        if !decoder.is_animated() || decoder.num_frames() == 0 {
            return Err(Error::Invalid("animated WebP"));
        }
        // Disposed areas become transparent, as browsers show them.
        decoder.set_background_color([0; 4]).map_err(decode_error)?;
        let (width, height) = decoder.dimensions();
        let canvas = u64::from(width) * u64::from(height) * 4;
        if canvas > budget {
            return Err(Error::Resource("WebP animation canvas"));
        }
        let plays = match decoder.loop_count() {
            LoopCount::Forever => Plays::Forever,
            LoopCount::Times(n) => Plays::Times(n.get()),
        };
        check_chunks(data)?;
        let metadata = Metadata {
            icc: decoder.icc_profile().map_err(decode_error)?,
            exif: decoder.exif_metadata().map_err(decode_error)?,
            xmp: decoder.xmp_metadata().map_err(decode_error)?,
        };
        Ok(Self {
            metadata,
            alpha: decoder.has_alpha(),
            frames: decoder.num_frames(),
            decoder,
            width,
            height,
            plays,
            read: 0,
        })
    }
}

impl Iterator for WebpFrames<'_> {
    type Item = Result<Canvas, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.read >= self.frames {
            return None;
        }
        self.read += 1;
        let pixels = self.width as usize * self.height as usize;
        let channels = if self.alpha { 4 } else { 3 };
        let mut buffer = vec![0; pixels * channels];
        let duration = match self.decoder.read_frame(&mut buffer) {
            Ok(duration) => duration,
            Err(error) => {
                self.read = self.frames;
                return Some(Err(decode_error(error)));
            }
        };
        let rgba = if self.alpha {
            buffer
        } else {
            buffer
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[r, g, b]| [r, g, b, 255])
                .collect()
        };
        Some(Ok(Canvas { rgba, duration }))
    }
}

/// Walk two animations along the time browsers show them (see
/// [`shown_duration`]) and call `visit` once for every pair of canvases
/// shown at the same moment. Returns `false` when one animation ends before
/// the other. Identical consecutive canvases may be merged on either side.
pub fn walk<E, A: Timed, B: Timed>(
    source: impl IntoIterator<Item = Result<A, E>>,
    output: impl IntoIterator<Item = Result<B, E>>,
    visit: impl FnMut(&A, &B) -> Result<(), E>,
) -> Result<bool, E> {
    walk_timing(source, output, shown_duration, visit)
}

pub trait Timed {
    fn duration(&self) -> u32;
}

impl Timed for Canvas {
    fn duration(&self) -> u32 {
        self.duration
    }
}

fn next_timed<E, T: Timed>(
    frames: &mut impl Iterator<Item = Result<T, E>>,
    duration: &impl Fn(u32) -> u32,
) -> Result<Option<(u32, T)>, E> {
    frames
        .next()
        .transpose()
        .map(|frame| frame.map(|f| (duration(f.duration()), f)))
}

/// Walk a timeline using the supplied interpretation of each stored duration.
pub fn walk_timing<E, A: Timed, B: Timed>(
    source: impl IntoIterator<Item = Result<A, E>>,
    output: impl IntoIterator<Item = Result<B, E>>,
    duration: impl Fn(u32) -> u32,
    mut visit: impl FnMut(&A, &B) -> Result<(), E>,
) -> Result<bool, E> {
    let mut source = source.into_iter();
    let mut output = output.into_iter();
    let mut a = next_timed(&mut source, &duration)?;
    let mut b = next_timed(&mut output, &duration)?;
    loop {
        let (Some((left_a, canvas_a)), Some((left_b, canvas_b))) = (&mut a, &mut b) else {
            return Ok(a.is_none() && b.is_none());
        };
        visit(canvas_a, canvas_b)?;
        let step = (*left_a).min(*left_b);
        *left_a -= step;
        *left_b -= step;
        let (done_a, done_b) = (*left_a == 0, *left_b == 0);
        if done_a {
            a = next_timed(&mut source, &duration)?;
        }
        if done_b {
            b = next_timed(&mut output, &duration)?;
        }
    }
}

/// Whether two canvases show the same thing: fully transparent pixels match
/// whatever colour they hold.
pub fn same_shown(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .all(|(p, q)| (p[3] == 0 && q[3] == 0) || p == q)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(value: u8, duration: u32) -> Canvas {
        Canvas {
            rgba: [value, value, value, 255].repeat(4),
            duration,
        }
    }

    fn frames(list: &[(u8, u32)]) -> Vec<Result<Canvas, Error>> {
        list.iter().map(|&(v, d)| Ok(canvas(v, d))).collect()
    }

    #[test]
    fn webp_alpha_hint_may_be_set_for_opaque_frames() {
        use crate::lossless::webp::AnimatedWebp;
        let frames = |alpha| {
            (0..2).map(move |i| {
                Ok(Canvas {
                    rgba: [i * 100, 40, 50, alpha].repeat(4),
                    duration: 40,
                })
            })
        };
        let encode = |alpha| {
            encode_webp(2, 2, Plays::Forever, true, 100, frames(alpha), || false).expect("encode")
        };
        let mut opaque = encode(255);
        assert_eq!(opaque[20] & 16, 0);
        opaque[20] |= 16;
        let parsed = AnimatedWebp::parse(&opaque).expect("opaque animation with alpha hint");
        let optimized = parsed.optimize(None, None, || false).expect("optimize");
        assert_eq!(optimized[20], opaque[20]);
        assert!(
            WebpFrames::new(&optimized, 1 << 20)
                .expect("decode")
                .all(|frame| frame.is_ok())
        );

        let mut transparent = encode(128);
        assert_ne!(transparent[20] & 16, 0);
        transparent[20] &= !16;
        assert!(matches!(
            AnimatedWebp::parse(&transparent),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn walk_follows_shown_time_and_merged_frames() {
        let mut pairs = Vec::new();
        let same = walk(
            frames(&[(1, 50), (1, 30), (2, 0)]),
            frames(&[(1, 80), (2, 100)]),
            |a, b| {
                pairs.push((a.rgba[0], b.rgba[0]));
                Ok::<_, Error>(())
            },
        )
        .expect("walk");
        assert!(same);
        assert_eq!(pairs, [(1, 1), (1, 1), (2, 2)]);
        let longer = walk(frames(&[(1, 50)]), frames(&[(1, 60)]), |_, _| Ok(())).expect("walk");
        assert!(!longer);
    }

    #[test]
    fn webp_animation_round_trips_timing_loops_and_pixels() {
        let mut source = Vec::new();
        for (i, duration) in [(0u8, 40), (1, 0), (2, 1230), (3, 70)] {
            let mut rgba = Vec::new();
            for p in 0..24u8 {
                if p % 5 == i {
                    rgba.extend([0, 0, 0, 0]);
                } else {
                    rgba.extend([p * 9, i * 60, 255 - p, 255]);
                }
            }
            source.push(Canvas { rgba, duration });
        }
        for plays in [Plays::Forever, Plays::Times(1), Plays::Times(3)] {
            let bytes = encode_webp(
                6,
                4,
                plays,
                true,
                100,
                source.iter().cloned().map(Ok),
                || false,
            )
            .expect("encode");
            let decoded = WebpFrames::new(&bytes, 1 << 20).expect("decode");
            assert_eq!(
                (decoded.width, decoded.height, decoded.plays),
                (6, 4, plays)
            );
            let shown = decoded.collect::<Result<Vec<_>, _>>().expect("frames");
            assert_eq!(shown.len(), source.len());
            for (a, b) in source.iter().zip(&shown) {
                assert_eq!(a.duration, b.duration);
                assert!(same_shown(&a.rgba, &b.rgba));
            }
        }
        assert!(matches!(
            encode_webp(
                6,
                4,
                Plays::Forever,
                true,
                100,
                source.iter().cloned().map(Ok),
                || true
            ),
            Err(Error::Cancelled)
        ));
        assert!(encode_webp(6, 4, Plays::Forever, true, 100, Vec::new(), || false).is_err());
        assert!(WebpFrames::new(b"RIFF\0\0\0\0WEBP", 1 << 20).is_err());
    }
}
