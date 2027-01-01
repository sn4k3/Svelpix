//! Make a document smaller by editing byte ranges of its original text:
//! everything not named here stays byte for byte.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use roxmltree::{Attribute, Node, NodeType};

use super::guard::{self, XML_NS, is_credential, is_svg};
use super::{Error, Svg};

/// Namespaces of the drawing programs' own notes, which no viewer reads.
const EDITORS: [&str; 16] = [
    "http://www.inkscape.org/namespaces/inkscape",
    "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd",
    "http://www.bohemiancoding.com/sketch/ns",
    "http://ns.adobe.com/AdobeIllustrator/10.0/",
    "http://ns.adobe.com/AdobeSVGViewerExtensions/3.0/",
    "http://ns.adobe.com/Extensibility/1.0/",
    "http://ns.adobe.com/Flows/1.0/",
    "http://ns.adobe.com/GenericCustomNamespace/1.0/",
    "http://ns.adobe.com/Graphs/1.0/",
    "http://ns.adobe.com/ImageReplacement/1.0/",
    "http://ns.adobe.com/SaveForWeb/1.0/",
    "http://ns.adobe.com/Variables/1.0/",
    "http://www.figma.com/figma/ns",
    "http://www.corel.com/coreldraw/odm/2003",
    "http://vectornator.io",
    "http://www.serif.com/",
];

pub(super) fn editor(namespace: Option<&str>) -> bool {
    namespace.is_some_and(|uri| EDITORS.contains(&uri))
}

/// An editor's element is kept when it holds drawing content, which something
/// may refer to.
pub(super) fn removable_editor(node: Node<'_, '_>) -> bool {
    node.is_element()
        && editor(node.tag_name().namespace())
        && !node
            .descendants()
            .any(|child| child.is_element() && is_svg(child))
}

/// Comments that state ownership stay.
fn legal(comment: &str) -> bool {
    let text = comment.to_lowercase();
    ["copyright", "license", "licence", "(c)", "\u{a9}"]
        .iter()
        .any(|word| text.contains(word))
}

impl Svg {
    /// Whether numbers may be rounded: only where every use of them is known.
    pub fn rounding_allowed(&self) -> bool {
        let facts = self.facts();
        !facts.animated
            && !facts.text
            && !facts.scripted
            && !facts.value_dependent
            && !facts.css_transforms
            && facts.unsupported.is_none()
            && !facts.font_faces
    }

