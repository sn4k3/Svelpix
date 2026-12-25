//! GIF re-encodes each index stream with the GIF codec and copies its
//! surrounding blocks verbatim, including the screen and image descriptors.

use std::io::Read as _;
use std::num::NonZeroU64;

use gif::{DecodeOptions, DisposalMethod, Frame, MemoryLimit};

use super::Error;
use super::animation::{Canvas, Plays};
use crate::resize::{Samples, from8, to8};

const INVALID: Error = Error::Invalid("GIF");
const UNKNOWN: Error = Error::Auxiliary("GIF extension cannot be preserved");

fn take<'a>(rest: &mut &'a [u8], len: usize) -> Result<&'a [u8], Error> {
    let (bytes, tail) = rest.split_at_checked(len).ok_or(INVALID)?;
    *rest = tail;
    Ok(bytes)
}

fn subblocks(rest: &mut &[u8], mut block: impl FnMut(&[u8])) -> Result<(), Error> {
    loop {
        let (&len, tail) = rest.split_first().ok_or(INVALID)?;
        *rest = tail;
        if len == 0 {
            return Ok(());
        }
        block(take(rest, usize::from(len))?);
    }
}

fn table_entries(flags: u8) -> usize {
    if flags & 0x80 == 0 {
        0
    } else {
        2 << (flags & 7)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Gif<'a> {
    data: &'a [u8],
    header: &'a [u8],
    body: &'a [u8],
    global_entries: usize,
    pub width: u16,
    pub height: u16,
}

/// A comment extension holding `text`.
fn comment_extension(text: &[u8]) -> Vec<u8> {
    let mut out = vec![0x21, 0xfe];
    for block in text.chunks(255) {
        out.push(block.len() as u8);
        out.extend_from_slice(block);
    }
    out.push(0);
    out
}

/// Identifier of the application extension that holds XMP.
const XMP_ID: &[u8; 12] = b"\x0bXMP DataXMP";
/// After the XMP packet: the 257-byte "magic trailer" (0x01, then 0xFF down
/// to 0x00) and the block terminator, so readers that walk sub-blocks skip
/// the raw packet.
const XMP_TRAILER: usize = 258;

/// The packet of an XMP application extension; `None` unless the extension
/// has the exact XMP layout and the packet is non-empty UTF-8.
fn xmp_packet(raw: &[u8]) -> Option<&[u8]> {
    let body = raw.get(2..)?.strip_prefix(XMP_ID)?;
    let (packet, trailer) = body.split_at_checked(body.len().checked_sub(XMP_TRAILER)?)?;
    let magic = trailer[0] == 1
        && trailer[1..257]
            .iter()
            .rev()
            .enumerate()
            .all(|(i, &b)| usize::from(b) == i)
        && trailer[257] == 0;
    (magic && !packet.is_empty() && std::str::from_utf8(packet).is_ok()).then_some(packet)
}

/// `data` without the application extensions [`Gif::parse`] refuses as
/// unknown, and how many were removed; `None` when there are none or the
/// blocks cannot be walked. Loop extensions (`NETSCAPE…`, `ANIMEXTS…`) and
/// XMP stay, even when malformed, since they change how the file plays or
/// are carried; other extension kinds and data after the trailer stay too.
/// The result still faces every rule of [`Gif::parse`].
pub fn without_unknown_applications(data: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut rest = data;
    let header = take(&mut rest, 13).ok()?;
    take(&mut rest, 3 * table_entries(header[10])).ok()?;
    let mut out = data[..data.len() - rest.len()].to_vec();
    let mut dropped = 0;
    loop {
        let start = rest;
        match take(&mut rest, 1).ok()?[0] {
            0x3b => {
                out.extend_from_slice(start);
                break;
            }
            0x21 => {
                let label = take(&mut rest, 1).ok()?[0];
                subblocks(&mut rest, |_| {}).ok()?;
                let raw = &start[..start.len() - rest.len()];
                let id = raw.get(3..3 + usize::from(raw[2])).unwrap_or_default();
                let kept = label != 0xff
                    || raw[2..].starts_with(XMP_ID)
                    || id.starts_with(b"NETSCAPE")
                    || id.starts_with(b"ANIMEXTS");
                if kept {
                    out.extend_from_slice(raw);
                } else {
                    dropped += 1;
                }
            }
            0x2c => {
                let frame = take(&mut rest, 9).ok()?;
                take(&mut rest, 3 * table_entries(frame[8])).ok()?;
                take(&mut rest, 1).ok()?;
                subblocks(&mut rest, |_| {}).ok()?;
                out.extend_from_slice(&start[..start.len() - rest.len()]);
            }
            _ => return None,
        }
    }
    (dropped > 0).then_some((out, dropped))
}

/// Edit the XMP packet in place; `None` when nothing changed.
pub fn edit_metadata(data: &[u8], edit: super::MetadataEdit<'_>) -> Result<Option<Vec<u8>>, Error> {
    let gif = Gif::parse(data)?;
    let mut rest = gif.body;
    let mut packets = Vec::new();
    loop {
        match gif.block(&mut rest)? {
            Block::Xmp { packet, .. } => packets.push((super::Block::Xmp, packet)),
            Block::Trailer => break,
            _ => {}
        }
    }
    super::edit_slices(data, packets, edit)
}

/// An XMP application extension holding `packet`.
fn xmp_extension(packet: &[u8]) -> Vec<u8> {
    let mut out = vec![0x21, 0xff];
    out.extend_from_slice(XMP_ID);
    out.extend_from_slice(packet);
    out.push(1);
    out.extend((0..=255u8).rev());
    out.push(0);
    out
}

/// The text of a comment extension's sub-blocks.
fn comment_text(raw: &[u8]) -> Result<Vec<u8>, Error> {
    let mut rest = raw.get(2..).ok_or(INVALID)?;
    let mut text = Vec::new();
    subblocks(&mut rest, |block| text.extend_from_slice(block))?;
    Ok(text)
}

#[derive(Debug)]
enum Block<'a> {
    Extension(&'a [u8]),
    Comment(&'a [u8]),
    Xmp {
        raw: &'a [u8],
        packet: &'a [u8],
    },
    Image {
        prefix: &'a [u8],
        code: &'a [u8],
        width: u16,
        height: u16,
        entries: usize,
    },
    Trailer,
}

impl<'a> Gif<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let mut body = data;
        let header = take(&mut body, 13)?;
        let width = u16::from_le_bytes([header[6], header[7]]);
        let height = u16::from_le_bytes([header[8], header[9]]);
        let global_entries = table_entries(header[10]);
        if !matches!(&header[..6], b"GIF87a" | b"GIF89a")
            || width == 0
            || height == 0
            || (global_entries != 0 && usize::from(header[11]) >= global_entries)
        {
            return Err(INVALID);
        }
        take(&mut body, 3 * global_entries)?;
        let gif = Self {
            data,
            header: &data[..data.len() - body.len()],
            body,
            global_entries,
            width,
            height,
        };
        let mut rest = body;
        let mut seen_loop = false;
        let mut seen_xmp = false;
        let mut seen_image = false;
        let mut pending_control = false;
        loop {
            match gif.block(&mut rest)? {
                Block::Extension(bytes) if bytes[1] == 0xff => {
                    if seen_loop || seen_image || pending_control {
                        return Err(UNKNOWN);
                    }
                    seen_loop = true;
                }
                Block::Extension(_) => {
                    if pending_control {
                        return Err(INVALID);
                    }
                    pending_control = true;
                }
                Block::Image { .. } => {
                    seen_image = true;
                    pending_control = false;
                }
                Block::Xmp { .. } => {
                    if seen_xmp || pending_control {
                        return Err(UNKNOWN);
                    }
                    seen_xmp = true;
                }
                Block::Comment(_) => {}
                Block::Trailer if seen_image && !pending_control => return Ok(gif),
                Block::Trailer => return Err(INVALID),
            }
        }
    }

    fn block(self, rest: &mut &'a [u8]) -> Result<Block<'a>, Error> {
        let start = *rest;
        match take(rest, 1)?[0] {
            0x3b if rest.is_empty() => Ok(Block::Trailer),
            0x3b => Err(Error::Auxiliary("data after GIF trailer")),
            0x21 => {
                let label = take(rest, 1)?[0];
                subblocks(rest, |_| {})?;
                let raw = &start[..start.len() - rest.len()];
                if label == 0xfe {
                    return Ok(Block::Comment(raw));
                }
                if label == 0xff && raw[2..].starts_with(XMP_ID) {
                    let packet = xmp_packet(raw).ok_or(UNKNOWN)?;
                    return Ok(Block::Xmp { raw, packet });
                }
                match (label, &raw[2..]) {
                    (0xf9, [4, flags, _, _, _, 0]) if flags & 0xf0 == 0 => {}
                    (0xf9, _) => return Err(INVALID),
                    (
                        0xff,
                        [
                            11,
                            b'N',
                            b'E',
                            b'T',
                            b'S',
                            b'C',
                            b'A',
                            b'P',
                            b'E',
                            b'2',
                            b'.',
                            b'0',
                            3,
                            1,
                            _,
                            _,
                            0,
                        ],
                    ) => {}
                    _ => return Err(UNKNOWN),
                }
                Ok(Block::Extension(raw))
            }
            0x2c => {
                let frame = take(rest, 9)?;
                let left = u16::from_le_bytes([frame[0], frame[1]]);
                let top = u16::from_le_bytes([frame[2], frame[3]]);
                let width = u16::from_le_bytes([frame[4], frame[5]]);
                let height = u16::from_le_bytes([frame[6], frame[7]]);
                let local = table_entries(frame[8]);
                let entries = if local > 0 {
                    local
                } else {
                    self.global_entries
                };
                if width == 0
                    || height == 0
                    || entries == 0
                    || u32::from(left) + u32::from(width) > u32::from(self.width)
                    || u32::from(top) + u32::from(height) > u32::from(self.height)
                {
                    return Err(INVALID);
                }
                take(rest, 3 * local)?;
                let code = *rest;
                let prefix = &start[..start.len() - code.len()];
                if !matches!(take(rest, 1)?[0], 2..=8) {
                    return Err(INVALID);
                }
                subblocks(rest, |_| {})?;
                Ok(Block::Image {
                    prefix,
                    code: &code[..code.len() - rest.len()],
                    width,
                    height,
                    entries,
                })
            }
            _ => Err(INVALID),
        }
    }

    /// RGBA of a single-image GIF whose frame fills the screen. Animations
    /// and partial frames are refused.
    pub fn single_frame(self, budget: u64) -> Result<Samples, Error> {
        let mut options = DecodeOptions::new();
        options.check_lzw_end_code(true);
        options.set_color_output(gif::ColorOutput::RGBA);
        options.set_memory_limit(MemoryLimit::Bytes(
            NonZeroU64::new(budget).unwrap_or(NonZeroU64::MIN),
        ));
        let error = |e: gif::DecodingError| Error::Decode(e.to_string());
        let mut decoder = options.read_info(self.data).map_err(error)?;
        let frame = decoder.read_next_frame().map_err(error)?.ok_or(INVALID)?;
        if (frame.left, frame.top, frame.width, frame.height) != (0, 0, self.width, self.height) {
            return Err(Error::Unsupported("GIF frame smaller than its screen"));
        }
        let data = frame.buffer.iter().map(|&v| from8(v)).collect();
        // The reader stops at the last pixel, and moving on would skip an end
        // code still unread there and report it missing. Ask for one more
        // pixel instead: that reads the end code, or fails without one.
        if decoder.fill_buffer(&mut [0; 4]).map_err(error)? {
            return Err(Error::Decode("GIF frame has too many pixels".into()));
        }
        if decoder.read_next_frame().map_err(error)?.is_some() {
            return Err(Error::Unsupported("animated GIF cannot be resized"));
        }
        Ok(Samples {
            width: u32::from(self.width),
            height: u32::from(self.height),
            channels: 4,
            alpha: true,
            data,
        })
    }

    /// The number of images in the file.
    pub fn frame_count(self) -> Result<usize, Error> {
        let mut rest = self.body;
        let mut count = 0;
        loop {
            match self.block(&mut rest)? {
                Block::Image { .. } => count += 1,
                Block::Trailer => return Ok(count),
                _ => {}
            }
        }
    }

    /// How many times browsers play the file: once without a NETSCAPE2.0
    /// loop extension, forever for a loop count of 0, otherwise the loop
    /// count plus the first play.
    pub fn plays(self) -> Result<Plays, Error> {
        match self.play_count()? {
            0 => Ok(Plays::Forever),
            n => u16::try_from(n)
                .map(Plays::Times)
                .map_err(|_| Error::Unsupported("GIF loop count beyond WebP's range")),
        }
    }

    /// The full GIF play count, for targets that can keep it.
    pub fn play_count(self) -> Result<u32, Error> {
        let mut rest = self.body;
        loop {
            match self.block(&mut rest)? {
                Block::Extension(raw) if raw[1] == 0xff => {
                    let count = u16::from_le_bytes([raw[16], raw[17]]);
                    return Ok(if count == 0 { 0 } else { u32::from(count) + 1 });
                }
                Block::Image { .. } | Block::Trailer => return Ok(1),
                _ => {}
            }
        }
    }

    /// Every displayed state of the animation as a whole RGBA canvas, with
    /// its delay. Frames are composed as browsers do: transparent pixels
    /// keep what is below them, the background colour is ignored (cleared
    /// areas become transparent), and each frame's disposal applies before
    /// the next frame. `budget` caps the decoder's memory.
    pub fn canvases(self, budget: u64) -> Result<GifCanvases<'a>, Error> {
        let pixels = usize::from(self.width) * usize::from(self.height);
        // The canvas, a copy for "restore to previous", the frame and the
        // emitted copy.
        if pixels as u64 * 16 > budget {
            return Err(Error::Resource("GIF animation canvas"));
        }
        // Check every index stream, end code included, the way the optimizer
        // does. The reader below can stop before a
        // small frame's end code and then report it missing.
        if !self.frames_equal(self, budget)? {
            return Err(INVALID);
        }
        let mut options = DecodeOptions::new();
        options.check_lzw_end_code(false);
        options.set_color_output(gif::ColorOutput::RGBA);
        options.set_memory_limit(MemoryLimit::Bytes(
            NonZeroU64::new(budget).unwrap_or(NonZeroU64::MIN),
        ));
        let decoder = options.read_info(self.data).map_err(gif_error)?;
        Ok(GifCanvases {
            decoder,
            width: usize::from(self.width),
            canvas: vec![0; pixels * 4],
            dispose: None,
        })
    }

    /// An animated GIF of whole RGBA canvases (alpha 0 or 255), each with a
    /// duration in whole hundredths of a second (milliseconds divisible by
    /// 10). Each frame gets its own palette: exact with at most 256 colours,
    /// otherwise quantized. Without `clears`, a frame stores only the
    /// rectangle that changed and leaves unchanged pixels transparent, so the
    /// previous frame shows through. With `clears` (some pixel turns
    /// transparent between frames), every frame is a whole canvas restored to
    /// the background (transparent) after it is shown. Identical consecutive
    /// canvases are merged into one longer frame.
    pub fn encode_animation(
        width: u16,
        height: u16,
        plays: Plays,
        clears: bool,
        frames: impl IntoIterator<Item = Result<Canvas, Error>>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        let count = match plays {
            Plays::Forever => 0,
            Plays::Times(0) => return Err(Error::Invalid("animation play count")),
            Plays::Times(n) => u32::from(n),
        };
        Self::encode_canvases((width, height), count, clears, false, frames, cancelled)
    }

    /// Encode GIF canvases. APNG conversions preserve shown time on merges
    /// and keep at most 256 source colours exact when storing changes.
    pub fn encode_canvases(
        (width, height): (u16, u16),
        plays: u32,
        clears: bool,
        preserve_canvases: bool,
        frames: impl IntoIterator<Item = Result<Canvas, Error>>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        let (w, h) = (usize::from(width), usize::from(height));
        if w == 0 || h == 0 {
            return Err(INVALID);
        }
        let encode = |e: gif::EncodingError| Error::Encode(e.to_string());
        let mut encoder = gif::Encoder::new(Vec::new(), width, height, &[]).map_err(encode)?;
        match plays {
            0 => encoder.set_repeat(gif::Repeat::Infinite).map_err(encode)?,
            1 => {}
            n => {
                let repeats = u16::try_from(n - 1)
                    .map_err(|_| Error::Unsupported("play count exceeds the GIF range"))?;
                encoder
                    .set_repeat(gif::Repeat::Finite(repeats))
                    .map_err(encode)?;
            }
        }
        let mut previous: Option<Vec<u8>> = None;
        let mut pending: Option<Frame<'static>> = None;
        for canvas in frames {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let canvas = canvas?;
            if canvas.rgba.len() != w * h * 4
                || canvas.duration % 10 != 0
                || canvas
                    .rgba
                    .iter()
                    .skip(3)
                    .step_by(4)
                    .any(|&a| a != 0 && a != 255)
            {
                return Err(INVALID);
            }
            let delay = u16::try_from(canvas.duration / 10)
                .map_err(|_| Error::Unsupported("frame longer than GIF allows"))?;
            if let (Some(before), Some(frame)) = (&previous, &mut pending)
                && *before == canvas.rgba
                && let Some(longer) = frame.delay.checked_add(delay)
                && (!preserve_canvases || {
                    let shown = |n: u16| super::animation::shown_duration(u32::from(n) * 10);
                    shown(longer) == shown(frame.delay) + shown(delay)
                })
            {
                frame.delay = longer;
                continue;
            }
            // The rectangle to store and the pixels in it; transparent pixels
            // leave what is below.
            let (x, y, rw, rh, mut rgba) = match &previous {
                Some(before) if !clears => {
                    let changed =
                        |i: usize| before[i * 4..i * 4 + 4] != canvas.rgba[i * 4..i * 4 + 4];
                    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
                    for i in (0..w * h).filter(|&i| changed(i)) {
                        let (px, py) = (i % w, i / w);
                        (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
                    }
                    if x0 > x1 {
                        // Same canvas, but the merged delay would overflow.
                        (0, 0, 1, 1, vec![0; 4])
                    } else {
                        let mut rgba = Vec::with_capacity((x1 - x0 + 1) * (y1 - y0 + 1) * 4);
                        // A synthetic transparent colour cannot displace one
                        // of the 256 source colours in an exact frame.
                        let palette_full = preserve_canvases && {
                            let mut colors = std::collections::BTreeSet::new();
                            canvas.rgba.as_chunks::<4>().0.iter().all(|p| {
                                let color = if p[3] == 0 { [0; 4] } else { *p };
                                colors.insert(color);
                                colors.len() <= 256
                            }) && colors.len() == 256
                                && !colors.contains(&[0; 4])
                        };
                        for py in y0..=y1 {
                            for px in x0..=x1 {
                                let i = py * w + px;
                                if palette_full || changed(i) {
                                    rgba.extend_from_slice(&canvas.rgba[i * 4..i * 4 + 4]);
                                } else {
                                    rgba.extend([0; 4]);
                                }
                            }
                        }
                        (x0, y0, x1 - x0 + 1, y1 - y0 + 1, rgba)
                    }
                }
                _ => (0, 0, w, h, canvas.rgba.clone()),
            };
            let mut frame = Frame::from_rgba_speed(rw as u16, rh as u16, &mut rgba, 10);
            frame.left = x as u16;
            frame.top = y as u16;
            frame.delay = delay;
            frame.dispose = if clears {
                DisposalMethod::Background
            } else {
                DisposalMethod::Keep
            };
            if let Some(done) = pending.replace(frame) {
                encoder.write_frame(&done).map_err(encode)?;
            }
            previous = Some(canvas.rgba);
        }
        let last = pending.ok_or(Error::Invalid("animation without frames"))?;
        encoder.write_frame(&last).map_err(encode)?;
        encoder
            .into_inner()
            .map_err(|e| Error::Encode(e.to_string()))
    }

    /// A single-image GIF of `image` (RGBA): at most 256 colours, alpha
    /// below one half becomes transparent.
    pub fn encode_rgba(image: &Samples) -> Result<Vec<u8>, Error> {
        let (Ok(width), Ok(height)) = (u16::try_from(image.width), u16::try_from(image.height))
        else {
            return Err(INVALID);
        };
        if image.channels != 4
            || width == 0
            || height == 0
            || image.data.len() != usize::from(width) * usize::from(height) * 4
        {
            return Err(INVALID);
        }
        let mut rgba: Vec<u8> = image
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                if to8(p[3]) < 128 {
                    [0, 0, 0, 0]
                } else {
                    [to8(p[0]), to8(p[1]), to8(p[2]), 255]
                }
            })
            .collect();
        let frame = Frame::from_rgba_speed(width, height, &mut rgba, 10);
        let encode = |e: gif::EncodingError| Error::Encode(e.to_string());
        let mut encoder = gif::Encoder::new(Vec::new(), width, height, &[]).map_err(encode)?;
        encoder.write_frame(&frame).map_err(encode)?;
        encoder
            .into_inner()
            .map_err(|e| Error::Encode(e.to_string()))
    }

    /// Whether a comment can be added: GIF87a has no extensions.
    pub fn takes_comments(self) -> bool {
        self.header.starts_with(b"GIF89a")
    }

    /// The text of every comment extension, in file order.
    pub fn comments(self) -> Result<Vec<Vec<u8>>, Error> {
        let mut rest = self.body;
        let mut comments = Vec::new();
        loop {
            match self.block(&mut rest)? {
                Block::Comment(raw) => comments.push(comment_text(raw)?),
                Block::Trailer => return Ok(comments),
                _ => {}
            }
        }
    }

    pub fn without_comments(self, prefix: &str) -> Result<Vec<u8>, Error> {
        let mut output = self.header.to_vec();
        let mut rest = self.body;
        loop {
            let before = rest;
            match self.block(&mut rest)? {
                Block::Comment(raw) if comment_text(raw)?.starts_with(prefix.as_bytes()) => {}
                Block::Trailer => {
                    output.extend_from_slice(before);
                    return Ok(output);
                }
                _ => output.extend_from_slice(&before[..before.len() - rest.len()]),
            }
        }
    }

    /// The packet of the XMP application extension, if there is one.
    pub fn xmp(self) -> Result<Option<&'a [u8]>, Error> {
        let mut rest = self.body;
        loop {
            match self.block(&mut rest)? {
                Block::Xmp { packet, .. } => return Ok(Some(packet)),
                Block::Trailer => return Ok(None),
                _ => {}
            }
        }
    }

    /// This GIF89a with `packet` as its XMP extension, after the screen
    /// header and any loop extension. Refused when the file already has XMP
    /// or the packet cannot be stored raw: empty, not UTF-8, or holding a
    /// NUL byte (which would end the extension early).
    pub fn with_xmp(self, packet: &[u8]) -> Result<Vec<u8>, Error> {
        if !self.takes_comments() {
            return Err(Error::Layout("GIF87a cannot carry XMP"));
        }
        if packet.is_empty() || packet.contains(&0) || std::str::from_utf8(packet).is_err() {
            return Err(Error::Layout("XMP packet cannot be stored in a GIF"));
        }
        if self.xmp()?.is_some() {
            return Err(Error::Layout("GIF already has XMP"));
        }
        let mut rest = self.body;
        let at = match self.block(&mut rest)? {
            Block::Extension(raw) if raw[1] == 0xff => self.header.len() + raw.len(),
            _ => self.header.len(),
        };
        let out = [&self.data[..at], &xmp_extension(packet), &self.data[at..]].concat();
        if Gif::parse(&out)?.xmp()? != Some(packet) {
            return Err(Error::Layout("XMP packet cannot be stored in a GIF"));
        }
        Ok(out)
    }

    /// Recompress every index stream, keeping the other blocks. `strip`
    /// drops the comments and XMP; `comment` adds one before the trailer of a
    /// GIF89a.
    pub fn optimize(
        self,
        budget: u64,
        strip: bool,
        comment: Option<&str>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        let mut rest = self.body;
        let mut output = self.header.to_vec();
        loop {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            match self.block(&mut rest)? {
                Block::Extension(bytes) => output.extend_from_slice(bytes),
                Block::Comment(_) | Block::Xmp { .. } if strip => {}
                Block::Comment(bytes) | Block::Xmp { raw: bytes, .. } => {
                    output.extend_from_slice(bytes);
                }
                Block::Image {
                    prefix,
                    code,
                    width,
                    height,
                    entries,
                } => {
                    let mut frame = decode(code, width, height, entries, budget)?;
                    frame.make_lzw_pre_encoded();
                    let (&minimum, compressed) = frame.buffer.split_first().ok_or(INVALID)?;
                    let new_size = compressed.len() + compressed.len().div_ceil(255) + 2;
                    output.extend_from_slice(prefix);
                    if new_size < code.len() {
                        output.push(minimum);
                        for block in compressed.chunks(255) {
                            output.push(block.len() as u8);
                            output.extend_from_slice(block);
                        }
                        output.push(0);
                    } else {
                        output.extend_from_slice(code);
                    }
                }
                Block::Trailer => {
                    if let Some(text) = comment.filter(|_| self.takes_comments()) {
                        output.extend_from_slice(&comment_extension(text.as_bytes()));
                    }
                    output.push(0x3b);
                    return Ok(output);
                }
            }
        }
    }

    /// Compare the inputs to every compositing step. An identical initial
    /// screen, frame rectangle, palette, transparency, index stream, and
    /// disposal produce the same displayed and next canvas at every frame.
    /// This also compares timing and looping and avoids storing whole canvases.
    /// Comments and XMP do not affect the display and are compared by
    /// [`Self::comments`] and [`Self::xmp`].
    pub fn frames_equal(self, candidate: Self, budget: u64) -> Result<bool, Error> {
        if self.header != candidate.header {
            return Ok(false);
        }
        let mut source = self.body;
        let mut output = candidate.body;
        let next = |gif: Self, rest: &mut &'a [u8]| loop {
            match gif.block(rest) {
                Ok(Block::Comment(_) | Block::Xmp { .. }) => {}
                other => return other,
            }
        };
        loop {
            match (next(self, &mut source)?, next(candidate, &mut output)?) {
                (Block::Extension(a), Block::Extension(b)) if a == b => {}
                (
                    Block::Image {
                        prefix,
                        code: a,
                        width,
                        height,
                        entries,
                    },
                    Block::Image {
                        prefix: other,
                        code: b,
                        ..
                    },
                ) if prefix == other => {
                    let a = decode(a, width, height, entries, budget)?;
                    let b = decode(b, width, height, entries, budget)?;
                    if a.buffer != b.buffer {
                        return Ok(false);
                    }
                }
                (Block::Trailer, Block::Trailer) => return Ok(true),
                _ => return Ok(false),
            }
        }
    }
}

