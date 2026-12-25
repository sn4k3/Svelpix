//! Names of copies: a suffix such as `-web` or `-{size}`, or a whole name
//! such as `{date}_{name}`.
//!
//! Text without `{name}` or `{phone_name}` is added after the original name.
//! Either way it gives the file name without its extension, never a folder.
//! Names that are already taken get a number from the writer; a pattern never
//! overwrites a file.
//!
//! `{name}` leaves out what the pattern writes itself: `{date}_{name}` makes
//! `2026-07-14_IMG_183005` of `IMG_20260714_183005`.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;
use std::time::SystemTime;

use regex::Regex;
use svelpix_core::Profile;
use svelpix_core::details::Shot;

/// Longest accepted pattern, in characters.
pub const MAX_PATTERN_CHARS: usize = 128;

/// Every placeholder, in the order help texts list them.
pub const PLACEHOLDERS: [&str; 24] = [
    "{name}",
    "{phone_name}",
    "{date}",
    "{time}",
    "{year}",
    "{month}",
    "{day}",
    "{hour}",
    "{minute}",
    "{second}",
    "{width}",
    "{height}",
    "{size}",
    "{folder}",
    "{profile}",
    "{quality}",
    "{score}",
    "{format}",
    "{original_format}",
    "{camera}",
    "{lens}",
    "{iso}",
    "{aperture}",
    "{focal}",
];

/// Longest text taken from a photo or its folder, in characters. It keeps
/// names within the limits of file systems.
const MAX_VALUE_CHARS: usize = 64;
/// Stands for what a photo does not say about its camera, so that a missing
/// value never prevents a copy.
const UNKNOWN: &str = "unknown";

/// Whether `pattern` is a whole name instead of a suffix.
pub(crate) fn is_whole_name(pattern: &str) -> bool {
    pattern.contains("{name}") || pattern.contains("{phone_name}")
}

/// The whole name `pattern` stands for: itself, or the original name with it
/// as a suffix.
fn whole(pattern: &str) -> Cow<'_, str> {
    if is_whole_name(pattern) {
        pattern.into()
    } else {
        format!("{{name}}{pattern}").into()
    }
}

/// A part of a pattern: literal text, or a placeholder.
fn parts(pattern: &str) -> impl Iterator<Item = Result<&str, &'static str>> {
    let mut rest = pattern;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        if let Some(found) = PLACEHOLDERS.into_iter().find(|p| rest.starts_with(p)) {
            rest = &rest[found.len()..];
            return Some(Err(found));
        }
        // An unknown placeholder stays in the text as a brace, which
        // `is_valid_pattern` refuses.
        let end = rest
            .char_indices()
            .skip(1)
            .find(|(_, c)| *c == '{')
            .map_or(rest.len(), |(at, _)| at);
        let (text, after) = rest.split_at(end);
        rest = after;
        Some(Ok(text))
    })
}

/// A pattern is usable when it has only known placeholders, is short, and is
/// valid inside a file name on every supported platform.
pub fn is_valid_pattern(pattern: &str) -> bool {
    let name = whole(pattern);
    !pattern.is_empty()
        && pattern.chars().count() <= MAX_PATTERN_CHARS
        && !name.starts_with([' ', '.'])
        && !name.ends_with([' ', '.'])
        && parts(&name).all(|part| {
            part.map_or(true, |text| {
                !text.contains(['{', '}']) && !text.chars().any(crate::settings::is_unsafe_in_name)
            })
        })
}

/// Digits of a copy number, unless the folder already uses more.
const COPY_DIGITS: usize = 3;
/// More digits than this are not taken over from an existing name.
const MAX_COPY_DIGITS: usize = 10;

/// The parts of a file name that marks a copy: `photo-x`, or `photo-x002` for a
/// copy of a copy, also after a collision rename such as `photo-x (1)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CopyName<'a> {
    /// The name of the source, before the suffix.
    pub base: &'a str,
    /// The name up to and including the suffix, as written.
    pub marked: &'a str,
    /// Zero without a number.
    pub number: u64,
    /// Digits to write a number with, at least [`COPY_DIGITS`]. Leading zeros
    /// keep the copies in order where names are sorted as plain text.
    pub digits: usize,
    pub extension: Option<&'a str>,
}

