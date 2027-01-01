//! Everything checked before the renderer sees a document.
//!
//! The renderer overflows its stack on deep nesting and long reference chains,
//! and it converts a pattern, clip path, mask or marker again for every
//! element or path point that uses it. So a document is scanned without
//! recursion, and the total work its references expand into is bounded.

use std::collections::HashMap;

use roxmltree::{Document, Node, ParsingOptions};

use super::Error;
use super::css::{self, Sheet};

/// Largest file read, compressed or not.
pub const MAX_FILE_BYTES: usize = 16 << 20;
pub(super) const MAX_DEPTH: u32 = 128;
const MAX_NODES: usize = 1_000_000;
const MAX_ELEMENTS: usize = 200_000;
const MAX_ELEMENT_ATTRIBUTES: usize = 1_000;
const MAX_ATTRIBUTES: usize = 1_000_000;
const MAX_NAMESPACES: usize = 1_000;
const MAX_REFERENCES: usize = 1_000_000;
const MAX_CHAIN: u32 = 32;
const MAX_FILTERS: usize = 256;
const MAX_PRIMITIVES: usize = 64;
/// Elements, plus their attribute text in units of 64 bytes, counted once for
/// every time the renderer converts them.
const MAX_COST: u64 = 2_000_000;
/// Laying out text is the slowest part of reading a document.
const MAX_CHARS: u64 = 50_000;
const MAX_DATA: u64 = 64 << 20;
const MAX_TEXT_PATH: u64 = 20_000_000;
const MAX_MATCHING: u64 = 50_000_000;
const MAX_SIDE: f64 = 1_000_000.;

pub(super) const SVG_NS: &str = "http://www.w3.org/2000/svg";
pub(super) const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
pub(super) const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";
const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";

/// What the guard learned about a document.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// Intrinsic size in pixels at 96 dpi, when the document has one.
    pub size: Option<(f64, f64)>,
    pub view_box: Option<[f64; 4]>,
    /// Scripts, event handlers or script links.
    pub scripted: bool,
    /// Animation elements or CSS animation.
    pub animated: bool,
    /// Refers to a file or address outside itself (a plain link does not
    /// count).
    pub external: bool,
    /// Draws text.
    pub text: bool,
    /// Declares a font of its own.
    pub font_faces: bool,
    /// Why the renderer would draw it differently than a browser.
    pub unsupported: Option<&'static str>,
    /// A style sheet matches on attribute values.
    pub value_dependent: bool,
    /// A style sheet moves or scales elements.
    pub css_transforms: bool,
    /// A style sheet from outside the document applies to it.
    pub external_style: bool,
    /// A style sheet depends on what is beside or inside an element.
    pub positional_style: bool,
    /// The layout may depend on white space between elements.
    pub significant_space: bool,
    /// Carries a Content Credential.
    pub credentials: bool,
}

/// The element a Content Credential (C2PA) is stored in. It signs the
/// document as it is, so it is never carried into a rewritten one.
pub(super) fn is_credential(node: Node<'_, '_>) -> bool {
    node.is_element()
        && node.tag_name().namespace() == Some("http://c2pa.org/manifest")
        && node.tag_name().name() == "manifest"
}

/// Run every check. Returns the text to parse, with an external DOCTYPE
/// blanked, and what was learned.
pub(super) fn check(text: &str) -> Result<(String, Facts), Error> {
    let lexed = scan(text)?;
    let mut parse_text = text.to_string();
    if let Some(doctype) = lexed.doctype {
        let spaces = " ".repeat(doctype.len());
        parse_text.replace_range(doctype, &spaces);
    }
    let document = parse(&parse_text)?;
    let mut facts = analyze(&document, lexed.depth)?;
    facts.external |= lexed.style_sheet_link;
    facts.external_style |= lexed.style_sheet_link;
    Ok((parse_text, facts))
}

pub(super) fn parse(text: &str) -> Result<Document<'_>, Error> {
    Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_NODES as u32,
            entity_resolver: None,
        },
    )
    .map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => Error::Resource("too many XML nodes"),
        _ => Error::Invalid("the document is not well-formed XML"),
    })
}

struct Lexed {
    doctype: Option<std::ops::Range<usize>>,
    depth: u32,
    style_sheet_link: bool,
}

