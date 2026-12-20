#![allow(unsafe_code)]

use std::mem::ManuallyDrop;
use std::ptr::null;
use std::sync::OnceLock;

use windows::Win32::Foundation::{HGLOBAL, RPC_E_CHANGED_MODE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory2, GUID_ContainerFormatHeif, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat24bppRGB, GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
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

use crate::{Error, RgbImage};

impl From<windows::core::Error> for Error {
    fn from(error: windows::core::Error) -> Self {
        Self(format!("WIC: {error}"))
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

fn dimensions(
    width: u32,
    height: u32,
    channels: u32,
    max_pixels: u64,
) -> Result<(u32, usize), Error> {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > max_pixels {
        return Err(Error("HEIC dimensions exceed the pixel limit".into()));
    }
    let stride = width.checked_mul(channels);
    stride
        .and_then(|stride| Some((stride, stride.checked_mul(height)? as usize)))
        .ok_or_else(|| Error("HEIC dimensions exceed WIC's buffer size".into()))
}

fn buffer(length: usize) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|error| Error(error.to_string()))?;
    bytes.resize(length, 0);
    Ok(bytes)
}

fn stream() -> Result<IStream, Error> {
    // SAFETY: A null HGLOBAL requests new storage. The stream frees it on final release.
    Ok(unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true) }?)
}

fn factory() -> Result<IWICImagingFactory, Error> {
    // SAFETY: Callers hold an apartment guard. The CLSID implements IWICImagingFactory.
    Ok(unsafe { CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER) }?)
}

pub(super) fn decode(data: &[u8], max_pixels: u64) -> Result<RgbImage, Error> {
    let _apartment = Apartment::enter()?;
    let size = u32::try_from(data.len()).map_err(|_| Error("HEIC stream is too large".into()))?;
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
            return Err(Error("Incomplete HEIC input stream".into()));
        }
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let decoder =
            factory.CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand)?;
        if decoder.GetContainerFormat()? != GUID_ContainerFormatHeif {
            return Err(Error("WIC input is not a HEIF container".into()));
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
        converter.CopyPixels(null(), stride, &mut pixels)?;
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

pub(super) fn encode(image: &RgbImage, quality: f32) -> Result<Vec<u8>, Error> {
    let (_, length) = dimensions(image.width, image.height, 3, u64::MAX)?;
    if image.pixels.len() != length || !(0.0..=1.0).contains(&quality) {
        return Err(Error("Invalid HEIC encode input".into()));
    }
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
        let frame = frame.ok_or_else(|| Error("WIC did not create an HEIC frame".into()))?;
        let options =
            options.ok_or_else(|| Error("WIC did not provide HEIC encoder options".into()))?;
        let (properties, values) = quality_options(quality);
        options.Write(2, properties.as_ptr(), values.as_ptr())?;
        frame.Initialize(&options)?;
        frame.SetSize(image.width, image.height)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        let channels = if format == GUID_WICPixelFormat24bppBGR {
            3
        } else if format == GUID_WICPixelFormat32bppBGR || format == GUID_WICPixelFormat32bppBGRA {
            4
        } else {
            return Err(Error(format!(
                "Unsupported WIC encoder pixel format {format:?}"
            )));
        };
        let (stride, length) = dimensions(image.width, image.height, channels, u64::MAX)?;
        let mut bgr = buffer(length)?;
        for (src, dst) in image
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .zip(bgr.chunks_exact_mut(channels as usize))
        {
            dst[..3].copy_from_slice(&[src[2], src[1], src[0]]);
            if channels == 4 {
                dst[3] = 255;
            }
        }
        frame.WritePixels(image.height, stride, &bgr)?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut stats = STATSTG::default();
        stream.Stat(&mut stats, STATFLAG_NONAME)?;
        let size =
            u32::try_from(stats.cbSize).map_err(|_| Error("Encoded HEIC is too large".into()))?;
        let mut bytes = buffer(size as usize)?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        stream
            .Read(bytes.as_mut_ptr().cast(), size, Some(&mut read))
            .ok()?;
        if read != size {
            return Err(Error("Incomplete HEIC output stream".into()));
        }
        Ok(bytes)
    }
}

pub(super) fn availability() -> Result<(), Error> {
    static STATUS: OnceLock<Result<(), Error>> = OnceLock::new();
    STATUS.get_or_init(|| {
        let image = RgbImage { width: 64, height: 64, pixels: vec![128; 64 * 64 * 3] };
        let result = encode(&image, 0.9).and_then(|data| decode(&data, 64 * 64));
        result.map(|_| ()).map_err(|error| Error(format!(
            "Windows HEIC requires Microsoft HEIF Image Extensions and an HEVC encoder from Microsoft HEVC Video Extensions: {error}"
        )))
    }).clone()
}

#[cfg(test)]
mod tests {
    #[test]
    fn wic_heic_encode_decode_probe() {
        if let Err(error) = super::availability() {
            assert!(
                std::env::var_os("SVELPIX_REQUIRE_HEIC").is_none(),
                "{error}"
            );
            eprintln!("HEIC fixture skipped: {error}");
        }
    }
}