    /// The optimized text. With `round`, coordinates are shortened to within
    /// 1/20 of a pixel of a 4096 pixel rendering, where
    /// [`Self::rounding_allowed`].
    pub fn optimize(&self, round: bool, strip_metadata: bool) -> Result<String, Error> {
        let document = guard::parse(&self.parse_text)?;
        let facts = self.facts();
        let decimals = (round && self.rounding_allowed())
            .then(|| {
                facts
                    .view_box
                    .map(|[_, _, w, h]| w.max(h))
                    .or_else(|| facts.size.map(|(w, h)| w.max(h)))
            })
            .flatten()
            .map(|side| (4096. * 20. / side).log10().ceil().clamp(0., 12.) as i32);
        // Elements drawn again elsewhere, at a scale not known here.
        let reused: HashSet<&str> = document
            .descendants()
            .filter(Node::is_element)
            .filter_map(|node| guard::href(node)?.trim().strip_prefix('#'))
            .collect();

        #[derive(Clone, Copy)]
        struct Context {
            removed: bool,
            keep_space: bool,
            round: bool,
            scale: f64,
        }
        let mut contexts = HashMap::new();
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for node in document.descendants() {
            let parent = node
                .parent()
                .and_then(|parent| contexts.get(&parent.id()).copied())
                .unwrap_or(Context {
                    removed: false,
                    keep_space: facts.significant_space,
                    round: decimals.is_some(),
                    scale: 1.,
                });
            if parent.removed {
                contexts.insert(node.id(), parent);
                continue;
            }
            let mut context = parent;
            match node.node_type() {
                NodeType::Comment => {
                    if strip_metadata || !legal(node.text().unwrap_or_default()) {
                        edits.push((node.range(), String::new()));
                    }
                }
                NodeType::Text => {
                    let raw = &self.parse_text[node.range()];
                    if !context.keep_space && raw.bytes().all(|b| b.is_ascii_whitespace()) {
                        edits.push((node.range(), String::new()));
                    }
                }
                NodeType::Element => {
                    let name = node.tag_name().name();
                    let svg = is_svg(node);
                    if removable_editor(node)
                        || is_credential(node)
                        || (strip_metadata && svg && name == "metadata")
                    {
                        edits.push((node.range(), String::new()));
                        context.removed = true;
                        contexts.insert(node.id(), context);
                        continue;
                    }
                    context.keep_space |=
                        !svg || matches!(
                            name,
                            "text"
                                | "tspan"
                                | "textPath"
                                | "tref"
                                | "style"
                                | "script"
                                | "foreignObject"
                                | "title"
                                | "desc"
                                | "metadata"
                        ) || node.attribute((XML_NS, "space")) == Some("preserve");
                    context.round &=
                        svg && !matches!(
                            name,
                            "defs"
                                | "clipPath"
                                | "mask"
                                | "pattern"
                                | "marker"
                                | "symbol"
                                | "linearGradient"
                                | "radialGradient"
                                | "filter"
                                | "foreignObject"
                                | "metadata"
                        ) && (name != "svg" || node.parent().is_some_and(|p| p.is_root()))
                            && node.attribute("id").is_none_or(|id| !reused.contains(id))
                            && node
                                .attribute("style")
                                .is_none_or(|style| !style.contains("transform"));
                    if let Some(transform) = node.attribute("transform") {
                        match magnification(transform) {
                            Some(factor) => context.scale *= factor.max(1.),
                            None => context.round = false,
                        }
                    }
                    let decimals = decimals
                        .filter(|_| context.round)
                        .map(|base| base + context.scale.log10().ceil().clamp(0., 12.) as i32);
                    for attribute in node.attributes() {
                        if editor(attribute.namespace()) {
                            edits.push((
                                with_leading_space(&self.parse_text, attribute.range()),
                                String::new(),
                            ));
                        } else if svg && attribute.namespace().is_none() && !facts.value_dependent {
                            edits.extend(self.shorten(&attribute, decimals));
                        }
                    }
                    for range in editor_declarations(&self.parse_text, node) {
                        edits.push((with_leading_space(&self.parse_text, range), String::new()));
                    }
                }
                _ => {}
            }
            contexts.insert(node.id(), context);
        }

        edits.sort_by_key(|(range, _)| range.start);
        let mut out = String::with_capacity(self.text.len());
        let mut at = 0;
        for (range, replacement) in edits {
            if range.start < at {
                return Err(Error::Decode("overlapping edits".into()));
            }
            out.push_str(&self.text[at..range.start]);
            out.push_str(&replacement);
            at = range.end;
        }
        out.push_str(&self.text[at..]);
        Ok(out)
    }

    /// A shorter spelling of a numeric attribute, if there is one.
    fn shorten(
        &self,
        attribute: &Attribute<'_, '_>,
        decimals: Option<i32>,
    ) -> Option<(Range<usize>, String)> {
        let value = attribute.value();
        let new = match attribute.name() {
            "d" => path(value, decimals),
            "points" => list(value, decimals, false, true),
            "x" | "y" | "x1" | "y1" | "x2" | "y2" | "cx" | "cy" | "fx" | "fy" | "dx" | "dy" => {
                list(value, decimals, false, false)
            }
            "r" | "rx" | "ry" | "width" | "height" | "stroke-width" => {
                list(value, decimals, true, false)
            }
            "viewBox" => list(value, None, false, false),
            "transform" | "gradientTransform" | "patternTransform" => transform(value),
            _ => None,
        }?;
        let range = attribute.range_value();
        (new.len() < range.len()).then_some((range, new))
    }
}

fn with_leading_space(text: &str, range: Range<usize>) -> Range<usize> {
    let start = text[..range.start]
        .trim_end_matches([' ', '\t', '\r', '\n'])
        .len();
    start..range.end
}

