//! "No visible change", checked without trusting the editor: both documents
//! are parsed again and compared element by element, and both are drawn.
//!
//! This file has its own readers for numbers and path data on purpose.

use std::sync::atomic::AtomicBool;

use roxmltree::{Node, NodeType};

use super::guard::{self, XML_NS, is_credential, is_svg};
use super::optimize::{editor, removable_editor};
use super::{Error, Rendered, Svg, View};

/// Channel difference that needs no explanation where numbers were rounded.
const MAX_DIFFERENCE: u8 = 3;
/// The renderer samples each edge pixel four by four times, so moving an edge
/// by a fraction of a sample can flip a whole row of them: a quarter.
const MAX_EDGE_DIFFERENCE: u8 = 64;

/// The outcome of [`Svg::verify`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// Some number no longer has exactly its original value.
    pub numbers_rounded: bool,
    /// `Ok` with whether every drawn pixel is identical; `Err` with why the
    /// documents could not be drawn.
    pub drawn: Result<bool, String>,
}

/// An item of an element's content that has to survive.
#[derive(Debug, PartialEq)]
enum Item<'a, 'input> {
    Element(Node<'a, 'input>),
    Comment(&'a str),
    Instruction(&'a str, Option<&'a str>),
    Text(String),
}

fn differs() -> Error {
    Error::Decode("the optimized document differs from the original".into())
}

impl Svg {
    /// Check that `candidate` says what `self` says, apart from what may be
    /// removed, and draws the same. `rounding` allows shortened coordinates.
    pub fn verify(
        &self,
        candidate: &Self,
        rounding: bool,
        strip_metadata: bool,
        budget: u64,
        max_pixels: u64,
        cancel: &AtomicBool,
    ) -> Result<Verdict, Error> {
        if self.gzipped != candidate.gzipped || self.bom != candidate.bom {
            return Err(differs());
        }
        let prolog = |svg: &Self| -> String {
            // The XML declaration and the DOCTYPE, which the parser hides.
            let declaration = svg
                .text
                .starts_with("<?xml ")
                .then(|| svg.text.find("?>").map(|end| &svg.text[..end]))
                .flatten()
                .unwrap_or_default();
            let doctype = svg
                .text
                .bytes()
                .zip(svg.parse_text.bytes())
                .filter_map(|(a, b)| (a != b).then_some(char::from(a)))
                .collect::<String>();
            format!("{declaration}|{doctype}")
        };
        if prolog(self) != prolog(candidate) {
            return Err(differs());
        }
        // 1/20 of a pixel of a 4096 pixel rendering.
        let side = self
            .facts
            .view_box
            .map(|[_, _, w, h]| w.max(h))
            .or_else(|| self.facts.size.map(|(w, h)| w.max(h)));
        let tolerance = if rounding {
            side.map_or(0., |side| side / (4096. * 20.))
        } else {
            0.
        };
        let original = guard::parse(&self.parse_text)?;
        let changed = guard::parse(&candidate.parse_text)?;
        let rules = Rules {
            strip_metadata,
            tolerance,
            significant_space: self.facts.significant_space,
        };
        let numbers_rounded = rules.compare(original.root(), changed.root())?;
        let drawn =
            self.compare_drawings(candidate, numbers_rounded, budget, max_pixels, cancel)?;
        Ok(Verdict {
            numbers_rounded,
            drawn,
        })
    }