impl<'a> CopyName<'a> {
    /// `None` when `path` does not have the name of a copy made with
    /// `suffix`. Ignores case.
    pub fn parse(path: &'a Path, suffix: &str) -> Option<Self> {
        let stem = path.file_stem()?.to_str()?;
        let extension = path
            .extension()
            .map(|e| e.to_str())
            .map_or(Some(None), |e| e.map(Some))?;
        let stem = match stem.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
            Some((stem, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => stem,
            _ => stem,
        };
        let suffix = suffix.to_lowercase();
        let split = |marked: &'a str, number, digits: usize| {
            let (at, _) = marked
                .char_indices()
                .find(|&(at, _)| marked[at..].to_lowercase() == suffix)?;
            Some(Self {
                base: &marked[..at],
                marked,
                number,
                digits: digits.clamp(COPY_DIGITS, MAX_COPY_DIGITS),
                extension,
            })
        };
        if let Some(copy) = split(stem, 0, 0) {
            return Some(copy);
        }
        // After a separator or a digit a number is not clearly ours: cameras
        // write names such as `IMG_1234`.
        if !suffix.ends_with(|c: char| c.is_alphabetic() || matches!(c, ')' | ']')) {
            return None;
        }
        let marked = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        let number = &stem[marked.len()..];
        split(marked, number.parse().ok()?, number.len())
    }

    pub fn is_same_series(&self, other: &Self) -> bool {
        let lower = |e: Option<&str>| e.map(str::to_lowercase);
        self.base.to_lowercase() == other.base.to_lowercase()
            && lower(self.extension) == lower(other.extension)
    }

    /// The file name of copy `number` in this series, with leading zeros.
    pub fn numbered(&self, number: u64, digits: usize) -> String {
        let extension = self.extension.map(|e| format!(".{e}")).unwrap_or_default();
        format!("{}{number:0digits$}{extension}", self.marked)
    }

    /// The file name of the source.
    pub fn source(&self) -> String {
        let extension = self.extension.map(|e| format!(".{e}")).unwrap_or_default();
        format!("{}{extension}", self.base)
    }
}

/// `text` for use anywhere in a file name, or `None` when nothing is left.
fn safe_text(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .take(MAX_VALUE_CHARS)
        .map(|c| match c {
            c if crate::settings::is_unsafe_in_name(c) => '-',
            c => c,
        })
        .collect();
    // The pattern may start or end with it, where names cannot have these.
    let text = text.trim_matches([' ', '.']);
    (!text.is_empty()).then(|| text.to_owned())
}

/// What `{profile}` stands for: `name` without characters that some platform
/// refuses, otherwise the id of `profile` as the CLI writes it, such as
/// `web-sharing`.
pub fn profile_text(profile: Profile, name: Option<&str>) -> String {
    name.and_then(safe_text)
        .unwrap_or_else(|| profile.id().replace('_', "-"))
}

/// Characters that separate the parts of a name.
const SEPARATORS: [char; 5] = ['_', '-', ' ', '.', ','];

/// Seconds the time in a name may be off from the camera's: phones often name
/// a photo just before or after they date it.
const TIME_TOLERANCE: i32 = 5;

/// A date in the name of a file, such as `20260714_183005`, `2026-07-14` or
/// `2026-07-14 at 18.30.05`.
struct NameDate {
    date: [u16; 3],
    /// The time after the date, with where it is in the name.
    time: Option<([u16; 3], Range<usize>)>,
    at: Range<usize>,
}