/// A flat pass over the markup, so that the XML parser only ever sees a
/// document whose shape is bounded.
fn scan(text: &str) -> Result<Lexed, Error> {
    let broken = || Error::Invalid("the document is not well-formed XML");
    let data = text.as_bytes();
    let after = |from: usize, end: &str| {
        text.get(from..)
            .and_then(|rest| rest.find(end))
            .map(|at| from + at + end.len())
            .ok_or_else(broken)
    };
    let mut lexed = Lexed {
        doctype: None,
        depth: 0,
        style_sheet_link: false,
    };
    let (mut depth, mut elements, mut nodes) = (0_u32, 0_usize, 0_usize);
    let (mut attributes, mut namespaces) = (0_usize, 0_usize);
    let mut at = 0;
    while let Some(found) = text[at..].find('<') {
        at += found;
        nodes += 2;
        if nodes > MAX_NODES {
            return Err(Error::Resource("too many XML nodes"));
        }
        let rest = &text[at..];
        if rest.starts_with("<!--") {
            at = after(at + 4, "-->")?;
        } else if rest.starts_with("<![CDATA[") {
            at = after(at + 9, "]]>")?;
        } else if rest.starts_with("<?") {
            let end = after(at + 2, "?>")?;
            let instruction = &text[at..end];
            lexed.style_sheet_link |= instruction.starts_with("<?xml-stylesheet");
            if instruction.starts_with("<?xml ") {
                check_encoding(instruction, text)?;
            }
            at = end;
        } else if rest.starts_with("<!DOCTYPE") {
            if lexed.doctype.is_some() || elements > 0 {
                return Err(broken());
            }
            let mut quote = None;
            let mut end = at + 9;
            loop {
                let byte = *data.get(end).ok_or_else(broken)?;
                match quote {
                    Some(open) if byte == open => quote = None,
                    Some(_) => {}
                    None => match byte {
                        b'"' | b'\'' => quote = Some(byte),
                        b'[' => {
                            return Err(Error::Invalid(
                                "a DTD with its own declarations is not supported",
                            ));
                        }
                        b'>' => break,
                        _ => {}
                    },
                }
                end += 1;
            }
            lexed.doctype = Some(at..end + 1);
            at = end + 1;
        } else if rest.starts_with("<!") {
            return Err(broken());
        } else if rest.starts_with("</") {
            depth = depth.checked_sub(1).ok_or_else(broken)?;
            at = after(at + 2, ">")?;
        } else {
            elements += 1;
            if elements > MAX_ELEMENTS {
                return Err(Error::Resource("too many elements"));
            }
            let mut quote = None;
            let mut end = at + 1;
            let mut own = 0_usize;
            let self_closing = loop {
                let byte = *data.get(end).ok_or_else(broken)?;
                match quote {
                    Some(open) if byte == open => quote = None,
                    Some(_) => {}
                    None => match byte {
                        b'"' | b'\'' => quote = Some(byte),
                        b'=' => {
                            own += 1;
                            let name = text[..end].trim_end();
                            let start = name
                                .rfind(|c: char| c.is_ascii_whitespace())
                                .map_or(0, |space| space + 1);
                            if name[start..].starts_with("xmlns") {
                                namespaces += 1;
                            }
                        }
                        b'<' => return Err(broken()),
                        b'>' => break data[end - 1] == b'/',
                        _ => {}
                    },
                }
                end += 1;
            };
            attributes += own;
            if own > MAX_ELEMENT_ATTRIBUTES || attributes > MAX_ATTRIBUTES {
                return Err(Error::Resource("too many attributes"));
            }
            if namespaces > MAX_NAMESPACES {
                return Err(Error::Resource("too many namespace declarations"));
            }
            lexed.depth = lexed.depth.max(depth + 1);
            if !self_closing {
                depth += 1;
            }
            if lexed.depth > MAX_DEPTH {
                return Err(Error::Resource("elements are nested too deeply"));
            }
            at = end + 1;
        }
    }
    Ok(lexed)
}

