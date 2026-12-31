//! A strict reader of the style sheets inside a document. It only has to
//! understand enough to bound what the renderer will do with them, so anything
//! it cannot account for is refused.

use super::Error;

const MAX_BYTES: usize = 1 << 20;
const MAX_RULES: usize = 4_096;
const MAX_DECLARATIONS: usize = 20_000;
const MAX_COMBINATORS: usize = 3;

/// The part of a selector that names the element itself. Ancestors are not
/// matched, so a rule applies to at least every element it can apply to.
#[derive(Debug, Default)]
pub(super) struct Selector {
    pub tag: Option<String>,
    pub ids: Vec<String>,
    pub classes: Vec<String>,
}

#[derive(Debug)]
pub(super) struct Rule {
    pub selector: Selector,
    /// How many times the renderer may walk up the ancestors for one match.
    pub walks: u32,
    /// Index of the rule's block in [`Sheet::blocks`].
    pub block: usize,
}

#[derive(Debug, Default)]
pub(super) struct Sheet {
    pub rules: Vec<Rule>,
    pub blocks: Vec<Vec<(String, String)>>,
    pub declarations: usize,
    /// An `@import`.
    pub imports: bool,
    /// An `@font-face`.
    pub font_faces: bool,
    /// `@keyframes`, or an animation or transition property.
    pub animated: bool,
    /// Something the renderer ignores or reads differently than a browser.
    pub unsupported: bool,
    /// The style sheet can match on attribute values, so none may be
    /// rewritten.
    pub value_dependent: bool,
    /// A selector depends on what is beside or inside an element, so nothing
    /// may be removed.
    pub positional: bool,
}

/// Pseudo-classes that do not look at the elements around the one matched.
const UNMOVABLE_PSEUDO: [&str; 8] = [
    "hover",
    "focus",
    "focus-visible",
    "focus-within",
    "active",
    "visited",
    "link",
    "root",
];

/// Whether a declaration needs what the renderer does not do.
pub(super) fn unsupported_declaration(name: &str, value: &str) -> bool {
    name.starts_with("--")
        || value.contains("var(")
        || value.contains("calc(")
        || matches!(name, "d" | "x" | "y" | "r" | "rx" | "ry" | "cx" | "cy")
        || (name == "vector-effect" && value.contains("non-scaling"))
}

pub(super) fn animating(name: &str) -> bool {
    let name = name.strip_prefix("-webkit-").unwrap_or(name);
    name.starts_with("animation") || name.starts_with("transition")
}

/// The `name: value` pairs of a `style` attribute or a rule body.
pub(super) fn declarations(body: &str) -> Vec<(String, String)> {
    split_outside_quotes(body, b';')
        .into_iter()
        .filter_map(|part| {
            let (name, value) = part.split_once(':')?;
            let name = name.trim().to_ascii_lowercase();
            (!name.is_empty()).then(|| (name, value.trim().to_string()))
        })
        .collect()
}

fn split_outside_quotes(text: &str, separator: u8) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut quote, mut depth) = (0, None, 0_u32);
    for (at, byte) in text.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None => match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'(' => depth += 1,
                b')' => depth = depth.saturating_sub(1),
                _ if byte == separator && depth == 0 => {
                    parts.push(&text[start..at]);
                    start = at + 1;
                }
                _ => {}
            },
        }
    }
    parts.push(&text[start..]);
    parts
}

fn without_comments(text: &str) -> Result<String, Error> {
    let mut out = String::with_capacity(text.len());
    let mut quote = None;
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        match quote {
            Some(open) if next == open => quote = None,
            Some(_) => {}
            None if next == '"' || next == '\'' => quote = Some(next),
            None => {
                if let Some(after) = rest.strip_prefix("/*") {
                    let end = after
                        .find("*/")
                        .ok_or(Error::Unsupported("unfinished CSS comment"))?;
                    rest = &after[end + 2..];
                    out.push(' ');
                    continue;
                }
                if let Some(after) = rest
                    .strip_prefix("<!--")
                    .or_else(|| rest.strip_prefix("-->"))
                {
                    rest = after;
                    continue;
                }
            }
        }
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
    Ok(out)
}