fn gif_error(error: gif::DecodingError) -> Error {
    Error::Decode(error.to_string())
}

/// What to do with a frame's area before the next frame is drawn.
#[derive(Debug)]
enum Dispose {
    Clear {
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    },
    Restore(Vec<u8>),
}

/// The canvases of a GIF animation; see [`Gif::canvases`].
pub struct GifCanvases<'a> {
    decoder: gif::Decoder<&'a [u8]>,
    width: usize,
    canvas: Vec<u8>,
    dispose: Option<Dispose>,
}

impl std::fmt::Debug for GifCanvases<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GifCanvases")
            .field("width", &self.width)
            .finish_non_exhaustive()
    }
}

impl GifCanvases<'_> {
    fn compose(&mut self) -> Result<Option<Canvas>, Error> {
        match self.dispose.take() {
            Some(Dispose::Clear { x, y, w, h }) => {
                for row in y..y + h {
                    let start = (row * self.width + x) * 4;
                    self.canvas[start..start + w * 4].fill(0);
                }
            }
            Some(Dispose::Restore(previous)) => self.canvas = previous,
            None => {}
        }
        let Some(frame) = self.decoder.read_next_frame().map_err(gif_error)? else {
            return Ok(None);
        };
        let (x, y) = (usize::from(frame.left), usize::from(frame.top));
        let (w, h) = (usize::from(frame.width), usize::from(frame.height));
        if frame.buffer.len() != w * h * 4 || (y + h) * self.width * 4 > self.canvas.len() {
            return Err(INVALID);
        }
        self.dispose = match frame.dispose {
            DisposalMethod::Background => Some(Dispose::Clear { x, y, w, h }),
            DisposalMethod::Previous => Some(Dispose::Restore(self.canvas.clone())),
            DisposalMethod::Any | DisposalMethod::Keep => None,
        };
        for (row, pixels) in frame.buffer.chunks_exact(w * 4).enumerate() {
            let start = ((y + row) * self.width + x) * 4;
            for (target, pixel) in self.canvas[start..start + w * 4]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(pixels.as_chunks::<4>().0)
            {
                if pixel[3] != 0 {
                    *target = *pixel;
                }
            }
        }
        Ok(Some(Canvas {
            rgba: self.canvas.clone(),
            duration: u32::from(frame.delay) * 10,
        }))
    }
}