fn check_encoding(declaration: &str, text: &str) -> Result<(), Error> {
    let Some((_, rest)) = declaration.split_once("encoding") else {
        return Ok(());
    };
    let encoding = rest
        .trim_start_matches([' ', '\t', '\r', '\n', '=', '"', '\''])
        .split(['"', '\''])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(encoding.as_str(), "utf-8" | "us-ascii" | "ascii") || text.is_ascii() {
        Ok(())
    } else {
        Err(Error::Unsupported("only UTF-8 SVG is supported"))
    }
}

/// Whether an element is one the renderer reads.
pub(super) fn is_svg(node: Node<'_, '_>) -> bool {
    node.is_element() && matches!(node.tag_name().namespace(), None | Some(SVG_NS))
}

/// The `href` of an element: plain, or else XLink.
pub(super) fn href<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    let find = |namespace: Option<&str>| {
        node.attributes()
            .find(|a| a.name() == "href" && a.namespace() == namespace)
    };
    find(None)
        .or_else(|| find(Some(XLINK_NS)))
        .map(|a| a.value())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// `use`: the target is copied where it is named.
    Copy,
    /// The target is converted once for this element.
    Once,
    /// Text laid along the target.
    TextPath,
    /// Fill or stroke: inherited by every shape below.
    Paint,
    /// Inherited by every path point below.
    Marker,
}

/// What converting an element and everything it pulls in costs.
#[derive(Debug, Clone, Copy, Default)]
struct Measure {
    cost: u64,
    shapes: u64,
    vertices: u64,
    /// Characters of text drawn.
    chars: u64,
    /// Characters written, drawn here or not.
    written: u64,
    data: u64,
    text_path: u64,
    depth: u32,
    chain: u32,
}

impl Measure {
    /// A child, or with `reference` the copy a `use` makes.
    fn include(&mut self, other: Self, reference: bool) {
        self.cost = self.cost.saturating_add(other.cost);
        self.shapes = self.shapes.saturating_add(other.shapes);
        self.vertices = self.vertices.saturating_add(other.vertices);
        self.chars = self.chars.saturating_add(other.chars);
        self.written = self.written.saturating_add(other.written);
        self.data = self.data.saturating_add(other.data);
        self.text_path = self.text_path.saturating_add(other.text_path);
        self.depth = self.depth.max(other.depth + 1);
        self.chain = self.chain.max(other.chain + u32::from(reference));
    }

    /// A resource converted `times` times.
    fn convert(&mut self, other: Self, times: u64) {
        if times == 0 {
            return;
        }
        let times_of = |value: u64| value.saturating_mul(times);
        self.cost = self.cost.saturating_add(times_of(other.cost));
        self.data = self.data.saturating_add(times_of(other.data));
        self.text_path = self.text_path.saturating_add(times_of(other.text_path));
        self.chain = self.chain.max(other.chain + 1);
    }

    fn check(&self) -> Result<(), Error> {
        let over = if self.depth > MAX_DEPTH {
            "elements are nested too deeply"
        } else if self.chain > MAX_CHAIN {
            "a chain of references is too long"
        } else if self.cost > MAX_COST {
            "references expand into too many elements"
        } else if self.chars > MAX_CHARS {
            "too much text"
        } else if self.data > MAX_DATA {
            "embedded data is used too many times"
        } else if self.text_path > MAX_TEXT_PATH {
            "too much text along paths"
        } else {
            return Ok(());
        };
        Err(Error::Resource(over))
    }
}

#[derive(Default)]
struct Element {
    children: Vec<usize>,
    references: Vec<(Use, usize)>,
    own: Measure,
    /// A `tref`.
    draws_text_of_target: bool,
}

/// The ids named by `url(...)` in `value`, and whether it names anything else.
fn urls<'a>(value: &'a str, ids: &mut Vec<&'a str>, facts: &mut Facts) {
    let mut rest = value;
    while let Some(at) = rest.find("url(") {
        rest = rest[at + 4..].trim_start();
        let target = rest.trim_start_matches(['"', '\'']).trim_start();
        if let Some(id) = target.strip_prefix('#') {
            let end = id.find([')', '"', '\'']).unwrap_or(id.len());
            ids.push(id[..end].trim_end());
        } else if target.starts_with("data:") {
            facts.unsupported = Some("data in a url() value is not drawn");
        } else {
            facts.external = true;
        }
    }
}

