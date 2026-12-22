//! libwebp's animation encoder (`WebPAnimEncoder`) behind a safe API.
//!
//! This is the one place outside `svelpix-syscodec` that calls native code
//! directly (ADR 0017, `docs/adr/0017-system-codecs-unsafe-exception.md`).
//! The `webp` crate's wrapper holds every frame at once, cannot be
//! cancelled and ends the animation at timestamp 0, which libwebp rejects,
//! so the last frame gets an averaged duration.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_int};
use std::mem::MaybeUninit;
use std::ptr::NonNull;

use libwebp_sys::{
    WEBP_ENCODER_ABI_VERSION, WebPAnimEncoder, WebPAnimEncoderAdd, WebPAnimEncoderAssemble,
    WebPAnimEncoderDelete, WebPAnimEncoderGetError, WebPAnimEncoderNewInternal,
    WebPAnimEncoderOptions, WebPAnimEncoderOptionsInitInternal, WebPConfig, WebPData,
    WebPDataClear, WebPGetMuxABIVersion, WebPPicture, WebPPictureFree, WebPPictureImportRGBA,
    WebPPictureInitInternal, WebPValidateConfig,
};

use super::super::Error;

/// Owns one `WebPAnimEncoder` and deletes it on drop.
pub(super) struct Encoder {
    encoder: NonNull<WebPAnimEncoder>,
    config: WebPConfig,
    width: u32,
    height: u32,
    /// Start of the next frame, in milliseconds.
    timestamp: u64,
}

impl std::fmt::Debug for Encoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Encoder")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("timestamp", &self.timestamp)
            .finish_non_exhaustive()
    }
}

/// An imported picture, freed on drop.
struct Picture(WebPPicture);

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: the picture was initialized by `WebPPictureInitInternal`;
        // freeing an initialized picture without pixels is a no-op.
        unsafe { WebPPictureFree(&mut self.0) }
    }
}

impl Encoder {
    /// `loop_count` is the WebP value: 0 plays forever, otherwise the number
    /// of plays. Every frame is lossless, or lossy at `quality` with exact
    /// (lossless) alpha.
    pub(super) fn new(
        width: u32,
        height: u32,
        loop_count: u16,
        lossless: bool,
        quality: u8,
    ) -> Result<Self, Error> {
        if !(1..=16383).contains(&width) || !(1..=16383).contains(&height) {
            return Err(Error::Unsupported("libwebp dimension limit"));
        }
        let mut config =
            WebPConfig::new().map_err(|()| Error::Encode("WebP configuration".into()))?;
        config.lossless = c_int::from(lossless);
        config.exact = 1;
        config.alpha_quality = 100;
        if lossless {
            // Quality sets the lossless effort; 100 is far slower per frame
            // for little gain.
            config.quality = 75.;
            config.method = 4;
        } else {
            config.quality = f32::from(quality.min(100));
            // Method 6 and mixed lossy/lossless frames shrank a 239-frame
            // test GIF by about 15% but made each encode some 50 times
            // slower, and the quality search encodes every frame per step.
            config.method = 4;
            config.use_sharp_yuv = 1;
        }
        // SAFETY: `config` is a fully initialized value that libwebp only reads.
        if unsafe { WebPValidateConfig(&config) } == 0 {
            return Err(Error::Encode("invalid WebP configuration".into()));
        }
        let mut options = MaybeUninit::<WebPAnimEncoderOptions>::uninit();
        // SAFETY: the pointer is valid for writes of one options struct, which
        // the call fills completely when it returns non-zero.
        let options = unsafe {
            if WebPAnimEncoderOptionsInitInternal(options.as_mut_ptr(), WebPGetMuxABIVersion()) == 0
            {
                return Err(Error::Encode("WebP animation options".into()));
            }
            options.assume_init()
        };
        let mut options = options;
        options.anim_params.loop_count = c_int::from(loop_count);
        // Transparent black, as browsers show disposed areas.
        options.anim_params.bgcolor = 0;
        options.minimize_size = 0;
        options.allow_mixed = 0;
        options.verbose = 0;
        // SAFETY: the dimensions are within libwebp's limits and `options`
        // lives for the call; the encoder copies what it keeps.
        let encoder = unsafe {
            WebPAnimEncoderNewInternal(
                width as c_int,
                height as c_int,
                &options,
                WebPGetMuxABIVersion(),
            )
        };
        let encoder =
            NonNull::new(encoder).ok_or(Error::Resource("WebP animation encoder allocation"))?;
        Ok(Self {
            encoder,
            config,
            width,
            height,
            timestamp: 0,
        })
    }

