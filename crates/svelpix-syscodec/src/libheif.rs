//! HEIC through the system `libheif`, loaded at run time (ADR 0017).
//!
//! Nothing is linked at build time and no codec ships with the application.
//! Distributions package libheif with separate HEVC plugins (libde265 to
//! decode, x265 to encode); the round-trip probe reports when one is missing.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use libloading::Library;

use crate::{Colour, Error, RgbImage, buffer, dimensions};

const LIBRARIES: [&str; 2] = ["libheif.so.1", "libheif.so"];

// libheif's enumerations (heif.h), stable since 1.0.
const COLORSPACE_RGB: c_int = 1;
const CHROMA_INTERLEAVED_RGB: c_int = 10;
const CHANNEL_INTERLEAVED: c_int = 10;
const COMPRESSION_HEVC: c_int = 1;

/// `struct heif_error`, returned by value.
#[repr(C)]
#[derive(Clone, Copy)]
struct HeifError {
    code: c_int,
    subcode: c_int,
    message: *const c_char,
}

/// `struct heif_color_profile_nclx`, version 1. libheif copies it.
#[repr(C)]
struct Nclx {
    version: u8,
    primaries: c_int,
    transfer: c_int,
    matrix: c_int,
    full_range: u8,
    chromaticities: [f32; 8],
}

/// `struct heif_writer`, version 1.
#[repr(C)]
struct Writer {
    version: c_int,
    write: unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_void) -> HeifError,
}

type Context = c_void;
type Handle = c_void;
type Image = c_void;
type Encoder = c_void;

/// The libheif entry points Svelpix uses, resolved once.
struct Api {
    _library: Library,
    context_alloc: unsafe extern "C" fn() -> *mut Context,
    context_free: unsafe extern "C" fn(*mut Context),
    read_from_memory:
        unsafe extern "C" fn(*mut Context, *const c_void, usize, *const c_void) -> HeifError,
    primary_handle: unsafe extern "C" fn(*mut Context, *mut *mut Handle) -> HeifError,
    // Declared const in heif.h; constness does not change the ABI.
    handle_release: unsafe extern "C" fn(*mut Handle),
    handle_width: unsafe extern "C" fn(*const Handle) -> c_int,
    handle_height: unsafe extern "C" fn(*const Handle) -> c_int,
    decode_image: unsafe extern "C" fn(
        *const Handle,
        *mut *mut Image,
        c_int,
        c_int,
        *const c_void,
    ) -> HeifError,
    image_release: unsafe extern "C" fn(*mut Image),
    image_width: unsafe extern "C" fn(*const Image, c_int) -> c_int,
    image_height: unsafe extern "C" fn(*const Image, c_int) -> c_int,
    plane_readonly: unsafe extern "C" fn(*const Image, c_int, *mut c_int) -> *const u8,
    plane: unsafe extern "C" fn(*mut Image, c_int, *mut c_int) -> *mut u8,
    image_create: unsafe extern "C" fn(c_int, c_int, c_int, c_int, *mut *mut Image) -> HeifError,
    add_plane: unsafe extern "C" fn(*mut Image, c_int, c_int, c_int, c_int) -> HeifError,
    set_nclx: unsafe extern "C" fn(*mut Image, *const Nclx) -> HeifError,
    encoder_for_format: unsafe extern "C" fn(*mut Context, c_int, *mut *mut Encoder) -> HeifError,
    encoder_release: unsafe extern "C" fn(*mut Encoder),
    set_quality: unsafe extern "C" fn(*mut Encoder, c_int) -> HeifError,
    encode_image: unsafe extern "C" fn(
        *mut Context,
        *const Image,
        *mut Encoder,
        *const c_void,
        *mut *mut Handle,
    ) -> HeifError,
    write: unsafe extern "C" fn(*mut Context, *const Writer, *mut c_void) -> HeifError,
}

// SAFETY: libheif's functions are thread-safe for distinct contexts and images,
// and every object created here stays on the calling thread.
unsafe impl Send for Api {}
// SAFETY: As above; the struct holds only the library handle and function pointers.
unsafe impl Sync for Api {}