/// Note the resources a property of an element names. Paint and markers are
/// not used inside a clip path.
fn references<'a>(
    property: &str,
    value: &'a str,
    in_clip: bool,
    named: &mut Vec<(Use, &'a str)>,
    facts: &mut Facts,
) {
    let mut found = Vec::new();
    urls(value, &mut found, facts);
    if let Some(kind) = property_use(property)
        && !(in_clip && matches!(kind, Use::Paint | Use::Marker))
    {
        named.extend(found.into_iter().map(|id| (kind, id)));
    }
}

/// Which kind of use a property makes of the resources it names.
fn property_use(name: &str) -> Option<Use> {
    match name {
        "fill" | "stroke" => Some(Use::Paint),
        "marker" | "marker-start" | "marker-mid" | "marker-end" => Some(Use::Marker),
        "clip-path" | "mask" | "filter" => Some(Use::Once),
        _ => None,
    }
}

fn scripted_link(value: &str) -> bool {
    let start: String = value
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
        .take(11)
        .collect::<String>()
        .to_ascii_lowercase();
    start.starts_with("javascript:") || start.starts_with("vbscript:")
}

/// Elements the renderer draws or reads.
fn renderable(name: &str) -> bool {
    matches!(
        name,
        "svg"
            | "g"
            | "defs"
            | "symbol"
            | "use"
            | "switch"
            | "a"
            | "title"
            | "desc"
            | "metadata"
            | "style"
            | "script"
            | "view"
            | "cursor"
            | "path"
            | "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "polyline"
            | "polygon"
            | "text"
            | "tspan"
            | "textPath"
            | "tref"
            | "image"
            | "clipPath"
            | "mask"
            | "pattern"
            | "marker"
            | "linearGradient"
            | "radialGradient"
            | "stop"
            | "filter"
            | "feBlend"
            | "feColorMatrix"
            | "feComponentTransfer"
            | "feComposite"
            | "feConvolveMatrix"
            | "feDiffuseLighting"
            | "feDisplacementMap"
            | "feDistantLight"
            | "feDropShadow"
            | "feFlood"
            | "feFuncA"
            | "feFuncB"
            | "feFuncG"
            | "feFuncR"
            | "feGaussianBlur"
            | "feImage"
            | "feMerge"
            | "feMergeNode"
            | "feMorphology"
            | "feOffset"
            | "fePointLight"
            | "feSpecularLighting"
            | "feSpotLight"
            | "feTile"
            | "feTurbulence"
            | "animate"
            | "animateColor"
            | "animateMotion"
            | "animateTransform"
            | "set"
            | "discard"
            | "mpath"
    )
}

/// Whether browsers meet `requiredExtensions`: every extension named, and they
/// have only these two.
fn in_browsers(extensions: &str) -> bool {
    let mut named = extensions.split_ascii_whitespace().peekable();
    named.peek().is_some() && named.all(|name| name == XHTML_NS || name == MATHML_NS)
}

/// An upper bound of the numbers in a path or point list.
fn numbers(value: &str) -> u64 {
    let mut count = 0;
    let mut digit = false;
    for byte in value.bytes() {
        let now = byte.is_ascii_digit();
        if (now && !digit) || matches!(byte, b'.' | b'-' | b'+' | b'z' | b'Z') {
            count += 1;
        }
        digit = now;
    }
    count
}