impl Iterator for GifCanvases<'_> {
    type Item = Result<Canvas, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        self.compose().transpose()
    }
}

/// The palette indexes of one image. Its stream must hold exactly the pixels
/// of the frame, then the end code.
fn decode(
    code: &[u8],
    width: u16,
    height: u16,
    entries: usize,
    budget: u64,
) -> Result<Frame<'static>, Error> {
    // The stream is read as a GIF of its own: the crate's `FrameDecoder` never
    // returns when the end code comes before the last pixel, and does not
    // notice when it is missing after it. The descriptor is never interlaced,
    // which keeps interlaced rows in their physical order, just as the
    // unchanged original descriptor instructs the renderer to read them.
    let [w0, w1] = width.to_le_bytes();
    let [h0, h1] = height.to_le_bytes();
    let mut start = b"GIF89a".to_vec();
    // The screen, and a palette of two colours that the reader insists on.
    start.extend_from_slice(&[w0, w1, h0, h1, 0x80, 0, 0]);
    start.extend_from_slice(&[0; 6]);
    start.extend_from_slice(&[0x2c, 0, 0, 0, 0, w0, w1, h0, h1, 0]);

    let mut options = DecodeOptions::new();
    options.check_lzw_end_code(true);
    options.set_color_output(gif::ColorOutput::Indexed);
    options.set_memory_limit(MemoryLimit::Bytes(
        NonZeroU64::new(budget).unwrap_or(NonZeroU64::MIN),
    ));
    let mut decoder = options
        .read_info(start.as_slice().chain(code))
        .map_err(gif_error)?;
    let frame = decoder
        .read_next_frame()
        .map_err(gif_error)?
        .ok_or(INVALID)?
        .clone();
    // One more pixel, to read the end code (see `Gif::single_frame`).
    if decoder.fill_buffer(&mut [0]).map_err(gif_error)? {
        return Err(Error::Decode("GIF frame has too many pixels".into()));
    }
    if frame
        .buffer
        .iter()
        .any(|&index| usize::from(index) >= entries)
    {
        return Err(Error::Decode("GIF index outside palette".into()));
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gif::{Encoder, Repeat};

    /// Palette: 0 transparent, 1 red, 2 green, 3 blue.
    const PALETTE: [u8; 12] = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];

    fn frame(
        rect: (u16, u16, u16, u16),
        index: u8,
        hole: Option<usize>,
        delay: u16,
        dispose: DisposalMethod,
    ) -> Frame<'static> {
        let (left, top, width, height) = rect;
        let mut buffer = vec![index; usize::from(width) * usize::from(height)];
        if let Some(hole) = hole {
            buffer[hole] = 0;
        }
        Frame {
            left,
            top,
            width,
            height,
            delay,
            dispose,
            transparent: Some(0),
            buffer: buffer.into(),
            ..Frame::default()
        }
    }

    fn animation(repeat: Option<Repeat>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = Encoder::new(&mut out, 4, 4, &PALETTE).expect("encoder");
        if let Some(repeat) = repeat {
            encoder.set_repeat(repeat).expect("repeat");
        }
        for frame in [
            frame((0, 0, 4, 4), 1, Some(0), 5, DisposalMethod::Keep),
            frame((1, 1, 2, 2), 3, None, 0, DisposalMethod::Background),
            frame((0, 0, 2, 2), 2, Some(3), 7, DisposalMethod::Previous),
            frame((3, 3, 1, 1), 3, None, 2, DisposalMethod::Keep),
        ] {
            encoder.write_frame(&frame).expect("frame");
        }
        drop(encoder);
        out
    }

    fn pixel(canvas: &Canvas, x: usize, y: usize) -> [u8; 4] {
        let at = (y * 4 + x) * 4;
        canvas.rgba[at..at + 4].try_into().expect("pixel")
    }

    #[test]
    fn canvases_follow_transparency_and_disposal() {
        const RED: [u8; 4] = [255, 0, 0, 255];
        const GREEN: [u8; 4] = [0, 255, 0, 255];
        const BLUE: [u8; 4] = [0, 0, 255, 255];
        const CLEAR: [u8; 4] = [0; 4];
        let bytes = animation(Some(Repeat::Infinite));
        let gif = Gif::parse(&bytes).expect("parse");
        assert_eq!(gif.frame_count().expect("count"), 4);
        assert_eq!(gif.plays().expect("plays"), Plays::Forever);
        let canvases = gif
            .canvases(1 << 20)
            .expect("canvases")
            .collect::<Result<Vec<_>, _>>()
            .expect("frames");
        let durations: Vec<_> = canvases.iter().map(|c| c.duration).collect();
        assert_eq!(durations, [50, 0, 70, 20]);
        // A transparent pixel in the first frame leaves the empty canvas.
        assert_eq!(pixel(&canvases[0], 0, 0), CLEAR);
        assert_eq!(pixel(&canvases[0], 1, 1), RED);
        assert_eq!(pixel(&canvases[1], 1, 1), BLUE);
        // "Restore to background" cleared the blue square before frame 3,
        // whose own hole shows that cleared area.
        assert_eq!(pixel(&canvases[2], 0, 0), GREEN);
        assert_eq!(pixel(&canvases[2], 1, 1), CLEAR);
        assert_eq!(pixel(&canvases[2], 2, 2), CLEAR);
        // "Restore to previous" brought back frame 2's result minus the square.
        assert_eq!(pixel(&canvases[3], 0, 0), CLEAR);
        assert_eq!(pixel(&canvases[3], 1, 0), RED);
        assert_eq!(pixel(&canvases[3], 1, 1), CLEAR);
        assert_eq!(pixel(&canvases[3], 3, 3), BLUE);

        for (repeat, plays) in [
            (None, Plays::Times(1)),
            (Some(Repeat::Finite(2)), Plays::Times(3)),
        ] {
            let bytes = animation(repeat);
            assert_eq!(
                Gif::parse(&bytes).and_then(Gif::plays).expect("plays"),
                plays
            );
        }
        let bytes = animation(Some(Repeat::Finite(u16::MAX)));
        assert!(Gif::parse(&bytes).and_then(Gif::plays).is_err());
        assert!(gif.canvases(16).is_err());
    }

    #[test]
    fn animation_encoder_rebuilds_the_canvases() {
        let canvas = |step: u8, hole: bool, duration| {
            let mut rgba = Vec::new();
            for i in 0..48u8 {
                if hole && i % 7 == 0 {
                    rgba.extend([0; 4]);
                } else if i / 6 == step {
                    rgba.extend([200, step * 40, 30, 255]);
                } else {
                    rgba.extend([i * 5, 90, 255 - i, 255]);
                }
            }
            Canvas { rgba, duration }
        };
        for clears in [false, true] {
            let source = [
                canvas(0, false, 40),
                canvas(1, false, 0),
                canvas(1, false, 30),
                canvas(2, clears, 120),
            ];
            for plays in [Plays::Forever, Plays::Times(1), Plays::Times(4)] {
                let bytes = Gif::encode_animation(
                    8,
                    6,
                    plays,
                    clears,
                    source.iter().cloned().map(Ok),
                    || false,
                )
                .expect("encode");
                let gif = Gif::parse(&bytes).expect("parse");
                assert_eq!(gif.plays().expect("plays"), plays);
                // The identical third canvas joins the second.
                assert_eq!(gif.frame_count().expect("frames"), 3);
                let shown = gif
                    .canvases(1 << 20)
                    .expect("canvases")
                    .collect::<Result<Vec<_>, _>>()
                    .expect("frames");
                assert_eq!(shown[0], source[0]);
                assert_eq!(shown[1].rgba, source[1].rgba);
                assert_eq!(shown[1].duration, 30);
                assert!(super::super::animation::same_shown(
                    &shown[2].rgba,
                    &source[3].rgba
                ));
            }
        }
        let odd = Canvas {
            rgba: vec![9; 8 * 6 * 4],
            duration: 15,
        };
        assert!(Gif::encode_animation(8, 6, Plays::Forever, false, [Ok(odd)], || false).is_err());
        assert!(matches!(
            Gif::encode_animation(
                8,
                6,
                Plays::Forever,
                false,
                [Ok(canvas(0, false, 10))],
                || true
            ),
            Err(Error::Cancelled)
        ));
    }

    const PACKET: &[u8] = br#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"/><?xpacket end="r"?>"#;

    /// `bytes` with `blocks` inserted after the header and global table.
    fn with_blocks(bytes: &[u8], blocks: &[&[u8]]) -> Vec<u8> {
        let at = Gif::parse(bytes).expect("parse").header.len();
        [&bytes[..at], &blocks.concat(), &bytes[at..]].concat()
    }

    #[test]
    fn xmp_extension_is_read_kept_and_stripped() {
        let source = animation(Some(Repeat::Infinite));
        // Photoshop writes the loop extension first, then XMP.
        let loop_start = Gif::parse(&source).expect("parse").header.len();
        assert_eq!(source[loop_start..loop_start + 3], [0x21, 0xff, 11]);
        let loop_end = loop_start + 19;
        let xmp = xmp_extension(PACKET);
        let bytes = [&source[..loop_end], &xmp, &source[loop_end..]].concat();
        let gif = Gif::parse(&bytes).expect("parse");
        assert_eq!(gif.xmp().expect("xmp"), Some(PACKET));
        assert_eq!(gif.plays().expect("plays"), Plays::Forever);
        assert_eq!(gif.frame_count().expect("count"), 4);
        let shown = |gif: Gif<'_>| {
            gif.canvases(1 << 20)
                .expect("canvases")
                .collect::<Result<Vec<_>, _>>()
                .expect("frames")
        };
        assert_eq!(
            shown(gif),
            shown(Gif::parse(&source).expect("parse")),
            "XMP does not change the display"
        );
        for strip in [false, true] {
            let out = gif
                .optimize(1 << 20, strip, None, || false)
                .expect("optimize");
            let copy = Gif::parse(&out).expect("copy");
            assert_eq!(copy.xmp().expect("xmp"), (!strip).then_some(PACKET));
            assert!(gif.frames_equal(copy, 1 << 20).expect("compare"));
        }
        // XMP before the loop extension is fine too.
        let first = with_blocks(&source, &[&xmp]);
        assert_eq!(
            Gif::parse(&first).and_then(Gif::xmp).expect("xmp"),
            Some(PACKET)
        );
        assert_eq!(Gif::parse(&source).and_then(Gif::xmp).expect("xmp"), None);
    }

    #[test]
    fn unknown_applications_are_removed_and_loops_kept() {
        const MAGICK: &[u8] = b"\x21\xff\x0bImageMagick\x07gamma=1\0";
        const BUFFERING: &[u8] = b"\x21\xff\x0bNETSCAPE2.0\x05\x02\x00\x10\x00\x00\0";
        let source = animation(Some(Repeat::Infinite));
        let xmp = xmp_extension(PACKET);
        assert_eq!(without_unknown_applications(&source), None);

        let bytes = with_blocks(&source, &[MAGICK, &xmp, MAGICK]);
        assert!(matches!(Gif::parse(&bytes), Err(Error::Auxiliary(_))));
        let (cleaned, dropped) = without_unknown_applications(&bytes).expect("cleaned");
        assert_eq!(dropped, 2);
        assert_eq!(cleaned, with_blocks(&source, &[&xmp]));
        let gif = Gif::parse(&cleaned).expect("parse");
        assert_eq!(gif.plays().expect("plays"), Plays::Forever);
        assert_eq!(gif.xmp().expect("xmp"), Some(PACKET));

        // An unusual loop extension changes playback, so it is never removed.
        let bytes = with_blocks(&source, &[BUFFERING, MAGICK]);
        let (cleaned, dropped) = without_unknown_applications(&bytes).expect("cleaned");
        assert_eq!(dropped, 1);
        assert!(matches!(Gif::parse(&cleaned), Err(Error::Auxiliary(_))));

        // Comments, data after the trailer and broken files are left alone.
        let comment = comment_extension(b"note");
        let bytes = [&with_blocks(&source, &[&comment, MAGICK])[..], b"tail"].concat();
        let (cleaned, _) = without_unknown_applications(&bytes).expect("cleaned");
        assert!(cleaned.ends_with(b"\x3btail"));
        assert_eq!(Gif::parse(&cleaned).and_then(Gif::comments).ok(), None);
        assert_eq!(
            without_unknown_applications(&bytes[..bytes.len() / 2]),
            None
        );
    }

    #[test]
    fn xmp_is_written_after_the_loop_extension() {
        let looped = animation(Some(Repeat::Infinite));
        let gif = Gif::parse(&looped).expect("parse");
        let written = gif.with_xmp(PACKET).expect("with XMP");
        let at = gif.header.len() + 19;
        assert_eq!(
            written,
            [&looped[..at], &xmp_extension(PACKET), &looped[at..]].concat()
        );
        let copy = Gif::parse(&written).expect("copy");
        assert_eq!(copy.plays().expect("plays"), Plays::Forever);
        assert!(gif.frames_equal(copy, 1 << 20).expect("compare"));

        let plain = animation(None);
        let gif = Gif::parse(&plain).expect("parse");
        let written = gif.with_xmp(PACKET).expect("with XMP");
        assert!(written[gif.header.len()..].starts_with(&xmp_extension(PACKET)));

        assert!(copy.with_xmp(PACKET).is_err(), "already has XMP");
        for bad in [&b""[..], b"a\0b", b"\xc3("] {
            assert!(gif.with_xmp(bad).is_err());
        }
        let mut old = plain.clone();
        old[..6].copy_from_slice(b"GIF87a");
        // GIF87a files have no extensions; this one is only parsed, so its
        // GIF89a blocks do not matter here.
        assert!(Gif::parse(&old).expect("parse").with_xmp(PACKET).is_err());
    }

    #[test]
    fn malformed_or_repeated_xmp_is_refused() {
        let source = animation(None);
        let xmp = xmp_extension(PACKET);
        let refused = |bytes: &[u8]| matches!(Gif::parse(bytes), Err(Error::Auxiliary(_)));
        assert!(refused(&with_blocks(&source, &[&xmp, &xmp])));
        // A changed magic trailer byte.
        let mut broken = xmp.clone();
        let at = broken.len() - 100;
        broken[at] ^= 1;
        assert!(Gif::parse(&with_blocks(&source, &[&broken])).is_err());
        // Not UTF-8, empty, and a sub-blocked (non-XMP) layout.
        assert!(refused(&with_blocks(&source, &[&xmp_extension(b"\xc3(")])));
        assert!(refused(&with_blocks(&source, &[&xmp_extension(b"")])));
        let mut sub_blocked = vec![0x21, 0xff];
        sub_blocked.extend_from_slice(XMP_ID);
        sub_blocked.extend_from_slice(&[3, b'a', b'b', b'c', 0]);
        assert!(refused(&with_blocks(&source, &[&sub_blocked])));
        // Between a graphic control extension and its image.
        let gif = Gif::parse(&source).expect("parse");
        let control = gif.header.len();
        assert_eq!(source[control..control + 2], [0x21, 0xf9]);
        let bytes = [&source[..control + 8], &xmp[..], &source[control + 8..]].concat();
        assert!(refused(&bytes));
    }

    /// An opaque photo-like RGBA image.
    fn photo(width: u16, height: u16) -> Samples {
        let image = crate::synthetic::photo_like(width, height);
        Samples {
            width: u32::from(width),
            height: u32::from(height),
            channels: 4,
            alpha: true,
            data: image
                .pixels
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [from8(p[0]), from8(p[1]), from8(p[2]), from8(255)])
                .collect(),
        }
    }

    /// The single-image `bytes` with the last `cut` bytes of its LZW stream
    /// removed and the blocks around it intact.
    fn with_short_stream(bytes: &[u8], cut: usize) -> Vec<u8> {
        let mut rest = Gif::parse(bytes).expect("parse").body;
        loop {
            let gif = Gif::parse(bytes).expect("parse");
            let Block::Image { code, .. } = gif.block(&mut rest).expect("block") else {
                continue;
            };
            let end = bytes.len() - rest.len();
            let mut out = bytes[..end - code.len() + 1].to_vec();
            let mut stream = Vec::new();
            subblocks(&mut &code[1..], |b| stream.extend_from_slice(b)).expect("stream");
            stream.truncate(stream.len() - cut);
            for block in stream.chunks(255) {
                out.push(block.len() as u8);
                out.extend_from_slice(block);
            }
            out.push(0);
            out.extend_from_slice(rest);
            return out;
        }
    }

    #[test]
    fn single_frame_finds_the_end_code_after_the_last_pixel() {
        // At 100x75, 256x192 and 500x375 the reader has every pixel before it
        // reaches the end code.
        for (width, height) in [
            (64, 48),
            (100, 75),
            (256, 192),
            (500, 375),
            (37, 29),
            (320, 240),
        ] {
            let bytes = Gif::encode_rgba(&photo(width, height)).expect("encode");
            let image = Gif::parse(&bytes)
                .and_then(|gif| gif.single_frame(64 << 20))
                .unwrap_or_else(|e| panic!("{width}x{height}: {e}"));
            assert_eq!(
                image.data.len(),
                usize::from(width) * usize::from(height) * 4
            );
            // Cutting one byte breaks the end code; more can cut pixels too.
            for cut in [1, 2, 3, 40] {
                let short = with_short_stream(&bytes, cut);
                let gif = Gif::parse(&short).expect("blocks are intact");
                assert!(
                    matches!(gif.single_frame(64 << 20), Err(Error::Decode(_))),
                    "{width}x{height} without the last {cut} bytes"
                );
            }
            // A file cut short anywhere is refused too.
            for len in [bytes.len() / 2, bytes.len() - 2, bytes.len() - 1] {
                assert!(Gif::parse(&bytes[..len]).is_err());
            }
        }
    }

    #[test]
    fn single_frame_refuses_more_pixels_than_the_frame_holds() {
        let mut bytes = Gif::encode_rgba(&photo(64, 48)).expect("encode");
        // Declare one row less in the screen and in the image descriptor.
        let start = Gif::parse(&bytes).expect("parse").header.len();
        let image = start + if bytes[start] == 0x21 { 8 } else { 0 };
        assert_eq!(bytes[image], 0x2c);
        for at in [8, image + 7] {
            assert_eq!(bytes[at], 48);
            bytes[at] = 47;
        }
        let gif = Gif::parse(&bytes).expect("parse");
        assert!(matches!(gif.single_frame(64 << 20), Err(Error::Decode(_))));
    }

    /// Every reader of an index stream refuses one that ends early, also
    /// when only its end code is missing, and one with too many pixels.
    #[test]
    fn damaged_index_streams_are_refused_and_never_hang() {
        let refused = |bytes: &[u8], what: &str| {
            let gif = Gif::parse(bytes).expect("blocks are intact");
            let decode = |r: Result<(), Error>| matches!(r, Err(Error::Decode(_)));
            assert!(
                decode(gif.optimize(64 << 20, false, None, || false).map(drop)),
                "optimize {what}"
            );
            assert!(
                decode(gif.frames_equal(gif, 64 << 20).map(drop)),
                "equal {what}"
            );
            assert!(decode(gif.canvases(64 << 20).map(drop)), "canvases {what}");
        };
        for (width, height) in [(64, 48), (100, 75), (256, 192), (37, 29)] {
            let bytes = Gif::encode_rgba(&photo(width, height)).expect("encode");
            let gif = Gif::parse(&bytes).expect("parse");
            assert!(gif.frames_equal(gif, 64 << 20).expect("intact"));
            for cut in [1, 2, 40] {
                refused(
                    &with_short_stream(&bytes, cut),
                    &format!("{width}x{height} without {cut} bytes"),
                );
            }
        }

        // 2-bit codes, 3 bits wide: clear (4), pixel 0, end (5).
        let tiny = |width: u8, stream: &[u8]| {
            let mut bytes = b"GIF89a".to_vec();
            bytes.extend_from_slice(&[width, 0, 1, 0, 0x81, 0, 0]);
            bytes.extend_from_slice(&PALETTE);
            bytes.extend_from_slice(&[0x2c, 0, 0, 0, 0, width, 0, 1, 0, 0, 2]);
            bytes.push(stream.len() as u8);
            bytes.extend_from_slice(stream);
            bytes.extend_from_slice(&[0, 0x3b]);
            bytes
        };
        let end_after_one = [0b0100_0100, 0b1];
        let whole = tiny(1, &end_after_one);
        let gif = Gif::parse(&whole).expect("parse");
        assert!(gif.frames_equal(gif, 64 << 20).expect("one pixel"));
        refused(&tiny(4, &end_after_one), "with an early end code");
        refused(&tiny(4, &[0b0010_1100]), "with only an end code");
        // Clear, pixel 0, pixel 0, end.
        refused(&tiny(1, &[0b0000_0100, 0b1010]), "with an extra pixel");
    }
}
