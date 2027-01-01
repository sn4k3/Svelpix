//! HEIC through Apple's ImageIO and CoreGraphics (ADR 0017).
//!
//! Pixels are drawn in the image's own colour space, so decoding applies no
//! colour conversion, matching the other backends. ImageIO chooses the
//! encoded colour signalling itself.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_void};
use std::ptr::null;
use std::sync::OnceLock;

use crate::{Colour, Error, RgbImage, buffer, dimensions};

type CFTypeRef = *const c_void;
type CFIndex = isize;

#[repr(C)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

const UTF8: u32 = 0x0800_0100;
const NUMBER_FLOAT64: CFIndex = 6;
const COLOR_SPACE_MODEL_RGB: i32 = 1;
const ALPHA_NONE: u32 = 0;
const ALPHA_NONE_SKIP_LAST: u32 = 5;
const RENDERING_INTENT_DEFAULT: i32 = 0;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRelease(value: CFTypeRef);
    fn CFEqual(a: CFTypeRef, b: CFTypeRef) -> u8;
    fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: CFIndex) -> CFTypeRef;
    fn CFDataCreateMutable(allocator: CFTypeRef, capacity: CFIndex) -> CFTypeRef;
    fn CFDataGetLength(data: CFTypeRef) -> CFIndex;
    fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
    fn CFStringCreateWithCString(
        allocator: CFTypeRef,
        text: *const c_char,
        encoding: u32,
    ) -> CFTypeRef;
    fn CFNumberCreate(allocator: CFTypeRef, kind: CFIndex, value: *const c_void) -> CFTypeRef;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        count: CFIndex,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFTypeRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: CFTypeRef;
    fn CGImageGetWidth(image: CFTypeRef) -> usize;
    fn CGImageGetHeight(image: CFTypeRef) -> usize;
    fn CGImageGetColorSpace(image: CFTypeRef) -> CFTypeRef;
    fn CGColorSpaceGetModel(space: CFTypeRef) -> i32;
    fn CGColorSpaceCreateWithName(name: CFTypeRef) -> CFTypeRef;
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: CFTypeRef,
        bitmap_info: u32,
    ) -> CFTypeRef;
    fn CGContextDrawImage(context: CFTypeRef, rect: CGRect, image: CFTypeRef);
    fn CGDataProviderCreateWithCFData(data: CFTypeRef) -> CFTypeRef;
    fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: CFTypeRef,
        bitmap_info: u32,
        provider: CFTypeRef,
        decode: *const f64,
        interpolate: bool,
        intent: i32,
    ) -> CFTypeRef;
}

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageDestinationLossyCompressionQuality: CFTypeRef;
    fn CGImageSourceCreateWithData(data: CFTypeRef, options: CFTypeRef) -> CFTypeRef;
    fn CGImageSourceGetType(source: CFTypeRef) -> CFTypeRef;
    fn CGImageSourceGetCount(source: CFTypeRef) -> usize;
    fn CGImageSourceCreateImageAtIndex(
        source: CFTypeRef,
        index: usize,
        options: CFTypeRef,
    ) -> CFTypeRef;
    fn CGImageDestinationCreateWithData(
        data: CFTypeRef,
        kind: CFTypeRef,
        count: usize,
        options: CFTypeRef,
    ) -> CFTypeRef;
    fn CGImageDestinationAddImage(destination: CFTypeRef, image: CFTypeRef, properties: CFTypeRef);
    fn CGImageDestinationFinalize(destination: CFTypeRef) -> bool;
}

/// A Core Foundation object owned under the Create rule, released on drop.
struct Owned(CFTypeRef);

impl Owned {
    fn new(value: CFTypeRef, what: &str) -> Result<Self, Error> {
        if value.is_null() {
            Err(Error::Codec(format!("ImageIO could not create {what}")))
        } else {
            Ok(Self(value))
        }
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: The value is non-null, came from a Create or Copy function, and is
        // released exactly once.
        unsafe { CFRelease(self.0) };
    }
}

fn heic_type() -> Result<Owned, Error> {
    // SAFETY: A NUL-terminated UTF-8 literal and the default allocator.
    Owned::new(
        unsafe { CFStringCreateWithCString(null(), c"public.heic".as_ptr(), UTF8) },
        "the HEIC type",
    )
}