fn analyze(document: &Document<'_>, depth: u32) -> Result<Facts, Error> {
    let root = document.root_element();
    if root.tag_name().name() != "svg" || !is_svg(root) {
        return Err(Error::Invalid("the root element is not svg"));
    }
    let mut facts = Facts::default();
    size(root, &mut facts);

    // Every element, in document order.
    let nodes: Vec<Node<'_, '_>> = document.descendants().filter(Node::is_element).collect();
    let index: HashMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (node.id(), at))
        .collect();
    let mut elements: Vec<Element> = Vec::new();
    elements.resize_with(nodes.len(), Element::default);
    // Every element an id names; with a duplicate, any of them may be used.
    let mut ids: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut sheet = Sheet::default();
    let mut css_bytes = 0;
    let mut filters = 0;
    for (at, node) in nodes.iter().enumerate() {
        if let Some(parent) = node.parent_element() {
            elements[index[&parent.id()]].children.push(at);
        }
        for attribute in node.attributes() {
            if attribute.name() == "id" && matches!(attribute.namespace(), None | Some(XML_NS)) {
                ids.entry(attribute.value()).or_default().push(at);
            }
        }
        if node.tag_name().name() == "style" {
            let text: String = node
                .children()
                .filter(Node::is_text)
                .filter_map(|child| child.text())
                .collect();
            sheet.read(&text, &mut css_bytes)?;
        }
        if node.tag_name().name() == "filter" {
            filters += 1;
            if node.children().filter(Node::is_element).count() > MAX_PRIMITIVES {
                return Err(Error::Resource("a filter has too many primitives"));
            }
        }
    }
    if filters > MAX_FILTERS {
        return Err(Error::Resource("too many filters"));
    }
    facts.animated |= sheet.animated;
    facts.external |= sheet.imports;
    facts.external_style |= sheet.imports;
    facts.positional_style |= sheet.positional;
    facts.font_faces |= sheet.font_faces;
    facts.value_dependent |= sheet.value_dependent;
    if sheet.unsupported {
        facts.unsupported = Some("the style sheet uses features the renderer does not have");
    }
    let matching = sheet.rules.len() + sheet.declarations;
    if (nodes.len() as u64).saturating_mul(matching as u64) > MAX_MATCHING {
        return Err(Error::Resource("too many CSS rules for this many elements"));
    }
    for block in &sheet.blocks {
        for (name, value) in block {
            facts.significant_space |= name == "white-space";
            facts.css_transforms |= name == "transform";
            // Unused rules are checked for what they refer to as well.
            urls(value, &mut Vec::new(), &mut facts);
        }
    }

    // What each element refers to.
    // Whether an element and its ancestors are ignored, clip or text.
    #[derive(Clone, Copy, Default)]
    struct Context {
        ignored: bool,
        clip: bool,
        text: bool,
    }
    let mut contexts = vec![Context::default(); nodes.len()];
    let mut references_left = MAX_REFERENCES;
    for (at, node) in nodes.iter().enumerate() {
        let inherited = node
            .parent_element()
            .map_or_else(Context::default, |p| contexts[index[&p.id()]]);
        let name = node.tag_name().name();
        let svg = is_svg(*node);
        facts.scripted |= name == "script";
        facts.credentials |= is_credential(*node);
        // Browsers load an XHTML style sheet link inside a drawing too.
        if name == "link"
            && node.tag_name().namespace() == Some(XHTML_NS)
            && node.attribute("rel").is_some_and(|rel| {
                rel.split_ascii_whitespace()
                    .any(|kind| kind.eq_ignore_ascii_case("stylesheet"))
            })
        {
            facts.external = true;
            facts.external_style = true;
        }
        for attribute in node.attributes() {
            let attribute_name = attribute.name();
            facts.scripted |= (attribute.namespace().is_none()
                && attribute_name.len() > 2
                && attribute_name.starts_with("on"))
                || (matches!(attribute_name, "href" | "values" | "from" | "to")
                    && attribute.value().split(';').any(scripted_link));
        }
        let ignored = inherited.ignored || !svg;
        let context = Context {
            ignored: ignored || name == "metadata" || name == "foreignObject",
            clip: inherited.clip || name == "clipPath",
            text: inherited.text || name == "text",
        };
        contexts[at] = context;

        let element = &mut elements[at];
        element.draws_text_of_target = name == "tref";
        element.own.cost = 1;
        element.own.depth = 1;
        let mut bytes = 0_u64;
        for attribute in node.attributes() {
            let value = attribute.value();
            if attribute.name() == "href" && value.trim_start().starts_with("data:") {
                element.own.data = element.own.data.saturating_add(value.len() as u64);
            } else {
                bytes += value.len() as u64;
            }
        }
        element.own.cost += bytes / 64;
        // The renderer never reads an element of another vocabulary.
        if !svg {
            continue;
        }
        if !ignored {
            let extensions = node.attribute("requiredExtensions");
            // The renderer hides every element that requires an extension;
            // browsers only hide those they do not have.
            if extensions.is_some_and(in_browsers) {
                facts.unsupported = Some("content that browsers draw and the renderer hides");
            } else if name == "foreignObject" && extensions.is_none() {
                facts.unsupported = Some("foreignObject is not drawn");
            } else if name != "foreignObject" && !renderable(name) {
                facts.unsupported = Some("an element the renderer does not draw");
            }
        }
        // Even inside an ignored element, a `use` can reach this one, so its
        // text, shapes and references are counted.
        facts.animated |= matches!(
            name,
            "animate" | "animateColor" | "animateMotion" | "animateTransform" | "set" | "discard"
        );
        facts.significant_space |= node.attribute((XML_NS, "space")) == Some("preserve");
        let written = node
            .children()
            .filter(Node::is_text)
            .filter_map(|child| child.text())
            .map(|text| text.chars().count() as u64)
            .sum::<u64>();
        element.own.cost += written / 16;
        element.own.written = written;
        if context.text {
            facts.text = true;
            element.own.chars = written;
        }
        element.own.shapes = u64::from(matches!(
            name,
            "path"
                | "rect"
                | "circle"
                | "ellipse"
                | "line"
                | "polyline"
                | "polygon"
                | "text"
                | "tspan"
                | "textPath"
                | "tref"
        ));
        // An arc becomes up to four curves, each with its own point.
        element.own.vertices = match name {
            "path" => node
                .attribute("d")
                .map_or(0, |d| numbers(d).saturating_mul(4)),
            "polyline" | "polygon" => node.attribute("points").map_or(0, numbers),
            "rect" | "circle" | "ellipse" => 16,
            "line" => 2,
            _ => 0,
        };

        let mut named: Vec<(Use, &str)> = Vec::new();
        for attribute in node.attributes() {
            if attribute.namespace().is_some() {
                continue;
            }
            if attribute.name() == "style" {
                continue;
            }
            references(
                attribute.name(),
                attribute.value(),
                context.clip,
                &mut named,
                &mut facts,
            );
            if attribute.name() == "vector-effect" && attribute.value().contains("non-scaling") {
                facts.unsupported = Some("non-scaling strokes are not drawn");
            }
        }
        let style = node.attribute("style").map(css::declarations);
        for (property, value) in style.iter().flatten() {
            facts.animated |= css::animating(property);
            facts.significant_space |= property == "white-space";
            if css::unsupported_declaration(property, value) {
                facts.unsupported = Some("a style the renderer does not apply");
            }
            references(property, value, context.clip, &mut named, &mut facts);
        }
        let class = node.attribute("class").unwrap_or_default();
        let id = node.attribute("id");
        let mut applied = vec![false; sheet.blocks.len()];
        for rule in &sheet.rules {
            if !applied[rule.block] && rule.selector.matches(name, id, class) {
                applied[rule.block] = true;
                for (property, value) in &sheet.blocks[rule.block] {
                    references(property, value, context.clip, &mut named, &mut facts);
                }
            }
        }
        if let Some(target) = href(*node) {
            let target = target.trim();
            if let Some(id) = target.strip_prefix('#') {
                let kind = match name {
                    "use" | "tref" => Some(Use::Copy),
                    "textPath" => Some(Use::TextPath),
                    "linearGradient" | "radialGradient" | "pattern" | "filter" | "feImage"
                    | "mpath" => Some(Use::Once),
                    _ => None,
                };
                named.extend(kind.map(|kind| (kind, id)));
            } else if !target.starts_with("data:") && name != "a" && !target.is_empty() {
                facts.external = true;
            }
        }
        named.sort_unstable_by_key(|&(kind, id)| (kind as u8, id));
        named.dedup();
        for (kind, id) in named {
            for &target in ids.get(id).into_iter().flatten() {
                element.references.push((kind, target));
                references_left = references_left
                    .checked_sub(1)
                    .ok_or(Error::Resource("too many references"))?;
            }
        }
    }

    let total = measure(&elements)?;
    // The renderer matches every rule against every element it converts.
    let per_element = sheet
        .rules
        .iter()
        .map(|rule| u64::from(depth).saturating_pow(rule.walks))
        .fold(sheet.declarations as u64, u64::saturating_add);
    if total.cost.saturating_mul(per_element) > MAX_MATCHING {
        return Err(Error::Resource("the style sheet is too costly to apply"));
    }
    Ok(facts)
}