/// The position of the first of `stops` outside quotes, with the byte found.
fn find_outside_quotes(text: &str, stops: &[u8]) -> Option<(usize, u8)> {
    let mut quote = None;
    for (at, byte) in text.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if stops.contains(&byte) => return Some((at, byte)),
            None => {}
        }
    }
    None
}

const BROKEN: Error = Error::Unsupported("the style sheet cannot be checked");

/// The rest after the braces that open at the start of `text`.
fn after_braces(text: &str) -> Result<&str, Error> {
    let mut depth = 0_u32;
    let mut rest = text;
    loop {
        let (at, byte) = find_outside_quotes(rest, b"{}").ok_or(BROKEN)?;
        rest = &rest[at + 1..];
        if byte == b'{' {
            depth += 1;
        } else {
            depth = depth.checked_sub(1).ok_or(BROKEN)?;
            if depth == 0 {
                return Ok(rest);
            }
        }
    }
}

impl Sheet {
    /// Add the rules of one `<style>` element.
    pub fn read(&mut self, text: &str, total: &mut usize) -> Result<(), Error> {
        *total += text.len();
        if *total > MAX_BYTES {
            return Err(Error::Resource("over 1 MiB of CSS"));
        }
        let text = without_comments(text)?;
        if text.contains('\\') {
            return Err(Error::Unsupported("escaped CSS cannot be checked"));
        }
        let mut rest = text.trim_start();
        while !rest.is_empty() {
            if let Some(at_rule) = rest.strip_prefix('@') {
                let name: String = at_rule
                    .chars()
                    .take_while(|c| c.is_ascii_alphabetic() || *c == '-')
                    .collect::<String>()
                    .to_ascii_lowercase();
                match name.as_str() {
                    "charset" => {}
                    "import" => self.imports = true,
                    "font-face" => self.font_faces = true,
                    _ if name.ends_with("keyframes") => self.animated = true,
                    _ => self.unsupported = true,
                }
                let (end, byte) = find_outside_quotes(at_rule, b";{}").ok_or(BROKEN)?;
                rest = match byte {
                    b';' => &at_rule[end + 1..],
                    b'{' => {
                        let after = after_braces(&at_rule[end..])?;
                        self.note_unread(&at_rule[end + 1..at_rule.len() - after.len()]);
                        after
                    }
                    _ => return Err(BROKEN),
                };
            } else {
                let (open, byte) = find_outside_quotes(rest, b"{}").ok_or(BROKEN)?;
                if byte != b'{' {
                    return Err(BROKEN);
                }
                let prelude = &rest[..open];
                let body = &rest[open + 1..];
                let (close, byte) = find_outside_quotes(body, b"{}").ok_or(BROKEN)?;
                if byte != b'}' {
                    return Err(BROKEN);
                }
                self.rule(prelude, &body[..close])?;
                rest = &body[close + 1..];
            }
            rest = rest.trim_start();
        }
        Ok(())
    }

    fn rule(&mut self, prelude: &str, body: &str) -> Result<(), Error> {
        let declarations = declarations(body);
        self.declarations += declarations.len();
        if self.declarations > MAX_DECLARATIONS {
            return Err(Error::Resource("too many CSS declarations"));
        }
        for (name, value) in &declarations {
            self.animated |= animating(name);
            self.unsupported |= unsupported_declaration(name, value);
        }
        let block = self.blocks.len();
        self.blocks.push(declarations);
        for selector in split_outside_quotes(prelude, b',') {
            let (selector, walks) = self.selector(selector.trim())?;
            if self.rules.len() >= MAX_RULES {
                return Err(Error::Resource("too many CSS rules"));
            }
            self.rules.push(Rule {
                selector,
                walks,
                block,
            });
        }
        Ok(())
    }

