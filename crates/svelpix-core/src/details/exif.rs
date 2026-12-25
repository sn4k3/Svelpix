//! EXIF and TIFF tags as readable rows. Unlike `svelpix_container::exif`,
//! this reader is lenient: a damaged entry is left out.

use super::{MAX_ROWS, MAX_TEXT_BYTES, Row, Shot, Value, clean, clean_str, named, raw};

const MAX_ENTRIES: usize = 512;
const MAX_IFDS: usize = 16;
/// Values shown of a longer list.
const MAX_VALUES: usize = 16;

const EXIF_IFD: u16 = 0x8769;
const GPS_IFD: u16 = 0x8825;
const INTEROP_IFD: u16 = 0xA005;

/// Tags of one directory.
#[derive(Debug)]
pub struct Group {
    pub title: &'static str,
    pub rows: Vec<Row>,
}

#[derive(Clone, Copy)]
pub struct Tiff<'a> {
    data: &'a [u8],
    little: bool,
}

/// One directory entry with its value bytes.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    pub tag: u16,
    kind: u16,
    pub bytes: &'a [u8],
    little: bool,
}

fn type_size(kind: u16) -> Option<usize> {
    Some(match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => return None,
    })
}

impl<'a> Tiff<'a> {
    pub fn new(data: &'a [u8]) -> Option<(Self, usize)> {
        let little = match data.get(..4)? {
            b"II*\0" => true,
            b"MM\0*" => false,
            _ => return None,
        };
        let tiff = Self { data, little };
        Some((tiff, tiff.u32(4)? as usize))
    }

    fn u16(self, at: usize) -> Option<u16> {
        let read = if self.little {
            super::le16
        } else {
            super::be16
        };
        read(self.data, at)
    }

    fn u32(self, at: usize) -> Option<u32> {
        let read = if self.little {
            super::le32
        } else {
            super::be32
        };
        read(self.data, at)
    }

    /// The readable entries of the directory at `at` and the offset of the
    /// next directory.
    pub fn ifd(self, at: usize) -> Option<(Vec<Entry<'a>>, usize)> {
        let count = usize::from(self.u16(at)?);
        let table = at.checked_add(2)?;
        let entries = (0..count.min(MAX_ENTRIES))
            .filter_map(|i| {
                let at = table.checked_add(i * 12)?;
                let kind = self.u16(at + 2)?;
                let length = type_size(kind)?.checked_mul(self.u32(at + 4)? as usize)?;
                let start = if length <= 4 {
                    at + 8
                } else {
                    self.u32(at + 8)? as usize
                };
                Some(Entry {
                    tag: self.u16(at)?,
                    kind,
                    bytes: self.data.get(start..start.checked_add(length)?)?,
                    little: self.little,
                })
            })
            .collect();
        let next = table
            .checked_add(count * 12)
            .and_then(|at| self.u32(at))
            .unwrap_or(0);
        Some((entries, next as usize))
    }
}

impl Entry<'_> {
    /// Every number of the value; rationals as fractions.
    pub fn numbers(&self) -> impl ExactSizeIterator<Item = f64> {
        let size = type_size(self.kind).unwrap_or(1);
        self.bytes.chunks_exact(size).map(move |b| {
            let u16 = |at| {
                let read = if self.little {
                    super::le16
                } else {
                    super::be16
                };
                read(b, at).unwrap_or(0)
            };
            let u32 = |at| {
                let read = if self.little {
                    super::le32
                } else {
                    super::be32
                };
                read(b, at).unwrap_or(0)
            };
            match self.kind {
                3 => f64::from(u16(0)),
                8 => f64::from(u16(0).cast_signed()),
                4 | 13 => f64::from(u32(0)),
                9 => f64::from(u32(0).cast_signed()),
                5 => f64::from(u32(0)) / f64::from(u32(4)),
                10 => f64::from(u32(0).cast_signed()) / f64::from(u32(4).cast_signed()),
                11 => f64::from(f32::from_bits(u32(0))),
                12 => {
                    let (a, b) = (u64::from(u32(0)), u64::from(u32(4)));
                    f64::from_bits(if self.little {
                        b << 32 | a
                    } else {
                        a << 32 | b
                    })
                }
                6 => f64::from(b[0].cast_signed()),
                _ => f64::from(b[0]),
            }
        })
    }

    pub fn number(&self) -> Option<u32> {
        let n = self.numbers().next()?;
        (n >= 0. && n <= f64::from(u32::MAX)).then_some(n as u32)
    }
}