impl Api {
    fn load() -> Result<Self, Error> {
        let mut last = String::new();
        for name in LIBRARIES {
            // SAFETY: Loading libheif runs only its own initializers, which have no
            // preconditions. The library is kept loaded while `Api` exists.
            match unsafe { Library::new(name) } {
                Ok(library) => return Self::resolve(library),
                Err(error) => last = error.to_string(),
            }
        }
        Err(Error::Codec(format!("libheif not found: {last}")))
    }

    fn resolve(library: Library) -> Result<Self, Error> {
        macro_rules! symbol {
            ($name:literal) => {
                // SAFETY: Each type matches the declaration in libheif's heif.h, and the
                // pointer is used only while `_library` keeps the library loaded.
                *unsafe { library.get(concat!($name, "\0").as_bytes()) }
                    .map_err(|error| Error::Codec(format!("libheif lacks {}: {error}", $name)))?
            };
        }
        // heif_init exists from libheif 1.13 and loads the plugins; earlier
        // releases load them on first use.
        // SAFETY: heif_init(NULL) takes no parameters and is reference counted;
        // the matching heif_deinit is never called, so plugins stay loaded.
        if let Ok(init) = unsafe {
            library.get::<unsafe extern "C" fn(*const c_void) -> HeifError>(b"heif_init\0")
        } {
            // SAFETY: See above.
            check(unsafe { init(null()) })?;
        }
        Ok(Self {
            context_alloc: symbol!("heif_context_alloc"),
            context_free: symbol!("heif_context_free"),
            read_from_memory: symbol!("heif_context_read_from_memory_without_copy"),
            primary_handle: symbol!("heif_context_get_primary_image_handle"),
            handle_release: symbol!("heif_image_handle_release"),
            handle_width: symbol!("heif_image_handle_get_width"),
            handle_height: symbol!("heif_image_handle_get_height"),
            decode_image: symbol!("heif_decode_image"),
            image_release: symbol!("heif_image_release"),
            image_width: symbol!("heif_image_get_width"),
            image_height: symbol!("heif_image_get_height"),
            plane_readonly: symbol!("heif_image_get_plane_readonly"),
            plane: symbol!("heif_image_get_plane"),
            image_create: symbol!("heif_image_create"),
            add_plane: symbol!("heif_image_add_plane"),
            set_nclx: symbol!("heif_image_set_nclx_color_profile"),
            encoder_for_format: symbol!("heif_context_get_encoder_for_format"),
            encoder_release: symbol!("heif_encoder_release"),
            set_quality: symbol!("heif_encoder_set_lossy_quality"),
            encode_image: symbol!("heif_context_encode_image"),
            write: symbol!("heif_context_write"),
            _library: library,
        })
    }
}

fn api() -> Result<&'static Api, Error> {
    static API: OnceLock<Result<Api, Error>> = OnceLock::new();
    API.get_or_init(Api::load).as_ref().map_err(Clone::clone)
}

fn check(error: HeifError) -> Result<(), Error> {
    if error.code == 0 {
        return Ok(());
    }
    let message = if error.message.is_null() {
        String::new()
    } else {
        // SAFETY: libheif returns a NUL-terminated message that lives at least as long
        // as the object that reported it, which outlives this copy.
        unsafe { CStr::from_ptr(error.message) }
            .to_string_lossy()
            .into_owned()
    };
    Err(Error::Codec(format!(
        "libheif error {}.{}: {message}",
        error.code, error.subcode
    )))
}

/// Owns one libheif object and releases it on drop.
struct Owned<T> {
    pointer: *mut T,
    release: unsafe extern "C" fn(*mut T),
}

impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        if !self.pointer.is_null() {
            // SAFETY: The pointer came from the matching libheif constructor and is
            // released exactly once, after every borrowed plane is gone.
            unsafe { (self.release)(self.pointer) };
        }
    }
}