    fn compare_drawings(
        &self,
        candidate: &Self,
        rounded: bool,
        budget: u64,
        max_pixels: u64,
        cancel: &AtomicBool,
    ) -> Result<Result<bool, String>, Error> {
        let Some((width, height)) = self.facts.size else {
            return Ok(Err("the document has no intrinsic size".into()));
        };
        if candidate.facts.size != self.facts.size {
            return Err(differs());
        }
        // At the intrinsic size and at 2048 along the long side, smaller when
        // memory is short.
        let cap = ((budget / 64) as f64).sqrt().clamp(1., 4096.);
        let long = width.max(height);
        let views: Vec<View> = [long, 2048.]
            .into_iter()
            .map(|wanted| {
                let scale = wanted.min(cap) / long;
                View {
                    width: (width * scale).round().max(1.) as u32,
                    height: (height * scale).round().max(1.) as u32,
                    crop: None,
                }
            })
            .collect();
        let before = match self.render(&views, budget, max_pixels, cancel) {
            Ok(pictures) => pictures,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(error) => return Ok(Err(error.to_string())),
        };
        let after = candidate.render(&views, budget, max_pixels, cancel)?;
        let mut identical = true;
        for (a, b) in before.iter().zip(&after) {
            if a == b {
                continue;
            }
            identical = false;
            if !rounded || !looks_the_same(a, b) {
                return Err(Error::Decode(
                    "the optimized document draws differently".into(),
                ));
            }
        }
        Ok(Ok(identical))
    }
}

/// Whether two drawings differ by no more than the rasterizer's own noise:
/// every channel within 3/255, apart from at most one pixel in a thousand that
/// lies on an edge of the original and differs by no more than that edge's
/// contrast.
fn looks_the_same(a: &Rendered, b: &Rendered) -> bool {
    if (a.width, a.height) != (b.width, b.height) || a.pixels.len() != b.pixels.len() {
        return false;
    }
    let (width, height) = (a.width as usize, a.height as usize);
    let mut strays = 0_usize;
    let (left, right) = (a.pixels.as_chunks::<4>().0, b.pixels.as_chunks::<4>().0);
    for (at, (x, y)) in left.iter().zip(right).enumerate() {
        if x == y {
            continue;
        }
        let mut stray = false;
        for channel in 0..4 {
            let difference = x[channel].abs_diff(y[channel]);
            if difference <= MAX_DIFFERENCE {
                continue;
            }
            let (column, row) = (at % width, at / width);
            let around = (row.saturating_sub(1)..(row + 2).min(height)).flat_map(|row| {
                (column.saturating_sub(1)..(column + 2).min(width))
                    .map(move |column| a.pixels[(row * width + column) * 4 + channel])
            });
            let (low, high) = around.fold((u8::MAX, 0), |(low, high), value| {
                (low.min(value), high.max(value))
            });
            if difference > MAX_EDGE_DIFFERENCE || difference > high - low {
                return false;
            }
            stray = true;
        }
        strays += usize::from(stray);
    }
    strays <= (width * height / 1000).max(8)
}

struct Rules {
    strip_metadata: bool,
    tolerance: f64,
    significant_space: bool,
}

/// Whether white space in `element` is content.
fn keeps_space(element: Node<'_, '_>) -> bool {
    element.ancestors().any(|node| {
        node.is_element()
            && (!is_svg(node)
                || matches!(
                    node.tag_name().name(),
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
                )
                || node.attribute((XML_NS, "space")) == Some("preserve"))
    })
}

impl Rules {
    fn content<'a, 'input>(&self, parent: Node<'a, 'input>) -> Vec<Item<'a, 'input>> {
        let keep_space = self.significant_space || keeps_space(parent);
        let mut items: Vec<Item<'a, 'input>> = Vec::new();
        for child in parent.children() {
            match child.node_type() {
                NodeType::Element => {
                    let metadata = is_svg(child) && child.tag_name().name() == "metadata";
                    if !removable_editor(child)
                        && !is_credential(child)
                        && !(self.strip_metadata && metadata)
                    {
                        items.push(Item::Element(child));
                    }
                }
                NodeType::Comment => {
                    let text = child.text().unwrap_or_default();
                    let lower = text.to_lowercase();
                    let legal = ["copyright", "license", "licence", "(c)", "\u{a9}"]
                        .iter()
                        .any(|word| lower.contains(word));
                    if legal && !self.strip_metadata {
                        items.push(Item::Comment(text));
                    }
                }
                NodeType::PI => {
                    if let Some(instruction) = child.pi() {
                        items.push(Item::Instruction(instruction.target, instruction.value));
                    }
                }
                NodeType::Text => {
                    let text = child.text().unwrap_or_default();
                    // Texts left next to each other are one text.
                    if let Some(Item::Text(last)) = items.last_mut() {
                        last.push_str(text);
                    } else {
                        items.push(Item::Text(text.to_string()));
                    }
                }
                NodeType::Root => {}
            }
        }
        if !keep_space {
            items.retain(|item| {
                !matches!(item, Item::Text(text) if text.bytes().all(|b| b.is_ascii_whitespace()))
            });
        }
        items
    }

    /// Compare two trees. True when a number changed its value.
    fn compare(&self, original: Node<'_, '_>, candidate: Node<'_, '_>) -> Result<bool, Error> {
        let mut rounded = false;
        let mut pairs = vec![(original, candidate)];
        while let Some((a, b)) = pairs.pop() {
            if a.is_element() {
                rounded |= self.element(a, b)?;
            }
            let (left, right) = (self.content(a), self.content(b));
            if left.len() != right.len() {
                return Err(differs());
            }
            for pair in left.into_iter().zip(right) {
                match pair {
                    (Item::Element(x), Item::Element(y)) => pairs.push((x, y)),
                    (x, y) if x == y => {}
                    _ => return Err(differs()),
                }
            }
        }
        Ok(rounded)
    }