impl NameDate {
    fn find(name: &str) -> Option<Self> {
        // Milliseconds may follow the time without a separator.
        static DATE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"(?:^|[^0-9])(?<year>(?:19|20)[0-9]{2})(?<a>[-_. ]?)(?<month>[0-9]{2})",
                r"(?<b>[-_. ]?)(?<day>[0-9]{2})",
                r"(?:(?:[-_. T]{0,3}| at )(?<hour>[0-9]{2})(?<c>[-_. ]?)(?<minute>[0-9]{2})",
                r"(?<d>[-_. ]?)(?<second>[0-9]{2})(?:[0-9]{3})?)?(?:[^0-9]|$)",
            ))
            .expect("the pattern is valid")
        });
        DATE.captures_iter(name).find_map(|found| {
            let number = |part| found.name(part)?.as_str().parse::<u16>().ok();
            let date = [number("year")?, number("month")?, number("day")?];
            let [year, month, day] = date.map(|n| i16::try_from(n).unwrap_or(0));
            jiff::civil::Date::new(year, month.try_into().ok()?, day.try_into().ok()?).ok()?;
            if found["a"] != found["b"] {
                return None;
            }
            let time = || {
                let time = [number("hour")?, number("minute")?, number("second")?];
                let valid = time[0] < 24 && time[1] < 60 && time[2] < 60;
                (valid && found["c"] == found["d"]).then_some(())?;
                Some((
                    time,
                    found.name("hour")?.start()..found.name("second")?.end(),
                ))
            };
            Some(Self {
                date,
                time: time(),
                at: found.name("year")?.start()..found.name("day")?.end(),
            })
        })
    }
}

/// `name` without the part at `range`, joined with one separator.
fn without(name: &str, range: Range<usize>) -> String {
    let (mut before, mut after) = (&name[..range.start], &name[range.end..]);
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let (Some(b), Some(a)) = (before.strip_suffix(open), after.strip_prefix(close)) {
            (before, after) = (b, a);
        }
    }
    let start = before.trim_end_matches(SEPARATORS);
    let end = after.trim_start_matches(SEPARATORS);
    if start.is_empty() || end.is_empty() {
        return format!("{start}{end}");
    }
    let gap = [
        &after[..after.len() - end.len()],
        &before[start.len()..],
        "_",
    ]
    .into_iter()
    .find(|gap| !gap.is_empty())
    .unwrap_or_default();
    format!("{start}{gap}{end}")
}

/// Where `text` stands on its own in `name`. Text without letters is not
/// looked for: it could be the number of the photo.
fn find_part(name: &str, text: &str) -> Option<Range<usize>> {
    if text == UNKNOWN || !text.contains(char::is_alphabetic) {
        return None;
    }
    name.match_indices(text)
        .map(|(at, _)| at..at + text.len())
        .find(|r| {
            !name[..r.start].ends_with(char::is_alphanumeric)
                && !name[r.end..].starts_with(char::is_alphanumeric)
        })
}

/// What the placeholders of one copy stand for.
#[derive(Debug, Clone)]
pub struct NameValues<'a> {
    /// File name of the source, without its extension.
    pub stem: &'a OsStr,
    /// Name of the folder the source is in.
    pub folder: Option<Cow<'a, str>>,
    /// Read from the source, which may keep metadata the copy does not.
    pub taken: Option<[u16; 6]>,
    /// Like `taken`.
    pub shot: Shot,
    /// Used for the date when neither the photo nor its name says when it was
    /// taken.
    pub modified: Option<SystemTime>,
    /// Size of the copy as shown.
    pub size: Option<(u32, u32)>,
    /// See [`profile_text`].
    pub profile: &'a str,
    /// `None` for lossless copies.
    pub quality: Option<u8>,
    /// SSIMULACRA2 score, used for copies with a `quality`.
    pub score: Option<f64>,
    /// Extension of the copy, in lower case.
    pub format: &'a str,
    /// Extension of the source, in lower case.
    pub original_format: &'a str,
}

