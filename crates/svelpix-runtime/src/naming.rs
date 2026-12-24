//! Names of copies: a suffix such as `-web` or `-{size}`, or a whole name
//! such as `{date}_{name}`.
//!
//! Text without `{name}` is added after the original name. Either way it gives
//! the file name without its extension, never a folder. Names that are already
//! taken get a number from the writer; a pattern never overwrites a file.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::time::SystemTime;

use svelpix_core::details::Facts;

/// Longest accepted pattern, in characters.
pub const MAX_PATTERN_CHARS: usize = 128;

/// Every placeholder, in the order help texts list them.
pub const PLACEHOLDERS: [&str; 8] = [
    "{name}",
    "{date}",
    "{time}",
    "{width}",
    "{height}",
    "{size}",
    "{quality}",
    "{format}",
];

/// The whole name `pattern` stands for: itself when it has `{name}`, otherwise
/// the original name with it as a suffix.
fn whole(pattern: &str) -> Cow<'_, str> {
    if pattern.contains("{name}") {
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

/// What the placeholders of one copy stand for.
#[derive(Debug, Clone, Copy)]
pub struct NameValues<'a> {
    /// File name of the source, without its extension.
    pub stem: &'a OsStr,
    /// Read from the source, which may keep metadata the copy does not.
    pub taken: Option<[u16; 6]>,
    /// Used for the date when the photo does not say when it was taken.
    pub modified: Option<SystemTime>,
    /// Size of the copy as shown.
    pub size: Option<(u32, u32)>,
    /// `None` for lossless copies.
    pub quality: Option<u8>,
    /// Extension of the copy, in lower case.
    pub format: &'a str,
}

impl<'a> NameValues<'a> {
    /// Values for `copy`, made of `source`.
    pub fn new(
        stem: &'a OsStr,
        source: &[u8],
        modified: Option<SystemTime>,
        copy: &[u8],
        quality: Option<u8>,
        format: &'a str,
    ) -> Self {
        let Facts { taken, .. } = svelpix_core::details::facts(source);
        Self {
            stem,
            taken,
            modified,
            size: svelpix_core::details::facts(copy).size,
            quality,
            format,
        }
    }

    /// The local date and time the photo was taken, or its file was changed.
    fn moment(&self) -> Option<[u16; 6]> {
        self.taken.or_else(|| {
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
        })
    }
}

/// The name `pattern` gives, without an extension. `None` for an invalid
/// pattern or when a placeholder has no value for this file.
pub fn render(pattern: &str, values: &NameValues) -> Option<OsString> {
    if !is_valid_pattern(pattern) {
        return None;
    }
    let mut name = OsString::new();
    for part in parts(&whole(pattern)) {
        let placeholder = match part {
            Ok(text) => {
                name.push(text);
                continue;
            }
            Err(placeholder) => placeholder,
        };
        let text = match placeholder {
            "{name}" => {
                name.push(values.stem);
                continue;
            }
            "{date}" => {
                let [year, month, day, ..] = values.moment()?;
                format!("{year:04}-{month:02}-{day:02}")
            }
            "{time}" => {
                let [.., hour, minute, second] = values.moment()?;
                format!("{hour:02}-{minute:02}-{second:02}")
            }
            "{width}" => values.size?.0.to_string(),
            "{height}" => values.size?.1.to_string(),
            "{size}" => {
                let (width, height) = values.size?;
                format!("{width}x{height}")
            }
            "{quality}" => values
                .quality
                .map_or_else(|| "lossless".into(), |q| q.to_string()),
            _ => values.format.to_owned(),
        };
        name.push(text);
    }
    Some(name)
}

/// The name `pattern` gives a made-up photo with the given extension, to
/// show next to the setting.
pub fn example(pattern: &str, format: &str) -> Option<String> {
    let values = NameValues {
        stem: OsStr::new("IMG_1234"),
        taken: Some([2026, 7, 14, 18, 30, 5]),
        modified: None,
        size: Some((1920, 1080)),
        quality: Some(82),
        format,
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
        ] {
            assert!(is_valid_pattern(good), "{good}");
        }
        for bad in [
            "",
            " ",
            "-web.",
            "-{camera}",
            "-a/b",
            "a\\b",
            "x*",
            "?",
            "a\tb",
            "{name}{",
            "{name}}",
            "{name}{camera}",
            "{Name}",
            "{{name}}",
            "a/{name}",
            "..\\{name}",
            "{name}:x",
            "{name}\n",
            "{name}.",
            " {name}",
        ] {
            assert!(!is_valid_pattern(bad), "{bad:?}");
            assert_eq!(example(bad, "jpg"), None);
        }
        let long = format!("{{name}}{}", "x".repeat(MAX_PATTERN_CHARS));
        assert!(!is_valid_pattern(&long));
    }

    #[test]
    fn placeholders_take_the_values_of_the_copy() {
        assert_eq!(
            example(
                "{date}_{time} {name}-{width}x{height}-q{quality}-{format}",
                "jpg"
            )
            .as_deref(),
            Some("2026-07-14_18-30-05 IMG_1234-1920x1080-q82-jpg.jpg")
        );
        // Without the name, the text is a suffix.
        let suffixed = |pattern| example(pattern, "webp");
        assert_eq!(suffixed("-web").as_deref(), Some("IMG_1234-web.webp"));
        assert_eq!(
            suffixed(" ({size})").as_deref(),
            Some("IMG_1234 (1920x1080).webp")
        );
        // A name that looks like a placeholder is only text.
        let mut values = NameValues {
            stem: OsStr::new("{date}"),
            taken: None,
            modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400 * 20)),
            size: None,
            quality: None,
            format: "png",
        };
        assert_eq!(
            render("{name}-{quality}", &values),
            Some("{date}-lossless".into())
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
}
