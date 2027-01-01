#![allow(unsafe_code)]

use std::mem::ManuallyDrop;
use std::ptr::null;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

use windows::Win32::Foundation::{HGLOBAL, RPC_E_CHANGED_MODE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory2, GUID_ContainerFormatHeif, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat24bppRGB, GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, PROPBAG2};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::System::Variant::{
    VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_R4, VT_UI1,
};
use windows::core::w;

use crate::bounded::{bounded, encode_limit, remembered, stall_limit};
use crate::{Colour, Error, RgbImage, buffer, dimensions};

/// Rows read in one step. The decoder works through the picture as rows are
/// asked for, so every finished step counts as progress.
const STRIP_ROWS: u32 = 256;

/// Codec calls still blocked after their caller left, reading and writing together.
static ABANDONED: AtomicUsize = AtomicUsize::new(0);

impl From<windows::core::Error> for Error {
    fn from(error: windows::core::Error) -> Self {
        Self::Codec(format!("WIC: {error}"))
    }
}

struct Apartment(bool);

impl Apartment {
    fn enter() -> Result<Self, Error> {
        // SAFETY: Null reserved pointer. The guard balances only successful calls on this thread.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result == RPC_E_CHANGED_MODE {
            return Ok(Self(false));
        }
        result.ok()?;
        Ok(Self(true))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: The guard is local to the initializing thread and outlives the COM objects.
            unsafe { CoUninitialize() };
        }
    }
}

fn stream() -> Result<IStream, Error> {
    // SAFETY: A null HGLOBAL requests new storage. The stream frees it on final release.
    Ok(unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true) }?)
}

fn factory() -> Result<IWICImagingFactory, Error> {
    // SAFETY: Callers hold an apartment guard. The CLSID implements IWICImagingFactory.
    Ok(unsafe { CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER) }?)
}

/// Decode on a thread of its own: the HEVC decoder can wait forever when
/// memory runs out, and a blocked call cannot be stopped from outside.
pub(super) fn decode(
    data: &[u8],
    max_pixels: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<RgbImage, Error> {
    // The decoding thread may outlive this call, so it owns its input.
    let mut owned = buffer(data.len())?;
    owned.copy_from_slice(data);
    bounded(
        &ABANDONED,
        stall_limit(max_pixels),
        cancelled,
        move |progress| decode_here(&owned, max_pixels, progress),
    )
}

fn decode_here(
    data: &[u8],
    max_pixels: u64,
    progress: &dyn Fn() -> bool,
) -> Result<RgbImage, Error> {
    let _apartment = Apartment::enter()?;
    let size =
        u32::try_from(data.len()).map_err(|_| Error::Codec("HEIC stream is too large".into()))?;
    let stream = stream()?;
    let factory = factory()?;
    // SAFETY: All buffers and pointer outputs are live for the calls. Byte counts fit u32,
    // pixel allocation is checked against the caller's limit, and the stream outlives the decoder.
    unsafe {
        let mut written = 0;
        stream
            .Write(data.as_ptr().cast(), size, Some(&mut written))
            .ok()?;
        if written != size {
            return Err(Error::Codec("Incomplete HEIC input stream".into()));
        }
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let decoder =
            factory.CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand)?;
        if decoder.GetContainerFormat()? != GUID_ContainerFormatHeif {
            return Err(Error::Codec("WIC input is not a HEIF container".into()));
        }
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let (stride, length) = dimensions(width, height, 3, max_pixels)?;
        let mut pixels = buffer(length)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat24bppRGB,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let step = stride as usize * STRIP_ROWS as usize;
        let columns = i32::try_from(width).map_err(|_| Error::Codec("HEIC is too wide".into()))?;
        let mut top = 0;
        for strip in pixels.chunks_mut(step) {
            if !progress() {
                return Err(Error::Cancelled);
            }
            let rows = i32::try_from(strip.len() / stride as usize)
                .map_err(|_| Error::Codec("HEIC is too tall".into()))?;
            let area = WICRect {
                X: 0,
                Y: top,
                Width: columns,
                Height: rows,
            };
            converter.CopyPixels(&area, stride, strip)?;
            top += rows;
        }
        Ok(RgbImage {
            width,
            height,
            pixels,
        })
    }
}