pub(super) fn decode(
    data: &[u8],
    max_pixels: u64,
    _cancelled: &dyn Fn() -> bool,
) -> Result<RgbImage, Error> {
    let length = CFIndex::try_from(data.len())
        .map_err(|_| Error::Codec("HEIC stream is too large".into()))?;
    // SAFETY: CFDataCreate copies `length` bytes from the live slice.
    let bytes = Owned::new(
        unsafe { CFDataCreate(null(), data.as_ptr(), length) },
        "data",
    )?;
    // SAFETY: `bytes` is a valid CFData; no options.
    let source = Owned::new(
        unsafe { CGImageSourceCreateWithData(bytes.0, null()) },
        "an image source",
    )?;
    let kind = heic_type()?;
    // SAFETY: The source is valid. CGImageSourceGetType follows the Get rule and may
    // return null, which CFEqual must not receive.
    let is_heic = unsafe {
        let actual = CGImageSourceGetType(source.0);
        !actual.is_null() && CFEqual(actual, kind.0) != 0 && CGImageSourceGetCount(source.0) > 0
    };
    if !is_heic {
        return Err(Error::Codec("ImageIO input is not a HEIC image".into()));
    }
    // SAFETY: The source is valid and has at least one image.
    let image = Owned::new(
        unsafe { CGImageSourceCreateImageAtIndex(source.0, 0, null()) },
        "an image",
    )?;
    // SAFETY: The image is valid; the colour space follows the Get rule and lives
    // as long as the image.
    let (width, height, space) = unsafe {
        (
            CGImageGetWidth(image.0),
            CGImageGetHeight(image.0),
            CGImageGetColorSpace(image.0),
        )
    };
    let width = u32::try_from(width).map_err(|_| Error::Codec("Invalid HEIC width".into()))?;
    let height = u32::try_from(height).map_err(|_| Error::Codec("Invalid HEIC height".into()))?;
    // SAFETY: `space` is checked for null before use.
    if space.is_null() || unsafe { CGColorSpaceGetModel(space) } != COLOR_SPACE_MODEL_RGB {
        return Err(Error::Codec("ImageIO decoded a non-RGB HEIC".into()));
    }
    let (stride, length) = dimensions(width, height, 4, max_pixels)?;
    let mut rgbx = buffer(length)?;
    // SAFETY: `rgbx` holds `height` rows of `stride` bytes for an 8-bit RGBX context in
    // the image's own colour space, and outlives the context.
    let context = Owned::new(
        unsafe {
            CGBitmapContextCreate(
                rgbx.as_mut_ptr().cast(),
                width as usize,
                height as usize,
                8,
                stride as usize,
                space,
                ALPHA_NONE_SKIP_LAST,
            )
        },
        "a bitmap context",
    )?;
    let rect = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: f64::from(width),
            height: f64::from(height),
        },
    };
    // SAFETY: The context and image are valid and the rectangle matches the bitmap.
    unsafe { CGContextDrawImage(context.0, rect, image.0) };
    drop(context);
    let (_, rgb_length) = dimensions(width, height, 3, max_pixels)?;
    let mut pixels = buffer(rgb_length)?;
    for (out, pixel) in pixels
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(rgbx.as_chunks::<4>().0)
    {
        out.copy_from_slice(&pixel[..3]);
    }
    Ok(RgbImage {
        width,
        height,
        pixels,
    })
}

/// ImageIO chooses the colour signalling itself, so `_colour` is not used.
pub(super) fn encode(
    image: &RgbImage,
    quality: f32,
    _colour: Option<Colour>,
    _cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    let (stride, _) = dimensions(image.width, image.height, 3, u64::MAX)?;
    let length = CFIndex::try_from(image.pixels.len())
        .map_err(|_| Error::Codec("HEIC image is too large".into()))?;
    // SAFETY: CFDataCreate copies the live pixel buffer.
    let pixels = Owned::new(
        unsafe { CFDataCreate(null(), image.pixels.as_ptr(), length) },
        "pixel data",
    )?;
    // SAFETY: `pixels` is a valid CFData; the provider retains it.
    let provider = Owned::new(
        unsafe { CGDataProviderCreateWithCFData(pixels.0) },
        "a data provider",
    )?;
    // SAFETY: kCGColorSpaceSRGB is a valid colour space name.
    let space = Owned::new(
        unsafe { CGColorSpaceCreateWithName(kCGColorSpaceSRGB) },
        "sRGB",
    )?;
    // SAFETY: The provider holds `height` rows of `stride` bytes of 8-bit RGB, which
    // matches the declared layout.
    let picture = Owned::new(
        unsafe {
            CGImageCreate(
                image.width as usize,
                image.height as usize,
                8,
                24,
                stride as usize,
                space.0,
                ALPHA_NONE,
                provider.0,
                null(),
                false,
                RENDERING_INTENT_DEFAULT,
            )
        },
        "an image",
    )?;
    // SAFETY: The default allocator and no initial capacity limit.
    let out = Owned::new(unsafe { CFDataCreateMutable(null(), 0) }, "output data")?;
    let kind = heic_type()?;
    // SAFETY: Valid mutable data and type; one image, no options.
    let destination = Owned::new(
        unsafe { CGImageDestinationCreateWithData(out.0, kind.0, 1, null()) },
        "a HEIC destination (no HEVC encoder)",
    )?;
    let quality = f64::from(quality);
    // SAFETY: CFNumberCreate copies the live f64.
    let value = Owned::new(
        unsafe { CFNumberCreate(null(), NUMBER_FLOAT64, (&raw const quality).cast()) },
        "the quality",
    )?;
    // SAFETY: One key and value, both valid CF objects, with the CFType callbacks that
    // retain them for the dictionary's lifetime.
    let options = Owned::new(
        unsafe {
            let key = kCGImageDestinationLossyCompressionQuality;
            CFDictionaryCreate(
                null(),
                &key,
                &value.0,
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        },
        "encoder options",
    )?;
    // SAFETY: All objects are valid; the destination retains what it needs until
    // it is finalized.
    let finished = unsafe {
        CGImageDestinationAddImage(destination.0, picture.0, options.0);
        CGImageDestinationFinalize(destination.0)
    };
    if !finished {
        return Err(Error::Codec("ImageIO could not encode HEIC".into()));
    }
    drop(destination);
    // SAFETY: `out` is a valid CFData; the pointer is read before `out` drops.
    let bytes = unsafe {
        let size = usize::try_from(CFDataGetLength(out.0)).unwrap_or(0);
        let start = CFDataGetBytePtr(out.0);
        if start.is_null() || size == 0 {
            return Err(Error::Codec("ImageIO produced no HEIC data".into()));
        }
        std::slice::from_raw_parts(start, size).to_vec()
    };
    Ok(bytes)
}

pub(super) fn availability(_cancelled: &dyn Fn() -> bool) -> Result<(), Error> {
    static STATUS: OnceLock<Result<(), Error>> = OnceLock::new();
    STATUS
        .get_or_init(|| {
            crate::probe(
                "ImageIO could not encode and decode HEIC on this Mac",
                &|| false,
            )
        })
        .clone()
}