impl NameValues<'_> {
    /// When the file was last changed, in local time.
    fn changed(&self) -> Option<[u16; 6]> {
        let stamp = jiff::Timestamp::try_from(self.modified?).ok()?;
        let at = stamp.to_zoned_datetime(jiff::tz::TimeZone::system());
        let small = |n: i8| u16::try_from(n).ok();
        Some([
            u16::try_from(at.year()).ok()?,
            small(at.month())?,
            small(at.day())?,
            small(at.hour())?,
            small(at.minute())?,
            small(at.second())?,
        ])
    }

    /// The local date and time the photo was taken, as the photo or else its
    /// name says, or its file was changed. A date in the name without a time
    /// only counts when `time` is not needed.
    fn moment(&self, named: Option<&NameDate>, time: bool) -> Option<[u16; 6]> {
        let from_name = || {
            let named = named?;
            let [year, month, day] = named.date;
            let [hour, minute, second] = match &named.time {
                Some((time, _)) => *time,
                None => (!time).then_some([0; 3])?,
            };
            Some([year, month, day, hour, minute, second])
        };
        self.taken.or_else(from_name).or_else(|| self.changed())
    }

    /// The original name, without the date and time when `date` and `time`
    /// say that the new name has them, and without `texts`.
    fn unique_name(
        &self,
        named: Option<NameDate>,
        moment: Option<[u16; 6]>,
        (date, time): (bool, bool),
        texts: &[String],
    ) -> Cow<'_, OsStr> {
        let Some(stem) = self.stem.to_str() else {
            return self.stem.into();
        };
        let mut name = Cow::Borrowed(stem);
        if let (true, Some(named), Some([year, month, day, clock @ ..])) = (date, named, moment)
            && named.date == [year, month, day]
        {
            let seconds =
                |[h, m, s]: [u16; 3]| (i32::from(h) * 60 + i32::from(m)) * 60 + i32::from(s);
            let end = match named.time {
                Some((t, at)) if time && (seconds(t) - seconds(clock)).abs() <= TIME_TOLERANCE => {
                    at.end
                }
                // The time stays, without what joined it to the date.
                Some((_, at)) => at.start,
                None => named.at.end,
            };
            name = without(stem, named.at.start..end).into();
        }
        for text in texts {
            if let Some(range) = find_part(&name, text) {
                name = without(&name, range).into();
            }
        }
        match name {
            Cow::Borrowed(_) => self.stem.into(),
            Cow::Owned(name) => OsString::from(name).into(),
        }
    }
}