/// Sum the references from the root without recursion, refusing loops.
fn measure(elements: &[Element]) -> Result<Measure, Error> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        Done,
    }
    let mut state = vec![State::New; elements.len()];
    let mut measures = vec![Measure::default(); elements.len()];
    // (element, stage): 0 opens it, 1 sums its contents, 2 its resources.
    let mut stack = vec![(0_usize, 0_u8)];
    while let Some((at, stage)) = stack.pop() {
        let element = &elements[at];
        match stage {
            0 => match state[at] {
                State::Done => {}
                State::Open => return Err(Error::Resource("references form a loop")),
                State::New => {
                    state[at] = State::Open;
                    stack.push((at, 1));
                    stack.extend(element.children.iter().map(|&child| (child, 0)));
                    stack.extend(
                        element
                            .references
                            .iter()
                            .filter(|(kind, _)| *kind == Use::Copy)
                            .map(|&(_, target)| (target, 0)),
                    );
                }
            },
            1 => {
                let mut total = element.own;
                for &child in &element.children {
                    total.include(measures[child], false);
                }
                for &(kind, target) in &element.references {
                    if kind == Use::Copy {
                        total.include(measures[target], true);
                        if element.draws_text_of_target {
                            total.chars = total.chars.saturating_add(measures[target].written);
                        }
                    }
                }
                total.check()?;
                measures[at] = total;
                stack.push((at, 2));
                stack.extend(
                    element
                        .references
                        .iter()
                        .filter(|(kind, _)| match kind {
                            Use::Copy => false,
                            Use::Paint => total.shapes > 0,
                            Use::Marker => total.vertices > 0,
                            Use::Once | Use::TextPath => true,
                        })
                        .map(|&(_, target)| (target, 0)),
                );
            }
            _ => {
                let base = measures[at];
                let mut total = base;
                for &(kind, target) in &element.references {
                    let other = measures[target];
                    match kind {
                        Use::Copy => {}
                        Use::Paint => total.convert(other, base.shapes),
                        Use::Marker => total.convert(other, base.vertices),
                        Use::Once => total.convert(other, 1),
                        Use::TextPath => {
                            total.convert(other, 1);
                            total.text_path = total
                                .text_path
                                .saturating_add(base.chars.saturating_mul(other.vertices));
                        }
                    }
                }
                total.check()?;
                measures[at] = total;
                state[at] = State::Done;
            }
        }
    }
    Ok(measures.first().copied().unwrap_or_default())
}