/// A number without needless decimals.
fn plain(value: f64) -> String {
    if !value.is_finite() {
        return "-".into();
    }
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes[..bytes.len().min(MAX_TEXT_BYTES)]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect();
    clean_str(&String::from_utf16_lossy(&units))
}

/// EXIF's own name for an enumerated value.
fn term(tag: u16, value: u32) -> Option<&'static str> {
    let list: &[(u32, &str)] = match tag {
        0x0103 => return compression(value),
        0x0112 => &[
            (1, "Horizontal (normal)"),
            (2, "Mirror horizontal"),
            (3, "Rotate 180"),
            (4, "Mirror vertical"),
            (5, "Mirror horizontal and rotate 270 CW"),
            (6, "Rotate 90 CW"),
            (7, "Mirror horizontal and rotate 90 CW"),
            (8, "Rotate 270 CW"),
        ],
        0x0128 | 0xA210 => &[(1, "None"), (2, "inch"), (3, "cm")],
        0x0213 => &[(1, "Centered"), (2, "Co-sited")],
        0x8822 => &[
            (1, "Manual"),
            (2, "Program AE"),
            (3, "Aperture priority"),
            (4, "Shutter priority"),
            (5, "Creative"),
            (6, "Action"),
            (7, "Portrait"),
            (8, "Landscape"),
        ],
        0x9207 => &[
            (1, "Average"),
            (2, "Center-weighted average"),
            (3, "Spot"),
            (4, "Multi-spot"),
            (5, "Multi-segment"),
            (6, "Partial"),
        ],
        0xA001 => &[(1, "sRGB"), (2, "Adobe RGB"), (0xFFFF, "Uncalibrated")],
        0xA402 => &[(0, "Auto"), (1, "Manual"), (2, "Auto bracket")],
        0xA403 => &[(0, "Auto"), (1, "Manual")],
        0xA406 => &[
            (0, "Standard"),
            (1, "Landscape"),
            (2, "Portrait"),
            (3, "Night"),
        ],
        _ => return None,
    };
    list.iter()
        .find(|(v, _)| *v == value)
        .map(|(_, name)| *name)
}

/// TIFF compression schemes.
pub fn compression(value: u32) -> Option<&'static str> {
    Some(match value {
        1 => "Uncompressed",
        2 => "CCITT 1D",
        3 => "CCITT Group 3",
        4 => "CCITT Group 4",
        5 => "LZW",
        6 => "JPEG (old-style)",
        7 => "JPEG",
        8 | 32946 => "Deflate",
        32773 => "PackBits",
        34712 => "JPEG 2000",
        34892 => "Lossy JPEG",
        34925 => "LZMA",
        50000 => "Zstandard",
        50001 => "WebP",
        50002 | 52546 => "JPEG XL",
        _ => return None,
    })
}

fn value(entry: &Entry<'_>) -> Value {
    let text = |bytes| raw(clean(bytes));
    match (entry.tag, entry.kind) {
        (0x927C, _) => return Value::Bytes(entry.bytes.len() as u64),
        // UserComment starts with an 8-byte character code.
        (0x9286, _) if entry.bytes.len() >= 8 => {
            let (code, body) = entry.bytes.split_at(8);
            return if code.starts_with(b"UNICODE") && entry.little {
                raw(utf16(body))
            } else {
                text(body)
            };
        }
        (0x9000 | 0xA000 | 0x0002, 7) => return text(entry.bytes),
        (0x9C9B..=0x9C9F, _) => return raw(utf16(entry.bytes)),
        (_, 2) => return text(entry.bytes),
        (_, 1 | 7) if entry.bytes.len() > MAX_VALUES => {
            return Value::Bytes(entry.bytes.len() as u64);
        }
        _ => {}
    }
    let count = entry.numbers().len();
    let first = entry.numbers().next().unwrap_or(0.);
    let single = match entry.tag {
        0x829A if first > 0. && first < 0.3 => Some(format!("1/{} s", plain((1. / first).round()))),
        0x829A => Some(format!("{} s", plain(first))),
        0x829D => Some(format!("f/{}", plain(first))),
        0x920A | 0xA405 => Some(format!("{} mm", plain(first))),
        0x9204 => Some(format!("{first:+.2} EV")),
        0x9206 => Some(format!("{} m", plain(first))),
        0x9209 => Some(format!(
            "{first} ({})",
            if entry.number().is_some_and(|n| n & 1 == 1) {
                "Fired"
            } else {
                "Did not fire"
            }
        )),
        _ => entry
            .number()
            .filter(|_| count == 1)
            .and_then(|n| Some(format!("{n} ({})", term(entry.tag, n)?))),
    };
    if let Some(single) = single {
        return raw(single);
    }
    let mut list = entry
        .numbers()
        .take(MAX_VALUES)
        .map(plain)
        .collect::<Vec<_>>()
        .join(", ");
    if count > MAX_VALUES {
        list.push_str(&format!(", … ({count})"));
    }
    raw(list)
}