    fn element(&self, a: Node<'_, '_>, b: Node<'_, '_>) -> Result<bool, Error> {
        if a.tag_name() != b.tag_name() {
            return Err(differs());
        }
        let namespaces = |node: Node<'_, '_>| {
            let mut list: Vec<(String, String)> = node
                .namespaces()
                .filter(|ns| !editor(Some(ns.uri())))
                .map(|ns| (ns.name().unwrap_or_default().into(), ns.uri().into()))
                .collect();
            list.sort();
            list
        };
        if namespaces(a) != namespaces(b) {
            return Err(differs());
        }
        let left: Vec<_> = a.attributes().filter(|x| !editor(x.namespace())).collect();
        if left.len() != b.attributes().count() {
            return Err(differs());
        }
        let mut rounded = false;
        for attribute in left {
            let other = b
                .attributes()
                .find(|x| x.name() == attribute.name() && x.namespace() == attribute.namespace())
                .ok_or_else(differs)?;
            let (x, y) = (attribute.value(), other.value());
            if x == y {
                continue;
            }
            if !is_svg(a) || attribute.namespace().is_some() {
                return Err(differs());
            }
            let largest = match attribute.name() {
                "d" => path_difference(x, y),
                // Never rounded.
                "viewBox" | "transform" | "gradientTransform" | "patternTransform" => {
                    list_difference(x, y).filter(|&difference| difference == 0.)
                }
                "points" | "x" | "y" | "x1" | "y1" | "x2" | "y2" | "cx" | "cy" | "r" | "rx"
                | "ry" | "fx" | "fy" | "dx" | "dy" | "width" | "height" | "stroke-width" => {
                    list_difference(x, y)
                }
                _ => None,
            }
            .ok_or_else(differs)?;
            if largest > 0. {
                if largest > self.tolerance {
                    return Err(differs());
                }
                rounded = true;
            }
        }
        Ok(rounded)
    }
}

/// A number or anything else.
#[derive(Debug, PartialEq)]
enum Token {
    Number(f64),
    Other(char),
}

/// The next number at the start of `text`, and what follows it.
fn read_number(text: &str) -> Option<(f64, &str)> {
    let mut seen_point = false;
    let mut seen_exponent = false;
    let mut previous = ' ';
    let mut end = 0;
    for (at, c) in text.char_indices() {
        let part = match c {
            '0'..='9' => true,
            '+' | '-' => at == 0 || (seen_exponent && matches!(previous, 'e' | 'E')),
            '.' => !seen_point && !seen_exponent,
            'e' | 'E' => {
                // "1em" is a unit, not an exponent.
                !seen_exponent
                    && previous != ' '
                    && text[at + 1..]
                        .trim_start_matches(['+', '-'])
                        .starts_with(|d: char| d.is_ascii_digit())
            }
            _ => false,
        };
        if !part {
            break;
        }
        seen_point |= c == '.';
        seen_exponent |= matches!(c, 'e' | 'E');
        previous = c;
        end = at + c.len_utf8();
    }
    let value: f64 = text[..end].parse().ok()?;
    value.is_finite().then_some((value, &text[end..]))
}

fn tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((number, after)) = read_number(rest) {
            tokens.push(Token::Number(number));
            rest = after;
            continue;
        }
        if !(c == ',' || c.is_ascii_whitespace()) {
            tokens.push(Token::Other(c));
        }
        rest = &rest[c.len_utf8()..];
    }
    tokens
}

/// The largest difference between two lists that otherwise read the same.
fn list_difference(a: &str, b: &str) -> Option<f64> {
    let (a, b) = (tokens(a), tokens(b));
    if a.len() != b.len() {
        return None;
    }
    a.iter()
        .zip(&b)
        .try_fold(0.0_f64, |largest, pair| match pair {
            (Token::Number(x), Token::Number(y)) => Some(largest.max((x - y).abs())),
            (x, y) => (x == y).then_some(largest),
        })
}

