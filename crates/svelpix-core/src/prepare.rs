//! Source preparation: remove camera debug data (default), metadata or the
//! HDR gain map (opt-in) before the normal pipeline runs. The prepared bytes keep the original
//! codestream (identical pixels). They are inspected again with the same
//! strict rules, so a removal can never admit a layout the engine would
//! otherwise refuse.
use std::borrow::Cow;

use svelpix_container::exif;
use svelpix_container::gainmap;
use svelpix_container::jpeg::{JpegInventory, SegmentKind};
use svelpix_container::vivo;

use crate::inspect::Inspection;
use crate::policy::OptimizationPolicy;
use crate::reason::ReasonCode;

/// What [`prepare`] changed.
pub(crate) struct Prepared<'a> {
    pub data: Cow<'a, [u8]>,
    pub stripped: bool,
    pub debug_removed: bool,
    pub hdr_discarded: bool,
    pub credential_omitted: bool,
    pub removed_metadata: bool,
}

impl Prepared<'_> {
    pub fn changed(&self) -> bool {
        matches!(self.data, Cow::Owned(_))
    }
}

/// Apply `strip_metadata`/`discard_hdr` and the default camera debug data
/// removal (`keep_debug_data` opts out) to a source that `inspection`
/// admitted. Returns the source unchanged when none applies.
pub(crate) fn prepare<'a>(
    data: &'a [u8],
    inspection: &Inspection,
    policy: &OptimizationPolicy,
) -> Result<Prepared<'a>, (ReasonCode, String)> {
    prepare_jpeg(data, inspection, policy, false, false)
}