fn tag_name(tag: u16) -> Option<&'static str> {
    Some(match tag {
        0x00FE => "NewSubfileType",
        0x0100 => "ImageWidth",
        0x0101 => "ImageLength",
        0x0102 => "BitsPerSample",
        0x0103 => "Compression",
        0x0106 => "PhotometricInterpretation",
        0x010E => "ImageDescription",
        0x010F => "Make",
        0x0110 => "Model",
        0x0111 => "StripOffsets",
        0x0112 => "Orientation",
        0x0115 => "SamplesPerPixel",
        0x0116 => "RowsPerStrip",
        0x0117 => "StripByteCounts",
        0x011A => "XResolution",
        0x011B => "YResolution",
        0x011C => "PlanarConfiguration",
        0x0128 => "ResolutionUnit",
        0x0129 => "PageNumber",
        0x012D => "TransferFunction",
        0x0131 => "Software",
        0x0132 => "DateTime",
        0x013B => "Artist",
        0x013C => "HostComputer",
        0x013D => "Predictor",
        0x013E => "WhitePoint",
        0x013F => "PrimaryChromaticities",
        0x0140 => "ColorMap",
        0x0142 => "TileWidth",
        0x0143 => "TileLength",
        0x0144 => "TileOffsets",
        0x0145 => "TileByteCounts",
        0x014A => "SubIFDs",
        0x0152 => "ExtraSamples",
        0x0153 => "SampleFormat",
        0x0201 => "JPEGInterchangeFormat",
        0x0202 => "JPEGInterchangeFormatLength",
        0x0211 => "YCbCrCoefficients",
        0x0212 => "YCbCrSubSampling",
        0x0213 => "YCbCrPositioning",
        0x0214 => "ReferenceBlackWhite",
        0x02BC => "XMP",
        0x4746 => "Rating",
        0x8298 => "Copyright",
        0x829A => "ExposureTime",
        0x829D => "FNumber",
        0x83BB => "IPTC",
        0x8649 => "PhotoshopSettings",
        0x8769 => "ExifIFD",
        0x8773 => "ICCProfile",
        0x8822 => "ExposureProgram",
        0x8825 => "GPSInfoIFD",
        0x8827 => "PhotographicSensitivity (ISO)",
        0x8830 => "SensitivityType",
        0x8832 => "RecommendedExposureIndex",
        0x9000 => "ExifVersion",
        0x9003 => "DateTimeOriginal",
        0x9004 => "DateTimeDigitized",
        0x9010 => "OffsetTime",
        0x9011 => "OffsetTimeOriginal",
        0x9012 => "OffsetTimeDigitized",
        0x9101 => "ComponentsConfiguration",
        0x9102 => "CompressedBitsPerPixel",
        0x9201 => "ShutterSpeedValue",
        0x9202 => "ApertureValue",
        0x9203 => "BrightnessValue",
        0x9204 => "ExposureBiasValue",
        0x9205 => "MaxApertureValue",
        0x9206 => "SubjectDistance",
        0x9207 => "MeteringMode",
        0x9208 => "LightSource",
        0x9209 => "Flash",
        0x920A => "FocalLength",
        0x9214 => "SubjectArea",
        0x927C => "MakerNote",
        0x9286 => "UserComment",
        0x9290 => "SubSecTime",
        0x9291 => "SubSecTimeOriginal",
        0x9292 => "SubSecTimeDigitized",
        0x9C9B => "XPTitle",
        0x9C9C => "XPComment",
        0x9C9D => "XPAuthor",
        0x9C9E => "XPKeywords",
        0x9C9F => "XPSubject",
        0xA000 => "FlashpixVersion",
        0xA001 => "ColorSpace",
        0xA002 => "PixelXDimension",
        0xA003 => "PixelYDimension",
        0xA005 => "InteroperabilityIFD",
        0xA20E => "FocalPlaneXResolution",
        0xA20F => "FocalPlaneYResolution",
        0xA210 => "FocalPlaneResolutionUnit",
        0xA215 => "ExposureIndex",
        0xA217 => "SensingMethod",
        0xA300 => "FileSource",
        0xA301 => "SceneType",
        0xA302 => "CFAPattern",
        0xA401 => "CustomRendered",
        0xA402 => "ExposureMode",
        0xA403 => "WhiteBalance",
        0xA404 => "DigitalZoomRatio",
        0xA405 => "FocalLengthIn35mmFilm",
        0xA406 => "SceneCaptureType",
        0xA407 => "GainControl",
        0xA408 => "Contrast",
        0xA409 => "Saturation",
        0xA40A => "Sharpness",
        0xA40C => "SubjectDistanceRange",
        0xA420 => "ImageUniqueID",
        0xA430 => "CameraOwnerName",
        0xA431 => "BodySerialNumber",
        0xA432 => "LensSpecification",
        0xA433 => "LensMake",
        0xA434 => "LensModel",
        0xA435 => "LensSerialNumber",
        0xA460 => "CompositeImage",
        0xA500 => "Gamma",
        0xC4A5 => "PrintImageMatching",
        0xC612 => "DNGVersion",
        0xC614 => "UniqueCameraModel",
        _ => return None,
    })
}