/// A length in pixels at 96 dpi; `None` for a percentage or an unknown unit.
pub(super) fn length(value: &str) -> Option<f64> {
    let value = value.trim();
    let split = value
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_alphabetic())
        .last()
        .map_or(value.len(), |(at, _)| at);
    let (number, unit) = value.split_at(split);
    let scale = match unit {
        "" | "px" => 1.,
        "pt" => 96. / 72.,
        "pc" => 16.,
        "mm" => 96. / 25.4,
        "cm" => 96. / 2.54,
        "in" => 96.,
        "Q" => 96. / 101.6,
        "em" => 12.,
        "ex" => 6.,
        _ => return None,
    };
    let number: f64 = number.parse().ok()?;
    Some(number * scale)
}

fn size(root: Node<'_, '_>, facts: &mut Facts) {
    let view_box = root.attribute("viewBox").and_then(|value| {
        let numbers: Vec<f64> = value
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().ok())
            .collect::<Option<_>>()?;
        let numbers: [f64; 4] = numbers.try_into().ok()?;
        (numbers.iter().all(|n| n.is_finite()) && numbers[2] > 0. && numbers[3] > 0.)
            .then_some(numbers)
    });
    facts.view_box = view_box;
    let side = |name| root.attribute(name).and_then(length);
    let size = match (side("width"), side("height"), view_box) {
        (Some(w), Some(h), _) => Some((w, h)),
        (Some(w), None, Some([_, _, vw, vh])) => Some((w, w * vh / vw)),
        (None, Some(h), Some([_, _, vw, vh])) => Some((h * vw / vh, h)),
        (None, None, Some([_, _, vw, vh])) => Some((vw, vh)),
        _ => None,
    };
    facts.size = size.filter(|&(w, h)| {
        [w, h]
            .iter()
            .all(|side| side.is_finite() && *side > 0. && *side <= MAX_SIDE)
    });
}