pub(crate) fn prepare_jpeg<'a>(
    data: &'a [u8],
    inspection: &Inspection,
    policy: &OptimizationPolicy,
    drop_stamp: bool,
    probe: bool,
) -> Result<Prepared<'a>, (ReasonCode, String)> {
    let discard = policy.discard_hdr && inspection.hdr_detected;
    let unchanged = || Prepared {
        data: Cow::Borrowed(data),
        stripped: false,
        debug_removed: false,
        hdr_discarded: false,
        credential_omitted: false,
        removed_metadata: false,
    };
    let requested = discard || policy.strip_metadata || !policy.keep_debug_data || drop_stamp;
    if !inspection.capability.optimize_same_format || !requested {
        return Ok(unchanged());
    }
    let motion = inspection.motion_detected;
    if discard && motion {
        return Err((
            ReasonCode::UnsupportedOperation,
            "discarding HDR from a Motion Photo is not supported".into(),
        ));
    }
    let inv =
        JpegInventory::parse(data).map_err(|e| (ReasonCode::InvalidContainer, e.to_string()))?;
    let has_debug = inv
        .segments
        .iter()
        .any(|s| s.kind == SegmentKind::VendorDebug);
    // Debug removal (the default) leaves files without debug data untouched.
    if !(discard || policy.strip_metadata || has_debug || drop_stamp) {
        return Ok(unchanged());
    }
    let ultra = if inspection.hdr_detected {
        match gainmap::parse(data, &inv) {
            Ok(ultra) => Some(ultra),
            // Another tool already removed the gain map and kept only its
            // metadata: the primary image is all the HDR the file has left.
            // Discarding HDR then just drops the stale metadata; nothing
            // that still exists is lost. Without discarding it stays a skip.
            Err(gainmap::GainMapError::Missing) if discard => None,
            Err(e) => {
                return Err((ReasonCode::UnsupportedHdrVariant, format!("gain map: {e}")));
            }
        }
    } else {
        None
    };
    let strip = policy.strip_metadata;
    let keep_hdr = ultra.is_some() && !discard;
    // The verified camera layout only parses with its own records in place.
    let camera = keep_hdr && ultra.as_ref().is_some_and(|u| u.camera_segments > 0);
    // Without a gain map nothing needs them: the debug data follows its own
    // setting, and removing metadata drops the settings and album together.
    let standalone = !inspection.hdr_detected && !motion && vivo::standalone(data, &inv).is_some();
    let drop_debug = (strip || !policy.keep_debug_data) && has_debug && !camera;
    if !(discard || strip || drop_debug || drop_stamp) {
        return Ok(unchanged());
    }
    let credential = ultra.as_ref().and_then(|u| u.credential.clone());
    let orientation = inspection
        .jpeg
        .as_ref()
        .and_then(|d| d.signals.orientation)
        .unwrap_or(1);
    let hdr_xmp = inv.segments.iter().any(|s| {
        s.kind == SegmentKind::Xmp && gainmap::is_structural_xmp(&data[s.payload.clone()])
    });

    enum Action {
        Keep,
        Drop,
        Orientation,
    }
    let mut exif_seen = false;
    let mut action = |kind: SegmentKind| {
        use SegmentKind as K;
        let keep = |b: bool| if b { Action::Keep } else { Action::Drop };
        match kind {
            K::Mpf | K::IsoGainMap => keep(!discard),
            // XMP carries the gain-map and Motion Photo directories.
            K::Xmp | K::ExtendedXmp if strip => keep(keep_hdr || motion),
            K::Xmp | K::ExtendedXmp => keep(!(discard && hdr_xmp)),
            K::UnknownApp | K::CameraSettings => keep(
                camera
                    || (!strip && standalone)
                    || (!strip && !discard && kind == K::CameraSettings),
            ),
            K::Exif if strip => {
                if std::mem::replace(&mut exif_seen, true) {
                    Action::Drop
                } else {
                    Action::Orientation
                }
            }
            K::Iptc | K::Comment | K::FlashPix | K::Jfxx => keep(!strip),
            // Part of the verified camera layout, or opaque debug data.
            K::VendorDebug => keep(!drop_debug),
            _ => Action::Keep,
        }
    };

    let prefix_end = inv.metadata_prefix_end();
    let stamp_prefix =
        ((probe && strip) || drop_stamp).then(crate::optimize::optimization_comment_prefix);
    let mut removed_metadata = standalone && strip;
    let mut out = vec![0xFF, 0xD8];
    let mut late_drops = Vec::new();
    for seg in inv
        .segments
        .iter()
        .filter(|s| s.kind.is_metadata() && s.range.end <= inv.eoi_end)
    {
        let own_stamp = seg.kind == SegmentKind::Comment
            && stamp_prefix
                .as_ref()
                .is_some_and(|prefix| data[seg.payload.clone()].starts_with(prefix.as_bytes()));
        let act = if credential.as_ref() == Some(&seg.range) || (drop_stamp && own_stamp) {
            Action::Drop
        } else {
            action(seg.kind)
        };
        if probe {
            removed_metadata |= match act {
                Action::Drop => !own_stamp,
                Action::Orientation => {
                    data[seg.payload.clone()] != exif::orientation_only(orientation)
                }
                Action::Keep => false,
            };
            continue;
        }
        let leading = seg.range.start < prefix_end;
        match act {
            Action::Keep if leading => out.extend_from_slice(&data[seg.range.clone()]),
            Action::Keep => {}
            Action::Drop if leading => {}
            Action::Drop => late_drops.push(seg.range.clone()),
            Action::Orientation if leading => {
                let body = exif::orientation_only(orientation);
                let len = u16::try_from(body.len() + 2).unwrap_or(u16::MAX);
                out.extend_from_slice(&[0xFF, 0xE1]);
                out.extend_from_slice(&len.to_be_bytes());
                out.extend_from_slice(&body);
            }
            // Inspection never admits a late EXIF segment.
            Action::Orientation => {
                return Err((
                    ReasonCode::UnsupportedMetadataLayout,
                    "EXIF after the image tables".into(),
                ));
            }
        }
    }
    if probe {
        return Ok(Prepared {
            removed_metadata,
            hdr_discarded: discard,
            ..unchanged()
        });
    }
    let mut pos = prefix_end;
    for r in &late_drops {
        out.extend_from_slice(&data[pos..r.start]);
        pos = r.end;
    }
    out.extend_from_slice(&data[pos..inv.eoi_end]);
    if !discard && !(standalone && strip) {
        out.extend_from_slice(&data[inv.trailing.clone()]);
    }
    if let Some(u) = ultra.as_ref().filter(|_| keep_hdr) {
        let integrity = |e: String| (ReasonCode::MetadataIntegrityFailed, e);
        let out_inv = JpegInventory::parse(&out).map_err(|e| integrity(e.to_string()))?;
        gainmap::reindex(&mut out, &out_inv, u.padding)
            .map_err(|e| integrity(format!("gain map: {e}")))?;
    }
    Ok(Prepared {
        stripped: strip,
        debug_removed: drop_debug,
        hdr_discarded: discard,
        credential_omitted: credential.is_some(),
        removed_metadata,
        data: Cow::Owned(out),
    })
}