    fn error(&self, context: &str) -> Error {
        // SAFETY: the encoder is live; the returned string is owned by it and
        // copied before any further call.
        let message = unsafe {
            let text = WebPAnimEncoderGetError(self.encoder.as_ptr());
            (!text.is_null()).then(|| CStr::from_ptr(text).to_string_lossy().into_owned())
        };
        Error::Encode(match message {
            Some(message) if !message.is_empty() => format!("{context}: {message}"),
            _ => context.to_string(),
        })
    }

    /// Add a full RGBA canvas shown for `duration` milliseconds.
    pub(super) fn add(&mut self, rgba: &[u8], duration: u32) -> Result<(), Error> {
        let stride = self.width as usize * 4;
        if rgba.len() != stride * self.height as usize {
            return Err(Error::Invalid("animation frame"));
        }
        let start = c_int::try_from(self.timestamp)
            .map_err(|_| Error::Unsupported("animation longer than libwebp allows"))?;
        let mut picture = MaybeUninit::<WebPPicture>::uninit();
        // SAFETY: the pointer is valid for one picture, which the call
        // initializes completely when it returns non-zero.
        let mut picture = Picture(unsafe {
            if WebPPictureInitInternal(picture.as_mut_ptr(), WEBP_ENCODER_ABI_VERSION as c_int) == 0
            {
                return Err(Error::Encode("WebP picture".into()));
            }
            picture.assume_init()
        });
        picture.0.use_argb = 1;
        picture.0.width = self.width as c_int;
        picture.0.height = self.height as c_int;
        // SAFETY: `rgba` holds `height` rows of `stride` bytes (checked
        // above) and outlives the call, which copies it into the picture.
        if unsafe { WebPPictureImportRGBA(&mut picture.0, rgba.as_ptr(), stride as c_int) } == 0 {
            return Err(Error::Resource("WebP picture allocation"));
        }
        // SAFETY: the encoder and picture are live, the picture matches the
        // canvas size, and libwebp copies the frame before returning.
        let added = unsafe {
            WebPAnimEncoderAdd(self.encoder.as_ptr(), &mut picture.0, start, &self.config)
        };
        if added == 0 {
            return Err(self.error("WebP animation frame"));
        }
        self.timestamp += u64::from(duration);
        Ok(())
    }

    /// End the animation after the last frame's duration and assemble it.
    pub(super) fn finish(self) -> Result<Vec<u8>, Error> {
        let end = c_int::try_from(self.timestamp)
            .map_err(|_| Error::Unsupported("animation longer than libwebp allows"))?;
        // SAFETY: the encoder is live; a null frame marks the end time.
        let ended = unsafe {
            WebPAnimEncoderAdd(
                self.encoder.as_ptr(),
                std::ptr::null_mut(),
                end,
                std::ptr::null(),
            )
        };
        if ended == 0 {
            return Err(self.error("WebP animation end"));
        }
        let mut data = WebPData::default();
        // SAFETY: the encoder is live and `data` is a valid, empty output.
        if unsafe { WebPAnimEncoderAssemble(self.encoder.as_ptr(), &mut data) } == 0 {
            return Err(self.error("WebP animation assembly"));
        }
        let bytes = if data.bytes.is_null() {
            Vec::new()
        } else {
            // SAFETY: on success libwebp returns `size` readable bytes it
            // allocated; they are copied before being freed below.
            unsafe { std::slice::from_raw_parts(data.bytes, data.size) }.to_vec()
        };
        // SAFETY: `data` came from libwebp's allocator and is freed once.
        unsafe { WebPDataClear(&mut data) };
        if bytes.is_empty() {
            return Err(Error::Encode("empty WebP animation".into()));
        }
        Ok(bytes)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: the encoder was created by `WebPAnimEncoderNewInternal`
        // and is deleted exactly once, here.
        unsafe { WebPAnimEncoderDelete(self.encoder.as_ptr()) }
    }
}