/// The `xmlns:` declarations of editor namespaces in the start tag of `node`.
fn editor_declarations(text: &str, node: Node<'_, '_>) -> Vec<Range<usize>> {
    let start = node.range().start;
    let data = &text.as_bytes()[start..node.range().end];
    let mut found = Vec::new();
    let mut at = 1;
    // Past the element's name.
    while at < data.len() && !data[at].is_ascii_whitespace() && !matches!(data[at], b'>' | b'/') {
        at += 1;
    }
    loop {
        while at < data.len() && data[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= data.len() || matches!(data[at], b'>' | b'/') {
            return found;
        }
        let name_start = at;
        let Some(open) = data[at..].iter().position(|&b| matches!(b, b'"' | b'\'')) else {
            return found;
        };
        let open = at + open;
        let Some(close) = data[open + 1..].iter().position(|&b| b == data[open]) else {
            return found;
        };
        let close = open + 1 + close;
        at = close + 1;
        if data[name_start..].starts_with(b"xmlns:")
            && editor(Some(&text[start + open + 1..start + close]))
        {
            // A kept editor element still needs its declaration.
            let uri = &text[start + open + 1..start + close];
            let needed = node.descendants().any(|child| {
                child.is_element()
                    && child.tag_name().namespace() == Some(uri)
                    && !removable_editor(child)
            });
            if !needed {
                found.push(start + name_start..start + at);
            }
        }
    }
}

/// How much `transform` can magnify a length, or `None` when it cannot be
/// read.
fn magnification(value: &str) -> Option<f64> {
    let mut total = 1.;
    let mut rest = value.trim();
    while !rest.is_empty() {
        let (name, after) = rest.split_once('(')?;
        let (arguments, after) = after.split_once(')')?;
        let numbers: Vec<f64> = arguments
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().ok())
            .collect::<Option<_>>()?;
        total *= match (
            name.trim_matches([' ', ',', '\t', '\r', '\n']),
            &numbers[..],
        ) {
            ("translate" | "rotate", _) => 1.,
            ("scale", [x]) => x.abs(),
            ("scale", [x, y]) => x.abs().max(y.abs()),
            // The largest singular value of the linear part.
            ("matrix", [a, b, c, d, _, _]) => {
                let sum = a * a + b * b + c * c + d * d;
                let determinant = a * d - b * c;
                let spread = (sum * sum - 4. * determinant * determinant).max(0.).sqrt();
                ((sum + spread) / 2.).sqrt()
            }
            ("skewX" | "skewY", [angle]) => 1. + angle.to_radians().tan().abs(),
            _ => return None,
        };
        rest = after.trim_start_matches([' ', ',', '\t', '\r', '\n']);
    }
    total.is_finite().then_some(total)
}