    /// Note what the selectors inside an at-rule's block depend on. Its rules
    /// are not applied here, but a browser may apply them.
    fn note_unread(&mut self, block: &str) {
        let mut rest = block;
        while let Some((at, byte)) = find_outside_quotes(rest, b"{};") {
            let prelude = rest[..at].trim();
            if byte == b'{' && !prelude.starts_with('@') {
                self.note(prelude);
            }
            rest = &rest[at + 1..];
        }
    }

    /// Note what the matches of a selector depend on.
    fn note(&mut self, selector: &str) {
        if selector.contains('[') {
            self.value_dependent = true;
        }
        // Combinators and colons inside brackets or quotes are only text.
        let (mut quote, mut depth) = (None, 0_u32);
        let bare: String = selector
            .chars()
            .filter(|&c| {
                match (quote, c) {
                    (Some(open), _) if c == open => quote = None,
                    (Some(_), _) => {}
                    (None, '"' | '\'') => quote = Some(c),
                    (None, '[') => depth += 1,
                    (None, ']') => depth = depth.saturating_sub(1),
                    (None, _) => return depth == 0,
                }
                false
            })
            .collect();
        self.positional |= bare.contains(['+', '~']);
        for (at, _) in bare.match_indices(':') {
            let pseudo: String = bare[at + 1..]
                .chars()
                .take_while(|c| c.is_ascii_alphabetic() || *c == '-')
                .collect();
            // A second colon starts a pseudo-element, read on its own turn.
            self.positional |= !pseudo.is_empty() && !UNMOVABLE_PSEUDO.contains(&pseudo.as_str());
        }
    }

    fn selector(&mut self, text: &str) -> Result<(Selector, u32), Error> {
        self.note(text);
        if text.contains('~') {
            self.unsupported = true;
        }
        let spaced = text.replace(['>', '+', '~'], " ");
        let parts: Vec<&str> = spaced.split_ascii_whitespace().collect();
        let walks = parts.len().saturating_sub(1);
        if walks > MAX_COMBINATORS {
            return Err(Error::Resource("a CSS selector has too many levels"));
        }
        for (at, _) in text.match_indices(':') {
            let pseudo: String = text[at + 1..]
                .chars()
                .take_while(|c| c.is_ascii_alphabetic() || *c == '-')
                .collect();
            // Only those that a still picture never matches, and the one the
            // renderer does match.
            self.unsupported |= !matches!(
                pseudo.as_str(),
                "first-child" | "hover" | "focus" | "active" | "visited" | "link"
            );
        }
        let last = parts.last().copied().unwrap_or_default();
        // Attribute and pseudo parts are not matched: the rule then applies to
        // more elements here than in the renderer.
        let last = last.split(['[', ':']).next().unwrap_or_default();
        let mut selector = Selector::default();
        let mut start = 0;
        for at in (0..=last.len()).filter(|&at| {
            at == last.len() || (at > 0 && matches!(last.as_bytes()[at], b'.' | b'#'))
        }) {
            let piece = &last[start..at];
            start = at;
            if let Some(class) = piece.strip_prefix('.') {
                selector.classes.push(class.to_string());
            } else if let Some(id) = piece.strip_prefix('#') {
                selector.ids.push(id.to_string());
            } else if !piece.is_empty() && piece != "*" {
                selector.tag = Some(piece.to_string());
            }
        }
        Ok((selector, walks as u32))
    }
}

impl Selector {
    pub fn matches(&self, tag: &str, id: Option<&str>, classes: &str) -> bool {
        self.tag.as_deref().is_none_or(|t| t == tag)
            && self.ids.iter().all(|wanted| Some(wanted.as_str()) == id)
            && self.classes.iter().all(|wanted| {
                classes
                    .split_ascii_whitespace()
                    .any(|class| class == wanted)
            })
    }
}