fn gps_name(tag: u16) -> Option<&'static str> {
    const NAMES: [&str; 32] = [
        "GPSVersionID",
        "GPSLatitudeRef",
        "GPSLatitude",
        "GPSLongitudeRef",
        "GPSLongitude",
        "GPSAltitudeRef",
        "GPSAltitude",
        "GPSTimeStamp",
        "GPSSatellites",
        "GPSStatus",
        "GPSMeasureMode",
        "GPSDOP",
        "GPSSpeedRef",
        "GPSSpeed",
        "GPSTrackRef",
        "GPSTrack",
        "GPSImgDirectionRef",
        "GPSImgDirection",
        "GPSMapDatum",
        "GPSDestLatitudeRef",
        "GPSDestLatitude",
        "GPSDestLongitudeRef",
        "GPSDestLongitude",
        "GPSDestBearingRef",
        "GPSDestBearing",
        "GPSDestDistanceRef",
        "GPSDestDistance",
        "GPSProcessingMethod",
        "GPSAreaInformation",
        "GPSDateStamp",
        "GPSDifferential",
        "GPSHPositioningError",
    ];
    NAMES.get(usize::from(tag)).copied()
}

fn label(name: Option<&'static str>, tag: u16) -> String {
    name.map_or_else(|| format!("0x{tag:04X}"), str::to_owned)
}