fn context(api: &Api) -> Result<Owned<Context>, Error> {
    // SAFETY: heif_context_alloc has no preconditions.
    let pointer = unsafe { (api.context_alloc)() };
    if pointer.is_null() {
        return Err(Error::Codec("libheif could not allocate a context".into()));
    }
    Ok(Owned {
        pointer,
        release: api.context_free,
    })
}

pub(super) fn decode(
    data: &[u8],
    max_pixels: u64,
    _cancelled: &dyn Fn() -> bool,
) -> Result<RgbImage, Error> {
    let api = api()?;
    let context = context(api)?;
    let mut handle = null_mut();
    // SAFETY: `data` outlives the context, which is dropped before this function
    // returns; the handle output pointer is valid for the call.
    unsafe {
        check((api.read_from_memory)(
            context.pointer,
            data.as_ptr().cast(),
            data.len(),
            null(),
        ))?;
        check((api.primary_handle)(context.pointer, &mut handle))?;
    }
    let handle = Owned {
        pointer: handle,
        release: api.handle_release,
    };
    // SAFETY: The handle is valid until it is released at the end of this function.
    let (width, height) = unsafe {
        (
            (api.handle_width)(handle.pointer),
            (api.handle_height)(handle.pointer),
        )
    };
    let (width, height) = (
        u32::try_from(width).map_err(|_| Error::Codec("Invalid HEIC width".into()))?,
        u32::try_from(height).map_err(|_| Error::Codec("Invalid HEIC height".into()))?,
    );
    let (row, length) = dimensions(width, height, 3, max_pixels)?;
    let mut image = null_mut();
    // SAFETY: The handle is valid and the output pointer is live for the call. The
    // pixel count was checked against the caller's limit above.
    check(unsafe {
        (api.decode_image)(
            handle.pointer,
            &mut image,
            COLORSPACE_RGB,
            CHROMA_INTERLEAVED_RGB,
            null(),
        )
    })?;
    let image = Owned {
        pointer: image,
        release: api.image_release,
    };
    let mut stride = 0;
    // SAFETY: The image is valid; libheif returns the plane and its stride, or null.
    let (plane, plane_width, plane_height) = unsafe {
        (
            (api.plane_readonly)(image.pointer, CHANNEL_INTERLEAVED, &mut stride),
            (api.image_width)(image.pointer, CHANNEL_INTERLEAVED),
            (api.image_height)(image.pointer, CHANNEL_INTERLEAVED),
        )
    };
    let stride = usize::try_from(stride).unwrap_or(0);
    if plane.is_null()
        || i64::from(plane_width) != i64::from(width)
        || i64::from(plane_height) != i64::from(height)
        || stride < row as usize
    {
        return Err(Error::Codec(
            "libheif returned an unexpected RGB plane".into(),
        ));
    }
    let mut pixels = buffer(length)?;
    for (y, out) in pixels.chunks_exact_mut(row as usize).enumerate() {
        // SAFETY: The plane holds `height` rows of `stride` bytes, and each row has at
        // least `row` bytes of RGB samples. It stays valid until `image` drops.
        let line = unsafe { std::slice::from_raw_parts(plane.add(y * stride), row as usize) };
        out.copy_from_slice(line);
    }
    Ok(RgbImage {
        width,
        height,
        pixels,
    })
}

/// Appends libheif's output to the `Vec<u8>` behind `userdata`.
unsafe extern "C" fn collect(
    _: *mut c_void,
    data: *const c_void,
    size: usize,
    userdata: *mut c_void,
) -> HeifError {
    const OK: &CStr = c"Success";
    const NO_MEMORY: &CStr = c"Out of memory";
    // SAFETY: `userdata` is the `Vec<u8>` passed to heif_context_write, exclusively
    // borrowed for that call, and libheif passes `size` readable bytes at `data`.
    let (out, bytes) = unsafe {
        (
            &mut *userdata.cast::<Vec<u8>>(),
            std::slice::from_raw_parts(data.cast::<u8>(), size),
        )
    };
    if out.try_reserve(size).is_err() {
        return HeifError {
            code: 6,
            subcode: 0,
            message: NO_MEMORY.as_ptr(),
        };
    }
    out.extend_from_slice(bytes);
    HeifError {
        code: 0,
        subcode: 0,
        message: OK.as_ptr(),
    }
}