/// The length of the number at the start of `text`.
fn number_length(text: &[u8]) -> Option<usize> {
    let digits = |from: usize| {
        text[from.min(text.len())..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut at = usize::from(matches!(text.first(), Some(b'+' | b'-')));
    let whole = digits(at);
    at += whole;
    let mut fraction = 0;
    if text.get(at) == Some(&b'.') {
        fraction = digits(at + 1);
        at += 1 + fraction;
    }
    if whole + fraction == 0 {
        return None;
    }
    if matches!(text.get(at), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(text.get(at + 1), Some(b'+' | b'-')));
        let exponent = digits(at + 1 + sign);
        if exponent > 0 {
            at += 1 + sign + exponent;
        }
    }
    Some(at)
}

/// The shortest spelling of the same value.
fn tidy(number: &str) -> String {
    let (sign, number) = match number.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", number.strip_prefix('+').unwrap_or(number)),
    };
    let (mantissa, exponent) = match number.find(['e', 'E']) {
        Some(at) => number.split_at(at),
        None => (number, ""),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    match (whole, fraction) {
        ("", "") => "0".to_string(),
        (_, "") => format!("{sign}{whole}{exponent}"),
        _ => format!("{sign}{whole}.{fraction}{exponent}"),
    }
}

/// `value` with at most `decimals` decimals.
fn rounded(value: f64, decimals: i32) -> String {
    tidy(&format!("{value:.*}", decimals.max(0) as usize))
}

/// Path data written with as few separators as possible. Other number lists
/// may not be joined like this; see [`list`].
#[derive(Default)]
struct Joined {
    text: String,
    /// Whether the last number had a point and no exponent, so that another
    /// point starts a new one.
    pointed: bool,
    open: bool,
}

impl Joined {
    fn number(&mut self, number: &str) {
        let joins = number.starts_with('-') || (number.starts_with('.') && self.pointed);
        if self.open && !joins {
            self.text.push(' ');
        }
        self.text.push_str(number);
        self.pointed = number.contains('.') && !number.contains(['e', 'E']);
        self.open = true;
    }

    fn word(&mut self, word: char) {
        self.text.push(word);
        self.open = false;
    }
}

/// A list of numbers, each with an optional unit, one space apart: SVG 1.1
/// requires a separator. Only in `points` may the negative second number of a
/// pair follow the first directly. `size` keeps a value that rounding would
/// turn into nothing.
fn list(value: &str, decimals: Option<i32>, size: bool, points: bool) -> Option<String> {
    let mut out = String::new();
    let mut second = false;
    let mut rest = value.trim_matches([' ', '\t', '\r', '\n']);
    while !rest.is_empty() {
        let length = number_length(rest.as_bytes())?;
        let (number, after) = rest.split_at(length);
        let unit_length = after
            .bytes()
            .take_while(|b| b.is_ascii_alphabetic() || *b == b'%')
            .count();
        let (unit, after) = after.split_at(unit_length);
        let exact = tidy(number);
        let short = match decimals {
            Some(decimals) if matches!(unit, "" | "px") => {
                let value: f64 = number.parse().ok().filter(|v: &f64| v.is_finite())?;
                let short = rounded(value, decimals);
                if size && short == "0" && value != 0. {
                    exact
                } else {
                    short
                }
            }
            _ => exact,
        };
        if !out.is_empty() && !(points && second && short.starts_with('-')) {
            out.push(' ');
        }
        out.push_str(&short);
        out.push_str(unit);
        second = !second;
        rest = after.trim_start_matches([' ', '\t', '\r', '\n']);
        rest = rest
            .strip_prefix(',')
            .unwrap_or(rest)
            .trim_start_matches([' ', '\t', '\r', '\n']);
    }
    Some(out)
}

/// A transform list, with its numbers tidied but never rounded.
fn transform(value: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = value.trim();
    while !rest.is_empty() {
        let (name, after) = rest.split_once('(')?;
        let (arguments, after) = after.split_once(')')?;
        let name = name.trim();
        if !name.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(name);
        out.push('(');
        out.push_str(&list(arguments, None, false, false)?);
        out.push(')');
        rest = after.trim_start_matches([' ', ',', '\t', '\r', '\n']);
    }
    Some(out)
}

/// Path data with redundant characters removed and, with `decimals`, shorter
/// coordinates. A relative coordinate is taken from where the shortened path
/// actually is, so errors do not add up.
fn path(value: &str, decimals: Option<i32>) -> Option<String> {
    let data = value.as_bytes();
    let mut out = Joined::default();
    let mut at = 0;
    // The current point and the start of the subpath, in the source and in
    // the output.
    let (mut here, mut there) = ([0.0_f64; 2], [0.0_f64; 2]);
    let (mut start, mut new_start) = (here, there);
    let mut command = None;
    let skip = |at: &mut usize| {
        while data.get(*at).is_some_and(u8::is_ascii_whitespace) {
            *at += 1;
        }
    };
    let separator = |at: &mut usize| {
        skip(at);
        if data.get(*at) == Some(&b',') {
            *at += 1;
            skip(at);
        }
    };
    skip(&mut at);
    while at < data.len() {
        let explicit = data[at].is_ascii_alphabetic();
        if explicit {
            command = Some(data[at]);
            at += 1;
            skip(&mut at);
        }
        let letter = command?;
        let relative = letter.is_ascii_lowercase();
        let count = match letter.to_ascii_uppercase() {
            b'Z' => 0,
            b'H' | b'V' => 1,
            b'M' | b'L' | b'T' => 2,
            b'S' | b'Q' => 4,
            b'C' => 6,
            b'A' => 7,
            _ => return None,
        };
        if out.text.is_empty() && !matches!(letter, b'M' | b'm') {
            return None;
        }
        if explicit {
            out.word(char::from(letter));
        }
        if count == 0 {
            // A close takes no numbers.
            if !explicit {
                return None;
            }
            (here, there) = (start, new_start);
            command = None;
            continue;
        }
        let mut numbers = [("", 0.0_f64); 7];
        for (index, slot) in numbers.iter_mut().enumerate().take(count) {
            let flag = letter.eq_ignore_ascii_case(&b'A') && matches!(index, 3 | 4);
            let length = if flag {
                matches!(data.get(at), Some(b'0' | b'1')).then_some(1)?
            } else {
                number_length(&data[at..])?
            };
            let text = value.get(at..at + length)?;
            let parsed: f64 = text.parse().ok().filter(|v: &f64| v.is_finite())?;
            *slot = (text, parsed);
            at += length;
            separator(&mut at);
        }
        // Which axis each number is a coordinate of.
        let axes: &[Option<usize>] = match letter.to_ascii_uppercase() {
            b'H' => &[Some(0)],
            b'V' => &[Some(1)],
            b'A' => &[None, None, None, None, None, Some(0), Some(1)],
            _ => &[Some(0), Some(1), Some(0), Some(1), Some(0), Some(1)],
        };
        let mut end = here;
        let mut new_end = there;
        for (index, &(text, parsed)) in numbers.iter().take(count).enumerate() {
            let Some(axis) = axes[index] else {
                // Radii may be rounded, but not away; the rest stays exact.
                let short = match decimals {
                    Some(decimals) if index < 2 => {
                        let short = rounded(parsed, decimals);
                        if short == "0" && parsed != 0. {
                            tidy(text)
                        } else {
                            short
                        }
                    }
                    _ => tidy(text),
                };
                out.number(&short);
                continue;
            };
            let absolute = if relative {
                here[axis] + parsed
            } else {
                parsed
            };
            let (short, new_absolute) = match decimals {
                Some(decimals) => {
                    let wanted = if relative {
                        absolute - there[axis]
                    } else {
                        absolute
                    };
                    let short = rounded(wanted, decimals);
                    let kept: f64 = short.parse().ok()?;
                    let new = if relative { there[axis] + kept } else { kept };
                    (short, new)
                }
                None => (tidy(text), absolute),
            };
            out.number(&short);
            end[axis] = absolute;
            new_end[axis] = new_absolute;
        }
        (here, there) = (end, new_end);
        if matches!(letter, b'M' | b'm') {
            (start, new_start) = (here, there);
            // Further pairs are lines.
            command = Some(if relative { b'l' } else { b'L' });
        }
    }
    Some(out.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_tidied() {
        for (from, to) in [
            ("0.50", ".5"),
            ("-0.500", "-.5"),
            ("+007", "7"),
            ("10.0", "10"),
            ("-0", "0"),
            ("-0.000", "0"),
            ("1e-5", "1e-5"),
            ("1.50E+3", "1.5E+3"),
            ("100", "100"),
        ] {
            assert_eq!(tidy(from), to, "{from}");
        }
    }

    #[test]
    fn paths_are_shortened_exactly() {
        assert_eq!(
            path("M 0.50, 0.50 L 10.0 -4.00 z", None).as_deref(),
            Some("M.5.5L10-4z")
        );
        // Compact arc flags are read as single digits.
        assert_eq!(
            path("M0 0a1 1 0 011 1", None).as_deref(),
            Some("M0 0a1 1 0 0 1 1 1")
        );
        assert_eq!(path("M1e-5.5", None).as_deref(), Some("M1e-5 .5"));
        assert_eq!(path("M.5.5.5.5", None).as_deref(), Some("M.5.5.5.5"));
        for broken in ["L1 1", "M1", "M0 0 X", "M0 0a1 1 0 2 1 1 1", "M0 0z1"] {
            assert_eq!(path(broken, None), None, "{broken}");
        }
    }

    #[test]
    fn number_lists_keep_their_separators() {
        for (from, to) in [
            ("translate(-52 -50)", "translate(-52 -50)"),
            ("scale(0.50,-0.50)", "scale(.5 -.5)"),
            ("scale(0.50 0.50)", "scale(.5 .5)"),
            ("rotate(-45.0, -4.0, -.5)", "rotate(-45 -4 -.5)"),
            ("skewX(-10.0),skewY(-.50)", "skewX(-10) skewY(-.5)"),
            (
                "matrix(1.0 -0.5 .5 1.0 -2.0 -0.50)",
                "matrix(1 -.5 .5 1 -2 -.5)",
            ),
        ] {
            assert_eq!(transform(from).as_deref(), Some(to), "{from}");
        }
        assert_eq!(
            list("-8.0 -8.0 64 64", None, false, false).as_deref(),
            Some("-8 -8 64 64")
        );
        assert_eq!(
            list("1px, -2px, .5 .5", None, false, false).as_deref(),
            Some("1px -2px .5 .5")
        );
        // Within a point, but not between points or before a bare `.`.
        assert_eq!(
            list("1.5,-4.0 -2.0,0.50 .5,-0.50", None, false, true).as_deref(),
            Some("1.5-4 -2 .5 .5-.5")
        );
    }

    #[test]
    fn relative_rounding_does_not_drift() {
        let source = format!("m0 0{}", " 0.004 0".repeat(1000));
        let out = path(&source, Some(2)).expect("path");
        let end: f64 = out
            .split(['m', 'l', ' '])
            .filter(|part| !part.is_empty())
            .step_by(2)
            .filter_map(|x| x.parse::<f64>().ok())
            .sum();
        assert!((end - 4.0).abs() <= 0.01, "{end}");
    }

    #[test]
    fn magnification_reads_transform_lists() {
        assert_eq!(magnification("translate(3,4) scale(2 5)"), Some(5.));
        assert_eq!(magnification("matrix(1 0 0 1 9 9)"), Some(1.));
        assert_eq!(magnification("matrix(0 3 -3 0 0 0)"), Some(3.));
        assert_eq!(magnification("warp(1)"), None);
    }
}