fn quality_options(quality: f32) -> ([PROPBAG2; 2], [VARIANT; 2]) {
    let options = [
        PROPBAG2 {
            pstrName: windows::core::PWSTR(w!("ImageQuality").as_ptr().cast_mut()),
            ..Default::default()
        },
        PROPBAG2 {
            pstrName: windows::core::PWSTR(w!("HeifCompressionMethod").as_ptr().cast_mut()),
            ..Default::default()
        },
    ];
    let values = [
        VARIANT {
            Anonymous: VARIANT_0 {
                Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                    vt: VT_R4,
                    Anonymous: VARIANT_0_0_0 { fltVal: quality },
                    ..Default::default()
                }),
            },
        },
        VARIANT {
            Anonymous: VARIANT_0 {
                Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                    vt: VT_UI1,
                    Anonymous: VARIANT_0_0_0 { bVal: 2 },
                    ..Default::default()
                }),
            },
        },
    ];
    (options, values)
}

/// WIC chooses the colour signalling itself, so `_colour` is not used.
///
/// It runs on a thread of its own like `decode`: after the decoder has lost a
/// thread, the encoder can wait forever for its graphics device.
pub(super) fn encode(
    image: &RgbImage,
    quality: f32,
    _colour: Option<Colour>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    let (width, height) = (image.width, image.height);
    // The encoding thread may outlive this call, so it owns its input.
    let mut owned = buffer(image.pixels.len())?;
    owned.copy_from_slice(&image.pixels);
    bounded(
        &ABANDONED,
        encode_limit(u64::from(width) * u64::from(height)),
        cancelled,
        move |_| encode_here(owned, width, height, quality),
    )
}

/// `pixels` is RGB, `width` by `height`.
fn encode_here(
    mut pixels: Vec<u8>,
    width: u32,
    height: u32,
    quality: f32,
) -> Result<Vec<u8>, Error> {
    let _apartment = Apartment::enter()?;
    let stream = stream()?;
    let factory = factory()?;
    // SAFETY: COM is initialized. Options and pixel buffers outlive the calls, and WIC's
    // negotiated pixel format and all byte counts are checked before writing or reading.
    unsafe {
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatHeif, null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or_else(|| Error::Codec("WIC did not create an HEIC frame".into()))?;
        let options = options
            .ok_or_else(|| Error::Codec("WIC did not provide HEIC encoder options".into()))?;
        let (properties, values) = quality_options(quality);
        options.Write(2, properties.as_ptr(), values.as_ptr())?;
        frame.Initialize(&options)?;
        frame.SetSize(width, height)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        let channels = if format == GUID_WICPixelFormat24bppBGR {
            3
        } else if format == GUID_WICPixelFormat32bppBGR || format == GUID_WICPixelFormat32bppBGRA {
            4
        } else {
            return Err(Error::Codec(format!(
                "Unsupported WIC encoder pixel format {format:?}"
            )));
        };
        let (stride, length) = dimensions(width, height, channels, u64::MAX)?;
        // WIC wants blue first. Without an added channel, swap where the pixels are.
        for pixel in pixels.as_chunks_mut::<3>().0 {
            pixel.swap(0, 2);
        }
        let bgr = if channels == 3 {
            pixels
        } else {
            let mut bgra = buffer(length)?;
            for (src, dst) in pixels
                .as_chunks::<3>()
                .0
                .iter()
                .zip(bgra.as_chunks_mut::<4>().0)
            {
                *dst = [src[0], src[1], src[2], 255];
            }
            bgra
        };
        frame.WritePixels(height, stride, &bgr)?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut stats = STATSTG::default();
        stream.Stat(&mut stats, STATFLAG_NONAME)?;
        let size = u32::try_from(stats.cbSize)
            .map_err(|_| Error::Codec("Encoded HEIC is too large".into()))?;
        let mut bytes = buffer(size as usize)?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        stream
            .Read(bytes.as_mut_ptr().cast(), size, Some(&mut read))
            .ok()?;
        if read != size {
            return Err(Error::Codec("Incomplete HEIC output stream".into()));
        }
        Ok(bytes)
    }
}

pub(super) fn availability(cancelled: &dyn Fn() -> bool) -> Result<(), Error> {
    static STATUS: Mutex<Option<Result<(), Error>>> = Mutex::new(None);
    remembered(&STATUS, cancelled, || {
        crate::probe(
            "Windows HEIC requires Microsoft HEIF Image Extensions and an HEVC encoder from Microsoft HEVC Video Extensions",
            cancelled,
        )
    })
}