pub(super) fn encode(
    image: &RgbImage,
    quality: f32,
    colour: Option<Colour>,
    _cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    let api = api()?;
    let (row, _) = dimensions(image.width, image.height, 3, u64::MAX)?;
    let (width, height) = (
        c_int::try_from(image.width).map_err(|_| Error::Codec("HEIC is too wide".into()))?,
        c_int::try_from(image.height).map_err(|_| Error::Codec("HEIC is too tall".into()))?,
    );
    let context = context(api)?;
    let mut raw = null_mut();
    // SAFETY: The output pointer is live for the call.
    check(unsafe {
        (api.image_create)(
            width,
            height,
            COLORSPACE_RGB,
            CHROMA_INTERLEAVED_RGB,
            &mut raw,
        )
    })?;
    let picture = Owned {
        pointer: raw,
        release: api.image_release,
    };
    let mut stride = 0;
    // SAFETY: The image is valid; the new plane matches its size and chroma.
    let plane = unsafe {
        check((api.add_plane)(
            picture.pointer,
            CHANNEL_INTERLEAVED,
            width,
            height,
            8,
        ))?;
        (api.plane)(picture.pointer, CHANNEL_INTERLEAVED, &mut stride)
    };
    let stride = usize::try_from(stride).unwrap_or(0);
    if plane.is_null() || stride < row as usize {
        return Err(Error::Codec(
            "libheif returned an unexpected RGB plane".into(),
        ));
    }
    for (y, line) in image.pixels.chunks_exact(row as usize).enumerate() {
        // SAFETY: The plane holds `height` rows of `stride` writable bytes and stays
        // valid until `picture` drops; `line` has `row` <= `stride` bytes.
        unsafe { std::ptr::copy_nonoverlapping(line.as_ptr(), plane.add(y * stride), line.len()) };
    }
    if let Some(colour) = colour {
        let nclx = Nclx {
            version: 1,
            primaries: c_int::from(colour.primaries),
            transfer: c_int::from(colour.transfer),
            matrix: c_int::from(colour.matrix),
            full_range: u8::from(colour.full_range),
            chromaticities: [0.0; 8],
        };
        // SAFETY: libheif copies the profile; `nclx` is live for the call.
        check(unsafe { (api.set_nclx)(picture.pointer, &nclx) })?;
    }
    let mut encoder = null_mut();
    // SAFETY: The context is valid and the output pointer is live for the call.
    check(unsafe { (api.encoder_for_format)(context.pointer, COMPRESSION_HEVC, &mut encoder) })
        .map_err(|error| Error::Codec(format!("no HEVC encoder plugin (x265): {error}")))?;
    let encoder = Owned {
        pointer: encoder,
        release: api.encoder_release,
    };
    let quality = (quality * 100.0).round() as c_int;
    let mut out = Vec::new();
    let writer = Writer {
        version: 1,
        write: collect,
    };
    // SAFETY: All objects are valid; libheif keeps its own reference to the encoded
    // image, so a null handle output is allowed. `out` and `writer` outlive the write.
    unsafe {
        check((api.set_quality)(encoder.pointer, quality))?;
        check((api.encode_image)(
            context.pointer,
            picture.pointer,
            encoder.pointer,
            null(),
            null_mut(),
        ))?;
        check((api.write)(context.pointer, &writer, (&raw mut out).cast()))?;
    }
    Ok(out)
}

pub(super) fn availability(_cancelled: &dyn Fn() -> bool) -> Result<(), Error> {
    static STATUS: OnceLock<Result<(), Error>> = OnceLock::new();
    STATUS
        .get_or_init(|| {
            crate::probe(
                "HEIC on Linux requires libheif with its HEVC plugins (libde265 and x265), for example the libheif1, libheif-plugin-libde265 and libheif-plugin-x265 packages",
                &|| false,
            )
        })
        .clone()
}