fn rows(entries: &[Entry<'_>]) -> Vec<Row> {
    entries
        .iter()
        .filter(|e| !matches!(e.tag, EXIF_IFD | GPS_IFD | INTEROP_IFD))
        .map(|e| named(label(tag_name(e.tag), e.tag), value(e)))
        .collect()
}

fn gps(entries: &[Entry<'_>]) -> Vec<Row> {
    let find = |tag| entries.iter().find(|e| e.tag == tag);
    let degrees = |tag, negative: u8| {
        let parts: Vec<_> = find(tag)?.numbers().take(4).collect();
        let [d, m, s] = parts[..] else { return None };
        let value = d + m / 60. + s / 3600.;
        let south = find(tag - 1).is_some_and(|r| r.bytes.first() == Some(&negative));
        value
            .is_finite()
            .then_some(if south { -value } else { value })
    };
    let mut out = Vec::new();
    if let (Some(latitude), Some(longitude)) = (degrees(2, b'S'), degrees(4, b'W'))
        && latitude.abs() <= 90.
        && longitude.abs() <= 180.
    {
        out.push(super::row(
            "inspect-location",
            Value::Location {
                latitude,
                longitude,
            },
        ));
    }
    out.extend(entries.iter().map(|e| {
        let numbers: Vec<_> = e.numbers().take(4).collect();
        let shown = match (e.tag, &numbers[..]) {
            (2 | 4 | 20 | 22, [d, m, s]) => {
                raw(format!("{}° {}′ {}″", plain(*d), plain(*m), plain(*s)))
            }
            (7, [h, m, s]) => raw(format!("{h:02}:{m:02}:{s:02} UTC")),
            (6 | 31, [meters]) => raw(format!("{} m", plain(*meters))),
            // Text with an 8-byte character code.
            (27 | 28, _) if e.bytes.len() >= 8 => raw(clean(&e.bytes[8..])),
            _ => value(e),
        };
        named(label(gps_name(e.tag), e.tag), shown)
    }));
    out
}

/// The tags of a TIFF structure, one group per kind of directory.
/// When the photo was taken (`DateTimeOriginal`, then `DateTimeDigitized`):
/// year, month, day, hour, minute and second. `DateTime` is left out, because
/// it is the time of the last edit. Cameras without a set clock write zeros or
/// spaces, which give `None`.
pub fn taken(data: &[u8]) -> Option<[u16; 6]> {
    let (tiff, first) = Tiff::new(data)?;
    let (main, _) = tiff.ifd(first)?;
    let at = main.iter().find(|e| e.tag == EXIF_IFD)?.number()?;
    let (camera, _) = tiff.ifd(at as usize)?;
    [0x9003, 0x9004].into_iter().find_map(|tag| {
        let text = camera.iter().find(|e| e.tag == tag)?.bytes.get(..19)?;
        let mut out = [0u16; 6];
        // `YYYY:MM:DD HH:MM:SS`; some writers use other separators.
        for (value, range) in out
            .iter_mut()
            .zip([0..4, 5..7, 8..10, 11..13, 14..16, 17..19])
        {
            for digit in &text[range] {
                *value = *value * 10 + u16::from(digit.is_ascii_digit().then(|| digit - b'0')?);
            }
        }
        let [year, month, day, hour, minute, second] = out;
        (year > 0
            && (1..=12).contains(&month)
            && (1..=31).contains(&day)
            && hour < 24
            && minute < 60
            && second <= 60)
            .then_some(out)
    })
}

/// The camera, lens and exposure of a photo.
pub fn shot(data: &[u8]) -> Option<Shot> {
    let (tiff, first) = Tiff::new(data)?;
    let (main, _) = tiff.ifd(first)?;
    let exif = main
        .iter()
        .find(|e| e.tag == EXIF_IFD)
        .and_then(Entry::number)
        .and_then(|at| tiff.ifd(at as usize))
        .map(|(entries, _)| entries)
        .unwrap_or_default();
    let text = |entries: &[Entry<'_>], tag| {
        let entry = entries.iter().find(|e| e.tag == tag && e.kind == 2)?;
        // Some writers leave other text after the terminator.
        let text = clean(entry.bytes.split(|b| *b == 0).next()?);
        (!text.is_empty()).then_some(text)
    };
    // Lenses without contacts and unknown values are written as zero or 0/0.
    let number = |tag| {
        let value = exif.iter().find(|e| e.tag == tag)?.numbers().next()?;
        let value = (value * 10.).round() / 10.;
        (value > 0. && value < 1e6).then(|| plain(value))
    };
    let camera = match (text(&main, 0x010F), text(&main, 0x0110)) {
        // Many models already start with the maker, as in "NIKON D850" by
        // "NIKON CORPORATION".
        (Some(make), Some(model)) => {
            let first = |s: &str| s.split_whitespace().next().map(str::to_lowercase);
            Some(if first(&make) == first(&model) {
                model
            } else {
                format!("{make} {model}")
            })
        }
        (make, model) => model.or(make),
    };
    Some(Shot {
        camera,
        lens: text(&exif, 0xA434),
        iso: number(0x8827),
        aperture: number(0x829D),
        focal: number(0x920A),
    })
}

pub fn read(data: &[u8]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut add = |title, rows: Vec<Row>| {
        let group = match groups.iter_mut().position(|g| g.title == title) {
            Some(at) => &mut groups[at],
            None => {
                groups.push(Group {
                    title,
                    rows: Vec::new(),
                });
                groups.last_mut().expect("just pushed")
            }
        };
        let room = MAX_ROWS.saturating_sub(group.rows.len());
        group.rows.extend(rows.into_iter().take(room));
    };
    let Some((tiff, first)) = Tiff::new(data) else {
        return groups;
    };
    let mut next = first;
    let mut seen = Vec::new();
    while next != 0 && !seen.contains(&next) && seen.len() < MAX_IFDS {
        let title = if seen.is_empty() {
            "inspect-section-exif"
        } else {
            "inspect-section-exif-more"
        };
        seen.push(next);
        let Some((entries, following)) = tiff.ifd(next) else {
            break;
        };
        add(title, rows(&entries));
        let sub = |tag| {
            let at = entries.iter().find(|e| e.tag == tag)?.number()?;
            Some(tiff.ifd(at as usize)?.0)
        };
        if let Some(entries) = sub(EXIF_IFD) {
            add("inspect-section-camera", rows(&entries));
        }
        if let Some(entries) = sub(GPS_IFD) {
            add("inspect-section-gps", gps(&entries));
        }
        next = following;
    }
    groups
}