/// A path as commands whose coordinates are all absolute.
fn absolute(data: &str) -> Option<Vec<(char, Vec<f64>)>> {
    let mut segments = Vec::new();
    let mut here = [0.0_f64; 2];
    let mut start = here;
    let mut command = None;
    let trim = |text: &str| {
        let text = text.trim_start_matches([' ', '\t', '\r', '\n']);
        text.strip_prefix(',')
            .unwrap_or(text)
            .trim_start_matches([' ', '\t', '\r', '\n'])
            .len()
    };
    let mut rest = &data[data.len() - trim(data)..];
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_alphabetic() {
            command = Some(c);
            rest = &rest[1..];
            rest = &rest[rest.len() - trim(rest)..];
        }
        let letter = command?;
        let upper = letter.to_ascii_uppercase();
        let count = match upper {
            'Z' => 0,
            'H' | 'V' => 1,
            'M' | 'L' | 'T' => 2,
            'S' | 'Q' => 4,
            'C' => 6,
            'A' => 7,
            _ => return None,
        };
        if count == 0 {
            segments.push(('Z', Vec::new()));
            here = start;
            command = None;
            continue;
        }
        let mut numbers = Vec::with_capacity(count);
        for index in 0..count {
            let value = if upper == 'A' && matches!(index, 3 | 4) {
                let flag = match rest.chars().next()? {
                    '0' => 0.,
                    '1' => 1.,
                    _ => return None,
                };
                rest = &rest[1..];
                flag
            } else {
                let (value, after) = read_number(rest)?;
                rest = after;
                value
            };
            numbers.push(value);
            rest = &rest[rest.len() - trim(rest)..];
        }
        if letter.is_ascii_lowercase() {
            match upper {
                'H' => numbers[0] += here[0],
                'V' => numbers[0] += here[1],
                'A' => {
                    numbers[5] += here[0];
                    numbers[6] += here[1];
                }
                _ => {
                    for (index, number) in numbers.iter_mut().enumerate() {
                        *number += here[index % 2];
                    }
                }
            }
        }
        match upper {
            'H' => here[0] = numbers[0],
            'V' => here[1] = numbers[0],
            _ => here = [numbers[count - 2], numbers[count - 1]],
        }
        segments.push((upper, numbers));
        if upper == 'M' {
            start = here;
            command = Some(if letter == 'm' { 'l' } else { 'L' });
        }
    }
    Some(segments)
}

fn path_difference(a: &str, b: &str) -> Option<f64> {
    let (a, b) = (absolute(a)?, absolute(b)?);
    if a.len() != b.len() {
        return None;
    }
    let mut largest = 0.0_f64;
    for ((command, left), (other, right)) in a.iter().zip(&b) {
        if command != other || left.len() != right.len() {
            return None;
        }
        for (index, (x, y)) in left.iter().zip(right).enumerate() {
            // An arc's rotation and flags are never rounded.
            if *command == 'A' && matches!(index, 2..=4) && x != y {
                return None;
            }
            let difference = (x - y).abs();
            // Adding up relative steps leaves noise far below any tolerance.
            if difference > 1e-9 * x.abs().max(1.) {
                largest = largest.max(difference);
            }
        }
    }
    Some(largest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_edge_noise_looks_the_same() {
        // A 100 by 100 picture, black left of column 50 and white right of it.
        let picture = |change: &[(usize, u8)]| {
            let mut pixels: Vec<u8> = (0..10_000)
                .flat_map(|at| [if at % 100 < 50 { 0 } else { 255 }; 4])
                .collect();
            for &(at, value) in change {
                pixels[at * 4] = value;
            }
            Rendered {
                width: 100,
                height: 100,
                pixels,
            }
        };
        let original = picture(&[]);
        // A few edge pixels.
        assert!(looks_the_same(&original, &picture(&[(49, 16), (150, 239)])));
        // A flat area may not change.
        assert!(!looks_the_same(&original, &picture(&[(10, 16)])));
        // Nor may an edge change by more than a quarter.
        assert!(!looks_the_same(&original, &picture(&[(49, 100)])));
        // Nor may a whole edge move.
        let edge: Vec<_> = (0..100).map(|row| (row * 100 + 49, 16)).collect();
        assert!(!looks_the_same(&original, &picture(&edge)));
    }

    #[test]
    fn respelled_paths_are_equal() {
        for (a, b) in [
            ("M 0.50,0.50 L 10 -4 z", "M.5.5L10-4z"),
            ("M0 0a1 1 0 011 1", "M0 0a1 1 0 0 1 1 1"),
            ("m1 1 2 2", "M1 1l2 2"),
        ] {
            assert_eq!(path_difference(a, b), Some(0.), "{a}");
        }
        assert_eq!(path_difference("M0 0L1 1", "M0 0L1.5 1"), Some(0.5));
        assert_eq!(path_difference("M0 0L1 1", "M0 0H1 1"), None);
        assert_eq!(
            path_difference("M0 0a1 1 0 0 1 1 1", "M0 0a1 1 0 1 1 1 1"),
            None
        );
    }
}