/// The name `pattern` gives, without an extension. `None` for an invalid
/// pattern or when a placeholder has no value for this file.
pub fn render(pattern: &str, values: &NameValues) -> Option<OsString> {
    if !is_valid_pattern(pattern) {
        return None;
    }
    let pattern = whole(pattern);
    let has = |placeholder: &str| pattern.contains(placeholder);
    let has_all = |placeholders: [&str; 3]| placeholders.into_iter().all(has);
    let phone = has("{phone_name}");
    let named = values.stem.to_str().and_then(NameDate::find);
    let needs_time = phone
        || ["{time}", "{hour}", "{minute}", "{second}"]
            .into_iter()
            .any(has);
    let moment = values.moment(named.as_ref(), needs_time);

    let known = |text: Option<&str>| text.and_then(safe_text).unwrap_or_else(|| UNKNOWN.into());
    let shot = &values.shot;
    let text_of = |placeholder: &str| {
        Some(match placeholder {
            "{phone_name}" => {
                let [year, month, day, hour, minute, second] = moment?;
                format!("IMG_{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}")
            }
            "{date}" => {
                let [year, month, day, ..] = moment?;
                format!("{year:04}-{month:02}-{day:02}")
            }
            "{time}" => {
                let [.., hour, minute, second] = moment?;
                format!("{hour:02}-{minute:02}-{second:02}")
            }
            "{year}" => format!("{:04}", moment?[0]),
            "{month}" => format!("{:02}", moment?[1]),
            "{day}" => format!("{:02}", moment?[2]),
            "{hour}" => format!("{:02}", moment?[3]),
            "{minute}" => format!("{:02}", moment?[4]),
            "{second}" => format!("{:02}", moment?[5]),
            "{width}" => values.size?.0.to_string(),
            "{height}" => values.size?.1.to_string(),
            "{size}" => {
                let (width, height) = values.size?;
                format!("{width}x{height}")
            }
            "{folder}" => known(values.folder.as_deref()),
            "{profile}" => values.profile.to_owned(),
            "{quality}" => values
                .quality
                .map_or_else(|| "lossless".into(), |q| q.to_string()),
            "{score}" => match (values.quality, values.score) {
                (None, _) => "lossless".into(),
                (_, Some(score)) => format!("{score:.0}"),
                _ => UNKNOWN.into(),
            },
            "{original_format}" => known(Some(values.original_format)),
            "{camera}" => known(shot.camera.as_deref()),
            "{lens}" => known(shot.lens.as_deref()),
            "{iso}" => known(shot.iso.as_deref()),
            "{aperture}" => known(shot.aperture.as_deref()),
            "{focal}" => known(shot.focal.as_deref()),
            _ => values.format.to_owned(),
        })
    };

    let written = (
        phone || has("{date}") || has_all(["{year}", "{month}", "{day}"]),
        phone || has("{time}") || has_all(["{hour}", "{minute}", "{second}"]),
    );
    let texts: Vec<String> = ["{folder}", "{camera}", "{lens}", "{size}"]
        .into_iter()
        .filter(|p| has(p))
        .filter_map(text_of)
        .collect();
    let original = values.unique_name(named, moment, written, &texts);

    let mut name = OsString::new();
    // Nothing is left of the original name, so what joined it goes too.
    let mut joins_nothing = false;
    for part in parts(&pattern) {
        match part {
            Ok(text) if joins_nothing => name.push(text.trim_start_matches(SEPARATORS)),
            Ok(text) => name.push(text),
            Err("{name}") => name.push(&original),
            Err(placeholder) => name.push(text_of(placeholder)?),
        }
        joins_nothing = part == Err("{name}") && original.is_empty();
    }
    if original.is_empty()
        && let Some(text) = name.to_str()
    {
        return Some(text.trim_end_matches(SEPARATORS).into());
    }
    Some(name)
}

