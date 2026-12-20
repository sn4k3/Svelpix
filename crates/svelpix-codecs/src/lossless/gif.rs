//! GIF re-encodes each index stream with the GIF codec and copies its
//! surrounding blocks verbatim, including the screen and image descriptors.

use std::borrow::Cow;
use std::num::NonZeroU64;

use gif::streaming_decoder::FrameDecoder;
use gif::{DecodeOptions, Frame, MemoryLimit};

use super::Error;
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

    /// Recompress every index stream, keeping the other blocks. `strip`
    /// drops the comments; `comment` adds one before the trailer of a GIF89a.
    pub fn optimize(
        self,
        budget: u64,
        strip: bool,
        comment: Option<&str>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        let mut rest = self.body;
        let mut decoder = decoder(budget);
        let mut output = self.header.to_vec();
        loop {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            match self.block(&mut rest)? {
                Block::Extension(bytes) => output.extend_from_slice(bytes),
                Block::Comment(_) if strip => {}
                Block::Comment(bytes) => output.extend_from_slice(bytes),
                Block::Image {
                    prefix,
                    code,
                    width,
                    height,
                    entries,
                } => {
                    let mut frame = decode(&mut decoder, code, width, height, entries)?;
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
    /// Comments do not affect the display and are compared by [`Self::comments`].
    pub fn frames_equal(self, candidate: Self, budget: u64) -> Result<bool, Error> {
        if self.header != candidate.header {
            return Ok(false);
        }
        let mut source = self.body;
        let mut output = candidate.body;
        let mut decoder = decoder(budget);
        let next = |gif: Self, rest: &mut &'a [u8]| loop {
            match gif.block(rest) {
                Ok(Block::Comment(_)) => {}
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
                    let a = decode(&mut decoder, a, width, height, entries)?;
                    let b = decode(&mut decoder, b, width, height, entries)?;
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

fn decoder(budget: u64) -> FrameDecoder {
    let mut options = DecodeOptions::new();
    options.check_lzw_end_code(true);
    options.set_memory_limit(MemoryLimit::Bytes(
        NonZeroU64::new(budget).unwrap_or(NonZeroU64::MIN),
    ));
    FrameDecoder::new(options)
}

fn decode(
    decoder: &mut FrameDecoder,
    code: &[u8],
    width: u16,
    height: u16,
    entries: usize,
) -> Result<Frame<'static>, Error> {
    let (&minimum, mut rest) = code.split_first().ok_or(INVALID)?;
    let mut compressed = vec![minimum];
    subblocks(&mut rest, |block| compressed.extend_from_slice(block))?;
    // Keep interlaced rows in their physical order, just as the unchanged
    // descriptor instructs the renderer to read them.
    let mut frame = Frame {
        width,
        height,
        buffer: Cow::Owned(compressed),
        ..Frame::default()
    };
    decoder
        .decode_lzw_encoded_frame(&mut frame)
        .map_err(|error| Error::Decode(error.to_string()))?;
    if frame
        .buffer
        .iter()
        .any(|&index| usize::from(index) >= entries)
    {
        return Err(Error::Decode("GIF index outside palette".into()));
    }
    Ok(frame)
}