/// The name `pattern` gives a made-up photo with the given extension and
/// profile (see [`profile_text`]), to show next to the setting.
pub fn example(pattern: &str, format: &str, profile: &str) -> Option<String> {
    let values = NameValues {
        stem: OsStr::new("IMG_1234"),
        folder: Some("DCIM".into()),
        taken: Some([2026, 7, 14, 18, 30, 5]),
        shot: Shot {
            camera: Some("Camera X1".into()),
            lens: Some("50mm F1.8".into()),
            iso: Some("100".into()),
            aperture: Some("1.8".into()),
            focal: Some("50".into()),
        },
        modified: None,
        size: Some((1920, 1080)),
        profile,
        quality: Some(82),
        score: Some(91.),
        format,
        original_format: "jpg",
    };
    let name = render(pattern, &values)?.into_string().ok()?;
    Some(format!("{name}.{format}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_have_known_placeholders_and_safe_text() {
        for good in [
            "{name}",
            "{name}-{width}w",
            "{date}_{name}",
            "{date} {time} {name} {width}x{height} q{quality} {format}",
            "férias {name}",
            "-web",
            " (web)",
            ".min",
            "-{size}",
            "{date}",
            "{phone_name}",
        ] {
            assert!(is_valid_pattern(good), "{good}");
        }
        for bad in [
            "",
            " ",
            "-web.",
            "-{gps}",
            "-a/b",
            "a\\b",
            "x*",
            "?",
            "a\tb",
            "{name}{",
            "{name}}",
            "{name}{gps}",
            "{Name}",
            "{{name}}",
            "a/{name}",
            "..\\{name}",
            "{name}:x",
            "{name}\n",
            "{name}.",
            " {name}",
            " {phone_name}",
        ] {
            assert!(!is_valid_pattern(bad), "{bad:?}");
            assert_eq!(example(bad, "jpg", "balanced"), None);
        }
        let long = format!("{{name}}{}", "x".repeat(MAX_PATTERN_CHARS));
        assert!(!is_valid_pattern(&long));
    }

    #[test]
    fn profile_text_is_safe_in_a_file_name() {
        let custom = Profile::Custom(Default::default());
        assert_eq!(profile_text(Profile::WebSharing, None), "web-sharing");
        assert_eq!(profile_text(custom, Some("Férias & sol")), "Férias & sol");
        assert_eq!(profile_text(custom, Some("../a\\b: 50%.")), "-a-b- 50%");
        assert_eq!(profile_text(custom, Some(" .. ")), "custom");
        assert_eq!(profile_text(custom, None), "custom");
    }

    #[test]
    fn placeholders_take_the_values_of_the_copy() {
        assert_eq!(
            example(
                "{date}_{time} {name}-{width}x{height}-{profile}-q{quality}-{format}",
                "jpg",
                "web-sharing"
            )
            .as_deref(),
            Some("2026-07-14_18-30-05 IMG_1234-1920x1080-web-sharing-q82-jpg.jpg")
        );
        // Without the name, the text is a suffix.
        let suffixed = |pattern| example(pattern, "webp", "balanced");
        assert_eq!(suffixed("-web").as_deref(), Some("IMG_1234-web.webp"));
        assert_eq!(
            suffixed(" ({size})").as_deref(),
            Some("IMG_1234 (1920x1080).webp")
        );
        assert_eq!(
            suffixed("-{day}.{month}.{year} {folder} {score} {original_format}").as_deref(),
            Some("IMG_1234-14.07.2026 DCIM 91 jpg.webp")
        );
        assert_eq!(
            suffixed(" {camera} {lens} ISO{iso} f{aperture} {focal}mm").as_deref(),
            Some("IMG_1234 Camera X1 50mm F1.8 ISO100 f1.8 50mm.webp")
        );
        // A name that looks like a placeholder is only text.
        let mut values = NameValues {
            stem: OsStr::new("{date}"),
            folder: None,
            taken: None,
            shot: Shot::default(),
            modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400 * 20)),
            size: None,
            profile: "lossless",
            quality: None,
            score: Some(100.),
            format: "png",
            original_format: "bmp",
        };
        assert_eq!(
            render("{name}-{quality}", &values),
            Some("{date}-lossless".into())
        );
        // What the photo does not say about its camera never prevents a copy.
        assert_eq!(
            render(
                "{camera}{lens}{iso}{aperture}{focal}{folder}{name}",
                &values
            ),
            Some(format!("{}{{date}}", UNKNOWN.repeat(6)).into())
        );
        assert_eq!(
            render("-{score}-{original_format}", &values),
            Some("{date}-lossless-bmp".into())
        );
        values.shot.lens = Some(" 24-70mm f/2.8: \\x.".into());
        values.folder = Some("a".repeat(300).into());
        assert_eq!(
            render("{lens}{folder}{name}", &values),
            Some(format!("24-70mm f-2.8- -x{}{{date}}", "a".repeat(MAX_VALUE_CHARS)).into())
        );
        let dated = render("{date}_{name}", &values).expect("file date");
        assert!(
            dated.to_string_lossy().starts_with("1970-01-2"),
            "{dated:?}"
        );
        // No value: no name, instead of a name with a hole in it.
        assert_eq!(render("{name}-{width}", &values), None);
        assert_eq!(render("-{size}", &values), None);
        values.modified = None;
        assert_eq!(render("{date}{name}", &values), None);
    }

    /// A made-up photo called `stem`, taken at 18:30:05 on 2026-07-14.
    fn photo(stem: &str) -> NameValues<'_> {
        NameValues {
            stem: OsStr::new(stem),
            folder: Some("Holiday".into()),
            taken: Some([2026, 7, 14, 18, 30, 5]),
            shot: Shot::default(),
            modified: None,
            size: Some((1920, 1080)),
            profile: "balanced",
            quality: Some(82),
            score: Some(91.),
            format: "jpg",
            original_format: "jpg",
        }
    }

    fn named(pattern: &str, values: &NameValues) -> String {
        let name = render(pattern, values).expect("a name");
        name.into_string().expect("text")
    }

    #[test]
    fn names_do_not_repeat_their_date() {
        for (stem, date, date_time) in [
            ("IMG_1234", "IMG_1234", "IMG_1234"),
            ("IMG_20260714_183005", "IMG_183005", "IMG"),
            (
                "PXL_20260714_183005123.MP",
                "PXL_183005123.MP",
                "PXL_123.MP",
            ),
            ("IMG20260714183005", "IMG_183005", "IMG"),
            ("IMG-20260714-WA0001", "IMG-WA0001", "IMG-WA0001"),
            (
                "Photo 2026-07-14 at 18.30.05 (1)",
                "Photo 18.30.05 (1)",
                "Photo (1)",
            ),
            ("Beach (2026-07-14)", "Beach", "Beach"),
            ("2026.07.14 Beach", "Beach", "Beach"),
            // A few seconds apart is the same moment; more is not.
            ("IMG_20260714_183003", "IMG_183003", "IMG"),
            ("IMG_20260714_193005", "IMG_193005", "IMG_193005"),
            // Another date, and numbers that are no date.
            (
                "IMG_20260715_183005",
                "IMG_20260715_183005",
                "IMG_20260715_183005",
            ),
            ("IMG_20261340", "IMG_20261340", "IMG_20261340"),
            ("120260714", "120260714", "120260714"),
            ("2026-0714", "2026-0714", "2026-0714"),
        ] {
            let photo = photo(stem);
            assert_eq!(named("{date}_{name}", &photo), format!("2026-07-14_{date}"));
            assert_eq!(
                named("{year}{month}{day}_{hour}{minute}{second}_{name}", &photo),
                format!("20260714_183005_{date_time}")
            );
            assert_eq!(named("{phone_name}", &photo), "IMG_20260714_183005");
            // Without a whole date in the pattern, the name stays as it is.
            assert_eq!(named("{year}_{name}", &photo), format!("2026_{stem}"));
        }
        // Nothing left but the date: no separators around the gap.
        let photo = photo("20260714_183005");
        for (pattern, expected) in [
            ("{date}_{time}_{name}", "2026-07-14_18-30-05"),
            ("{name} ({phone_name})", "(IMG_20260714_183005)"),
            (
                "{phone_name}_{name}_{size}",
                "IMG_20260714_183005_1920x1080",
            ),
            ("-{date}-{time}", "2026-07-14-18-30-05"),
        ] {
            assert_eq!(named(pattern, &photo), expected, "{pattern}");
        }
    }

    #[test]
    fn names_do_not_repeat_other_values() {
        for (pattern, stem, expected) in [
            ("{folder}_{name}", "Holiday 001", "Holiday_001"),
            ("{folder}_{name}", "Holidays 001", "Holiday_Holidays 001"),
            ("{folder}_{name}", "Holiday", "Holiday"),
            ("{name}-{size}", "Beach_1920x1080_a", "Beach_a-1920x1080"),
            (
                "{name}-{size}",
                "Beach_1280x720",
                "Beach_1280x720-1920x1080",
            ),
        ] {
            assert_eq!(named(pattern, &photo(stem)), expected, "{stem}");
        }
        // A folder that is only a number may be the number of the photo.
        let mut photo = photo("IMG_100");
        photo.folder = Some("100".into());
        assert_eq!(named("{folder}_{name}", &photo), "100_IMG_100");
    }

    #[test]
    fn the_name_dates_photos_that_do_not() {
        let mut photo = photo("IMG-20260714-WA0001");
        photo.taken = None;
        photo.modified = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400 * 20));
        assert_eq!(named("{date}_{name}", &photo), "2026-07-14_IMG-WA0001");
        // It has no time, so the file has to give the whole moment.
        let name = named("{date}_{time}_{name}", &photo);
        assert!(name.starts_with("1970-01-2"), "{name}");
        assert!(name.ends_with("_IMG-20260714-WA0001"), "{name}");
        photo.stem = OsStr::new("Screenshot_20260714-183005");
        assert_eq!(named("{phone_name}", &photo), "IMG_20260714_183005");
    }
}
