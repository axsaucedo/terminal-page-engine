//! The tree construction stage of the HTML standard, section 13.2.6: one function for each insertion mode.
//!
//! A mode returns the token if the standard says "reprocess". Parse errors are not reported.

use super::names::{self as n, Name};
use super::tokenizer::{self, Doctype, State, Tokenizer, normalize};
use super::tree::{Attr, AttrNs, DOCUMENT, Data, NodeId, Ns, Quirks, Tree};
use std::collections::HashSet;
use std::mem::take;

/// Reads a whole page. With scripting on, `noscript` holds only text.
pub fn parse(html: &str, scripting: bool) -> Tree {
    let html = normalize(html);
    let mut builder = Builder::new(&html, scripting);
    builder.run();
    builder.tree
}

/// Reads HTML as it would stand inside an element, such as "td" or "svg path". The nodes are the children of the one returned.
pub fn parse_fragment(html: &str, context: &str, scripting: bool) -> (Tree, NodeId) {
    let html = normalize(html);
    let mut builder = Builder::new(&html, scripting);
    let root = builder.start_fragment(context);
    builder.run();
    (builder.tree, root)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    AfterHead,
    InBody,
    Text,
    InTable,
    InTableText,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

/// A token of the tokenizer with its names as numbers. Text is cut up, because the modes treat its parts differently.
enum Token {
    Doctype(Doctype),
    Start(Tag),
    End(Name),
    Comment(String),
    Instruction(String, String),
    /// Only white space.
    Space(String),
    /// Starts with something else and holds no NUL.
    Text(String),
    Null,
    Eof,
}

struct Tag {
    name: Name,
    attrs: Vec<Attr>,
    self_closing: bool,
}

impl Tag {
    fn new(name: Name) -> Self {
        Tag { name, attrs: Vec::new(), self_closing: false }
    }
}

/// An entry of the stack of open elements, with what is asked about it again and again.
#[derive(Clone, Copy)]
struct Open {
    node: NodeId,
    ns: Ns,
    name: Name,
    special: bool,
    html_integration_point: bool,
    /// Every block start tag asks this, so it is kept and not searched for.
    p_in_button_scope: bool,
}

impl Open {
    /// An HTML element with one of these names.
    fn is(&self, names: &[Name]) -> bool {
        self.ns == Ns::Html && names.contains(&self.name)
    }

    fn is_math_text(&self) -> bool {
        self.ns == Ns::Math && matches!(self.name, n::MI | n::MO | n::MN | n::MS | n::MTEXT)
    }
}

/// Where a node goes: into a parent, before one of its children or at the end.
#[derive(Clone, Copy)]
struct Place {
    parent: NodeId,
    before: Option<NodeId>,
}

/// Where the search for an open element stops.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Default,
    ListItem,
    Button,
    Table,
}

impl Scope {
    fn ends_at(self, open: &Open) -> bool {
        if open.ns != Ns::Html {
            // The special elements of svg and math are the ones that every scope but the one of tables stops at.
            return open.special && self != Scope::Table;
        }
        match open.name {
            n::HTML | n::TABLE | n::TEMPLATE => true,
            n::APPLET | n::CAPTION | n::TD | n::TH | n::MARQUEE | n::OBJECT | n::SELECT => self != Scope::Table,
            n::OL | n::UL => self == Scope::ListItem,
            n::BUTTON => self == Scope::Button,
            _ => false,
        }
    }
}

const HEADINGS: &[Name] = &[n::H1, n::H2, n::H3, n::H4, n::H5, n::H6];
const IMPLIED_END: &[Name] = &[n::DD, n::DT, n::LI, n::OPTGROUP, n::OPTION, n::P, n::RB, n::RP, n::RT, n::RTC];
const TABLE_PARTS: &[Name] = &[n::TABLE, n::TBODY, n::TFOOT, n::THEAD, n::TR];

/// Browsers let no tag open deeper than this, and so do we. Found by asking Chromium.
const MAX_DEPTH: usize = 513;

/// Moving misnested elements can still build a deeper tree, one level for each `<a><div>`. Chromium lets that grow without
/// end. We stop here, because style and layout walk down the tree by recursion.
const MAX_MOVED_DEPTH: usize = 1500;

#[rustfmt::skip] // Long lists of names read better in lines.
fn is_special(ns: Ns, name: Name) -> bool {
    match ns {
        Ns::Svg => matches!(name, n::FOREIGN_OBJECT | n::DESC | n::TITLE),
        Ns::Math => matches!(name, n::MI | n::MO | n::MN | n::MS | n::MTEXT | n::ANNOTATION_XML),
        Ns::Html => matches!(
            name,
            n::ADDRESS | n::APPLET | n::AREA | n::ARTICLE | n::ASIDE | n::BASE | n::BASEFONT | n::BGSOUND
            | n::BLOCKQUOTE | n::BODY | n::BR | n::BUTTON | n::CAPTION | n::CENTER | n::COL | n::COLGROUP
            | n::DD | n::DETAILS | n::DIR | n::DIV | n::DL | n::DT | n::EMBED | n::FIELDSET | n::FIGCAPTION
            | n::FIGURE | n::FOOTER | n::FORM | n::FRAME | n::FRAMESET | n::H1 | n::H2 | n::H3 | n::H4 | n::H5
            | n::H6 | n::HEAD | n::HEADER | n::HGROUP | n::HR | n::HTML | n::IFRAME | n::IMG | n::INPUT
            | n::KEYGEN | n::LI | n::LINK | n::LISTING | n::MAIN | n::MARQUEE | n::MENU | n::META | n::NAV
            | n::NOEMBED | n::NOFRAMES | n::NOSCRIPT | n::OBJECT | n::OL | n::P | n::PARAM | n::PLAINTEXT
            | n::PRE | n::SCRIPT | n::SEARCH | n::SECTION | n::SELECT | n::SOURCE | n::STYLE | n::SUMMARY
            | n::TABLE | n::TBODY | n::TD | n::TEMPLATE | n::TEXTAREA | n::TFOOT | n::TH | n::THEAD | n::TITLE
            | n::TR | n::TRACK | n::UL | n::WBR | n::XMP
        ),
    }
}

fn is_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0C' | '\r' | ' ')
}

/// The start tags that belong into the head wherever they stand.
fn is_head_tag(name: Name) -> bool {
    matches!(
        name,
        n::BASE
            | n::BASEFONT
            | n::BGSOUND
            | n::LINK
            | n::META
            | n::NOFRAMES
            | n::SCRIPT
            | n::STYLE
            | n::TEMPLATE
            | n::TITLE
    )
}

/// The mode a DOCTYPE puts the document into.
fn quirks(doctype: &Doctype) -> Quirks {
    let lower = |id: &Option<String>| id.as_deref().unwrap_or("").to_ascii_lowercase();
    let (public, system) = (lower(&doctype.public), lower(&doctype.system));
    let public_starts = |list: &[&str]| list.iter().any(|start| public.starts_with(&start.to_ascii_lowercase()));
    let html_4_01 = public_starts(&["-//W3C//DTD HTML 4.01 Frameset//", "-//W3C//DTD HTML 4.01 Transitional//"]);
    let quirky = doctype.force_quirks
        || doctype.name.as_deref() != Some("html")
        || ["-//w3o//dtd w3 html strict 3.0//en//", "-/w3c/dtd html 4.0 transitional/en", "html"].contains(&&*public)
        || system == "http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd"
        || public_starts(QUIRKS_PUBLIC_IDS)
        || html_4_01 && system.is_empty();
    if quirky {
        Quirks::Yes
    } else if html_4_01 || public_starts(&["-//W3C//DTD XHTML 1.0 Frameset//", "-//W3C//DTD XHTML 1.0 Transitional//"])
    {
        Quirks::Limited
    } else {
        Quirks::No
    }
}

const QUIRKS_PUBLIC_IDS: &[&str] = &[
    "+//Silmaril//dtd html Pro v0r11 19970101//",
    "-//AS//DTD HTML 3.0 asWedit + extensions//",
    "-//AdvaSoft Ltd//DTD HTML 3.0 asWedit + extensions//",
    "-//IETF//DTD HTML 2.0 Level 1//",
    "-//IETF//DTD HTML 2.0 Level 2//",
    "-//IETF//DTD HTML 2.0 Strict Level 1//",
    "-//IETF//DTD HTML 2.0 Strict Level 2//",
    "-//IETF//DTD HTML 2.0 Strict//",
    "-//IETF//DTD HTML 2.0//",
    "-//IETF//DTD HTML 2.1E//",
    "-//IETF//DTD HTML 3.0//",
    "-//IETF//DTD HTML 3.2 Final//",
    "-//IETF//DTD HTML 3.2//",
    "-//IETF//DTD HTML 3//",
    "-//IETF//DTD HTML Level 0//",
    "-//IETF//DTD HTML Level 1//",
    "-//IETF//DTD HTML Level 2//",
    "-//IETF//DTD HTML Level 3//",
    "-//IETF//DTD HTML Strict Level 0//",
    "-//IETF//DTD HTML Strict Level 1//",
    "-//IETF//DTD HTML Strict Level 2//",
    "-//IETF//DTD HTML Strict Level 3//",
    "-//IETF//DTD HTML Strict//",
    "-//IETF//DTD HTML//",
    "-//Metrius//DTD Metrius Presentational//",
    "-//Microsoft//DTD Internet Explorer 2.0 HTML Strict//",
    "-//Microsoft//DTD Internet Explorer 2.0 HTML//",
    "-//Microsoft//DTD Internet Explorer 2.0 Tables//",
    "-//Microsoft//DTD Internet Explorer 3.0 HTML Strict//",
    "-//Microsoft//DTD Internet Explorer 3.0 HTML//",
    "-//Microsoft//DTD Internet Explorer 3.0 Tables//",
    "-//Netscape Comm. Corp.//DTD HTML//",
    "-//Netscape Comm. Corp.//DTD Strict HTML//",
    "-//O'Reilly and Associates//DTD HTML 2.0//",
    "-//O'Reilly and Associates//DTD HTML Extended 1.0//",
    "-//O'Reilly and Associates//DTD HTML Extended Relaxed 1.0//",
    "-//SQ//DTD HTML 2.0 HoTMetaL + extensions//",
    "-//SoftQuad Software//DTD HoTMetaL PRO 6.0::19990601::extensions to HTML 4.0//",
    "-//SoftQuad//DTD HoTMetaL PRO 4.0::19971010::extensions to HTML 4.0//",
    "-//Spyglass//DTD HTML 2.0 Extended//",
    "-//Sun Microsystems Corp.//DTD HotJava HTML//",
    "-//Sun Microsystems Corp.//DTD HotJava Strict HTML//",
    "-//W3C//DTD HTML 3 1995-03-24//",
    "-//W3C//DTD HTML 3.2 Draft//",
    "-//W3C//DTD HTML 3.2 Final//",
    "-//W3C//DTD HTML 3.2//",
    "-//W3C//DTD HTML 3.2S Draft//",
    "-//W3C//DTD HTML 4.0 Frameset//",
    "-//W3C//DTD HTML 4.0 Transitional//",
    "-//W3C//DTD HTML Experimental 19960712//",
    "-//W3C//DTD HTML Experimental 970421//",
    "-//W3C//DTD W3 HTML//",
    "-//W3O//DTD W3 HTML 3.0//",
    "-//WebTechs//DTD Mozilla HTML 2.0//",
    "-//WebTechs//DTD Mozilla HTML//",
];

fn is_hidden_input(tag: &Tag) -> bool {
    tag.attrs.iter().any(|attr| attr.name == n::TYPE && attr.value.eq_ignore_ascii_case("hidden"))
}

/// Where "clear the stack back to a table context" and its two sisters stop.
const TABLE_CONTEXT: &[Name] = &[n::TABLE, n::TEMPLATE, n::HTML];
const BODY_CONTEXT: &[Name] = &[n::TBODY, n::TFOOT, n::THEAD, n::TEMPLATE, n::HTML];
const ROW_CONTEXT: &[Name] = &[n::TR, n::TEMPLATE, n::HTML];

/// The tags that only mean something inside a table.
fn is_table_tag(name: Name) -> bool {
    matches!(name, n::CAPTION | n::COL | n::COLGROUP | n::TBODY | n::TD | n::TFOOT | n::TH | n::THEAD | n::TR)
}

/// Where only white space counts, it also counts between other characters.
fn only_space(text: &str) -> String {
    text.chars().filter(|&c| is_space(c)).collect()
}

/// The start tags that svg and math do not hold.
#[rustfmt::skip] // Long lists of names read better in lines.
fn breaks_out(tag: &Tag) -> bool {
    match tag.name {
        n::FONT => tag.attrs.iter().any(|attr| matches!(attr.name, n::COLOR | n::FACE | n::SIZE)),
        n::B | n::BIG | n::BLOCKQUOTE | n::BODY | n::BR | n::CENTER | n::CODE | n::DD | n::DIV | n::DL | n::DT
        | n::EM | n::EMBED | n::H1 | n::H2 | n::H3 | n::H4 | n::H5 | n::H6 | n::HEAD | n::HR | n::I | n::IMG
        | n::LI | n::LISTING | n::MENU | n::META | n::NOBR | n::OL | n::P | n::PRE | n::RUBY | n::S | n::SMALL
        | n::SPAN | n::STRONG | n::STRIKE | n::SUB | n::SUP | n::TABLE | n::TT | n::U | n::UL | n::VAR => true,
        _ => false,
    }
}

/// Any name that a page may define itself, which has a hyphen, and these of HTML.
#[rustfmt::skip]
fn takes_shadow_root(name: Name, text: &str) -> bool {
    match name {
        n::ARTICLE | n::ASIDE | n::BLOCKQUOTE | n::BODY | n::DIV | n::FOOTER | n::H1 | n::H2 | n::H3 | n::H4 | n::H5
        | n::H6 | n::HEADER | n::MAIN | n::NAV | n::P | n::SECTION | n::SPAN => true,
        _ => text.contains('-') && !matches!(text, "annotation-xml" | "color-profile" | "font-face" | "font-face-src"
            | "font-face-uri" | "font-face-format" | "font-face-name" | "missing-glyph"),
    }
}

/// The tokenizer makes all names small. These svg names are not.
#[rustfmt::skip]
const SVG_TAGS: &[&str] = &[
    "altGlyph", "altGlyphDef", "altGlyphItem", "animateColor", "animateMotion", "animateTransform", "clipPath",
    "feBlend", "feColorMatrix", "feComponentTransfer", "feComposite", "feConvolveMatrix", "feDiffuseLighting",
    "feDisplacementMap", "feDistantLight", "feDropShadow", "feFlood", "feFuncA", "feFuncB", "feFuncG", "feFuncR",
    "feGaussianBlur", "feImage", "feMerge", "feMergeNode", "feMorphology", "feOffset", "fePointLight",
    "feSpecularLighting", "feSpotLight", "feTile", "feTurbulence", "foreignObject", "glyphRef", "linearGradient",
    "radialGradient", "textPath",
];

#[rustfmt::skip]
const SVG_ATTRIBUTES: &[&str] = &[
    "attributeName", "attributeType", "baseFrequency", "baseProfile", "calcMode", "clipPathUnits",
    "diffuseConstant", "edgeMode", "filterUnits", "glyphRef", "gradientTransform", "gradientUnits", "kernelMatrix",
    "kernelUnitLength", "keyPoints", "keySplines", "keyTimes", "lengthAdjust", "limitingConeAngle", "markerHeight",
    "markerUnits", "markerWidth", "maskContentUnits", "maskUnits", "numOctaves", "pathLength",
    "patternContentUnits", "patternTransform", "patternUnits", "pointsAtX", "pointsAtY", "pointsAtZ",
    "preserveAlpha", "preserveAspectRatio", "primitiveUnits", "refX", "refY", "repeatCount", "repeatDur",
    "requiredExtensions", "requiredFeatures", "specularConstant", "specularExponent", "spreadMethod", "startOffset",
    "stdDeviation", "stitchTiles", "surfaceScale", "systemLanguage", "tableValues", "targetX", "targetY",
    "textLength", "viewBox", "viewTarget", "xChannelSelector", "yChannelSelector", "zoomAndPan",
];

struct Builder<'a> {
    tree: Tree,
    tokens: Tokenizer<'a>,
    scripting: bool,
    mode: Mode,
    /// Where "text" and "in table text" go back to.
    original_mode: Mode,
    template_modes: Vec<Mode>,
    open: Vec<Open>,
    /// How many open HTML elements have each name, to answer "is one open?" without a search through a deep stack.
    open_count: Vec<u32>,
    /// The list of active formatting elements. None is a marker.
    active: Vec<Option<Open>>,
    head: Option<NodeId>,
    form: Option<NodeId>,
    /// The element that a fragment stands in. It is in no tree.
    context: Option<Open>,
    frameset_ok: bool,
    foster_parenting: bool,
    /// A newline right after `pre`, `listing` and `textarea` does not count.
    skip_newline: bool,
    table_text: String,
}

impl<'a> Builder<'a> {
    fn new(html: &'a str, scripting: bool) -> Self {
        Builder {
            tree: Tree::new(),
            tokens: Tokenizer::new(html, State::Data),
            scripting,
            mode: Mode::Initial,
            original_mode: Mode::Initial,
            template_modes: Vec::new(),
            open: Vec::new(),
            open_count: Vec::new(),
            active: Vec::new(),
            head: None,
            form: None,
            context: None,
            frameset_ok: true,
            foster_parenting: false,
            skip_newline: false,
            table_text: String::new(),
        }
    }

    fn run(&mut self) {
        loop {
            self.tokens.foreign = self.adjusted_current().is_some_and(|open| open.ns != Ns::Html);
            let token = self.tokens.next();
            let skip_newline = take(&mut self.skip_newline);
            let token = match token {
                tokenizer::Token::Text(text) => {
                    self.feed_text(text.strip_prefix('\n').filter(|_| skip_newline).unwrap_or(&text));
                    continue;
                }
                tokenizer::Token::Eof => break,
                tokenizer::Token::Doctype(doctype) => Token::Doctype(doctype),
                tokenizer::Token::Start(tag) => {
                    let names = &mut self.tree.names;
                    let mut attr =
                        |(name, value): (String, _)| Attr { ns: AttrNs::None, name: names.add(&name), value };
                    let attrs = tag.attrs.into_iter().map(&mut attr).collect();
                    Token::Start(Tag { name: names.add(&tag.name), attrs, self_closing: tag.self_closing })
                }
                tokenizer::Token::End(tag) => Token::End(self.tree.names.add(&tag.name)),
                tokenizer::Token::Comment(data) => Token::Comment(data),
                tokenizer::Token::Instruction(target, data) => Token::Instruction(target, data),
            };
            self.feed(token);
        }
        self.feed(Token::Eof);
    }

    fn feed_text(&mut self, mut text: &str) {
        while let Some(first) = text.chars().next() {
            let end = match first {
                '\0' => Some(1),
                c if is_space(c) => text.find(|c| !is_space(c)),
                _ => text.find('\0'),
            };
            let (part, rest) = text.split_at(end.unwrap_or(text.len()));
            self.feed(match first {
                '\0' => Token::Null,
                c if is_space(c) => Token::Space(part.to_string()),
                _ => Token::Text(part.to_string()),
            });
            text = rest;
        }
    }

    /// The tree construction dispatcher, until nothing is left to process again.
    fn feed(&mut self, token: Token) {
        let mut next = Some(token);
        while let Some(token) = next {
            next = if self.is_html_content(&token) {
                self.process(self.mode, token)
            } else {
                self.in_foreign_content(token)
            };
        }
    }

    fn is_html_content(&self, token: &Token) -> bool {
        let Some(current) = self.adjusted_current() else { return true };
        let is_text = matches!(token, Token::Space(_) | Token::Text(_) | Token::Null);
        current.ns == Ns::Html
            || matches!(token, Token::Eof)
            || current.is_math_text() && is_text
            || current.html_integration_point && is_text
            || match token {
                Token::Start(tag) => {
                    current.html_integration_point
                        || current.is_math_text() && !matches!(tag.name, n::MGLYPH | n::MALIGNMARK)
                        || (current.ns, current.name, tag.name) == (Ns::Math, n::ANNOTATION_XML, n::SVG)
                }
                _ => false,
            }
    }

    /// "Using the rules for" a mode, which may not be the current one.
    fn process(&mut self, mode: Mode, token: Token) -> Option<Token> {
        match mode {
            Mode::Initial => self.initial(token),
            Mode::BeforeHtml => self.before_html(token),
            Mode::BeforeHead => self.before_head(token),
            Mode::InHead => self.in_head(token),
            Mode::InHeadNoscript => self.in_head_noscript(token),
            Mode::AfterHead => self.after_head(token),
            Mode::InBody => self.in_body(token),
            Mode::Text => self.text(token),
            Mode::InTable => self.in_table(token),
            Mode::InTableText => self.in_table_text(token),
            Mode::InCaption => self.in_caption(token),
            Mode::InColumnGroup => self.in_column_group(token),
            Mode::InTableBody => self.in_table_body(token),
            Mode::InRow => self.in_row(token),
            Mode::InCell => self.in_cell(token),
            Mode::InTemplate => self.in_template(token),
            Mode::AfterBody => self.after_body(token),
            Mode::InFrameset => self.in_frameset(token),
            Mode::AfterFrameset => self.after_frameset(token),
            Mode::AfterAfterBody => self.after_after_body(token),
            Mode::AfterAfterFrameset => self.after_after_frameset(token),
        }
    }

    // The stack of open elements, section 13.2.4.2.

    fn current(&self) -> Option<Open> {
        self.open.last().copied()
    }

    fn adjusted_current(&self) -> Option<Open> {
        if self.open.len() == 1 && self.context.is_some() { self.context } else { self.current() }
    }

    fn current_is(&self, names: &[Name]) -> bool {
        self.current().is_some_and(|open| open.is(names))
    }

    fn describe(&self, node: NodeId) -> Option<Open> {
        let element = self.tree.element(node)?;
        let (ns, name) = (element.ns, element.name);
        let html_integration_point = match ns {
            Ns::Svg => is_special(ns, name),
            Ns::Math if name == n::ANNOTATION_XML => element.attrs.iter().any(|attr| {
                let html = ["text/html", "application/xhtml+xml"];
                attr.name == n::ENCODING && html.iter().any(|h| attr.value.eq_ignore_ascii_case(h))
            }),
            _ => false,
        };
        let special = is_special(ns, name);
        Some(Open { node, ns, name, special, html_integration_point, p_in_button_scope: false })
    }

    fn count(&mut self, open: Open) -> &mut u32 {
        let index = open.name.index();
        if index >= self.open_count.len() {
            self.open_count.resize(index + 1, 0);
        }
        &mut self.open_count[index]
    }

    fn push(&mut self, node: NodeId) {
        self.insert_open(self.open.len(), node);
    }

    fn insert_open(&mut self, index: usize, node: NodeId) {
        if let Some(open) = self.describe(node) {
            self.open.insert(index, open);
            if open.ns == Ns::Html {
                *self.count(open) += 1;
            }
            self.update_p_in_button_scope(index);
        }
    }

    fn update_p_in_button_scope(&mut self, from: usize) {
        for i in from..self.open.len() {
            let above = i > 0 && self.open[i - 1].p_in_button_scope;
            let open = &mut self.open[i];
            open.p_in_button_scope = open.is(&[n::P]) || above && !Scope::Button.ends_at(open);
        }
    }

    fn has_p_in_button_scope(&self) -> bool {
        self.current().is_some_and(|open| open.p_in_button_scope)
    }

    fn remove_open(&mut self, index: usize) {
        let open = self.open.remove(index);
        if open.ns == Ns::Html {
            *self.count(open) -= 1;
        }
        self.update_p_in_button_scope(index);
    }

    fn pop(&mut self) {
        self.remove_open(self.open.len() - 1);
    }

    fn pop_to(&mut self, length: usize) {
        while self.open.len() > length {
            self.pop();
        }
    }

    /// Pops until one of these HTML elements has been popped.
    fn pop_until(&mut self, names: &[Name]) {
        while let Some(open) = self.current() {
            self.pop();
            if open.is(names) {
                break;
            }
        }
    }

    /// Pops until one of these is the current node. The html element always stays.
    fn clear_back_to(&mut self, names: &[Name]) {
        while !self.current_is(names) && self.open.len() > 1 {
            self.pop();
        }
    }

    fn position(&self, node: NodeId) -> Option<usize> {
        self.open.iter().rposition(|open| open.node == node)
    }

    /// Is an HTML element with this name open anywhere?
    fn has_open(&self, name: Name) -> bool {
        self.open_count.get(name.index()).is_some_and(|&count| count > 0)
    }

    fn in_scope(&self, scope: Scope, names: &[Name]) -> bool {
        if !names.iter().any(|&name| self.has_open(name)) {
            return false;
        }
        for open in self.open.iter().rev() {
            if open.is(names) {
                return true;
            }
            if scope.ends_at(open) {
                return false;
            }
        }
        false
    }

    fn node_in_scope(&self, node: NodeId) -> bool {
        let end = self.open.iter().rev().find(|open| open.node == node || Scope::Default.ends_at(open));
        end.is_some_and(|open| open.node == node)
    }

    fn generate_implied_end_tags(&mut self, except: Option<Name>) {
        while self.current().is_some_and(|open| open.is(IMPLIED_END) && Some(open.name) != except) {
            self.pop();
        }
    }

    fn close_p(&mut self) {
        if self.has_p_in_button_scope() {
            self.generate_implied_end_tags(Some(n::P));
            self.pop_until(&[n::P]);
        }
    }

    fn is_in_template(&self) -> bool {
        self.has_open(n::TEMPLATE) || self.context.is_some_and(|context| context.is(&[n::TEMPLATE]))
    }

    fn reset_insertion_mode(&mut self) {
        for i in (0..self.open.len()).rev() {
            let last = i == 0;
            let node = self.context.filter(|_| last).unwrap_or(self.open[i]);
            if node.ns == Ns::Html {
                self.mode = match node.name {
                    n::TD | n::TH if !last => Mode::InCell,
                    n::TR => Mode::InRow,
                    n::TBODY | n::THEAD | n::TFOOT => Mode::InTableBody,
                    n::CAPTION => Mode::InCaption,
                    n::COLGROUP => Mode::InColumnGroup,
                    n::TABLE => Mode::InTable,
                    n::TEMPLATE => self.template_modes.last().copied().unwrap_or(Mode::InTemplate),
                    n::HEAD if !last => Mode::InHead,
                    n::BODY => Mode::InBody,
                    n::FRAMESET => Mode::InFrameset,
                    n::HTML if self.head.is_none() => Mode::BeforeHead,
                    n::HTML => Mode::AfterHead,
                    _ => continue,
                };
                return;
            }
        }
        self.mode = Mode::InBody;
    }

    // Creating and inserting nodes, section 13.2.6.1.

    /// The appropriate place for inserting a node into an open element.
    fn place_in(&self, mut target: Open) -> Place {
        if self.foster_parenting && target.is(TABLE_PARTS) {
            match self.open.iter().rposition(|open| open.is(&[n::TABLE, n::TEMPLATE])) {
                None => target = self.open[0],
                Some(i) if self.open[i].name == n::TEMPLATE => target = self.open[i],
                Some(i) => {
                    let table = self.open[i].node;
                    match self.tree[table].parent {
                        Some(parent) => return Place { parent, before: Some(table) },
                        None => target = self.open[i - 1],
                    }
                }
            }
        }
        let contents = self.tree.element(target.node).and_then(|element| element.contents);
        Place { parent: contents.unwrap_or(target.node), before: None }
    }

    fn place(&self) -> Place {
        self.current().map_or(Place { parent: DOCUMENT, before: None }, |current| self.place_in(current))
    }

    /// Puts a node at the current place. Too deep, it goes beside the current node instead of into it.
    fn attach(&mut self, node: NodeId, depth: usize) {
        let mut place = self.place();
        if depth > MAX_DEPTH {
            // What a template holds has no parent. The way up goes through the template itself.
            let is_contents = matches!(self.tree[place.parent].data, Data::Contents);
            let template = self.open.iter().rev().find(|open| is_contents && open.is(&[n::TEMPLATE]));
            if let Some(parent) = self.tree[template.map_or(place.parent, |open| open.node)].parent {
                place = Place { parent, before: None };
            }
        }
        self.tree.insert(node, place.parent, place.before);
    }

    fn insert_element(&mut self, tag: Tag, ns: Ns) -> NodeId {
        let node = self.tree.add_element(ns, tag.name, tag.attrs);
        self.attach(node, self.open.len() + 1);
        self.push(node);
        node
    }

    fn insert_html(&mut self, tag: Tag) -> NodeId {
        self.insert_element(tag, Ns::Html)
    }

    /// "Insert an HTML element, then pop it immediately."
    fn insert_void(&mut self, tag: Tag) {
        let node = self.tree.add_element(Ns::Html, tag.name, tag.attrs);
        self.attach(node, self.open.len());
    }

    fn insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let place = self.place();
        self.tree.insert_text(text, place.parent, place.before);
    }

    /// A comment or a processing instruction goes to the current place. Any other token is ignored.
    fn insert_note(&mut self, token: Token) -> Option<Token> {
        if let Some(node) = self.add_note(token) {
            self.attach(node, self.open.len());
        }
        None
    }

    fn insert_note_in(&mut self, parent: NodeId, token: Token) -> Option<Token> {
        if let Some(node) = self.add_note(token) {
            self.tree.insert(node, parent, None);
        }
        None
    }

    fn add_note(&mut self, token: Token) -> Option<NodeId> {
        match token {
            Token::Comment(data) => Some(self.tree.add(Data::Comment(data))),
            Token::Instruction(target, data) => Some(self.tree.add(Data::Instruction(target, data))),
            _ => None,
        }
    }

    /// The generic raw text and RCDATA element parsing algorithms, and the same for scripts.
    fn insert_raw(&mut self, tag: Tag, state: State) -> Option<Token> {
        self.insert_html(tag);
        self.tokens.state = state;
        self.original_mode = self.mode;
        self.mode = Mode::Text;
        None
    }

    /// What a second `html` or `body` tag adds to the first one.
    fn add_missing_attributes(&mut self, node: NodeId, attrs: Vec<Attr>) {
        if let Data::Element(element) = &mut self.tree[node].data {
            let known: HashSet<Name> = element.attrs.iter().map(|attr| attr.name).collect();
            element.attrs.extend(attrs.into_iter().filter(|attr| !known.contains(&attr.name)));
        }
    }

    // The list of active formatting elements, section 13.2.4.3.

    fn is_open(&self, node: NodeId) -> bool {
        self.position(node).is_some()
    }

    fn push_active(&mut self, node: NodeId) {
        let attrs = |node| self.tree.element(node).map_or(&[][..], |element| &element.attrs);
        let Some(new) = self.describe(node) else { return };
        let new_attrs = attrs(node);
        let start = self.active.iter().rposition(Option::is_none).map_or(0, |marker| marker + 1);
        let same = |i: &usize| {
            self.active[*i].is_some_and(|old| {
                let old_attrs = attrs(old.node);
                old.name == new.name
                    && old_attrs.len() == new_attrs.len()
                    && old_attrs.iter().all(|attr| new_attrs.contains(attr))
            })
        };
        // The Noah's Ark clause: at most three of a kind.
        let same: Vec<usize> = (start..self.active.len()).filter(same).collect();
        if same.len() >= 3 {
            self.active.remove(same[0]);
        }
        self.active.push(Some(new));
    }

    fn position_active(&self, node: NodeId) -> Option<usize> {
        self.active.iter().rposition(|entry| entry.is_some_and(|open| open.node == node))
    }

    fn clear_active_to_marker(&mut self) {
        while let Some(Some(_)) = self.active.pop() {}
    }

    /// A new element for the token that an open formatting element was made for.
    fn copy_element(&mut self, open: Open) -> NodeId {
        let attrs = self.tree.element(open.node).map_or(Vec::new(), |element| element.attrs.clone());
        self.tree.add_element(open.ns, open.name, attrs)
    }

    fn reconstruct_active(&mut self) {
        let closed = |entry: &&Option<Open>| entry.is_some_and(|open| !self.is_open(open.node));
        let count = self.active.iter().rev().take_while(closed).count();
        for i in self.active.len() - count..self.active.len() {
            if let Some(entry) = self.active[i] {
                let node = self.copy_element(entry);
                self.attach(node, self.open.len() + 1);
                self.push(node);
                self.active[i] = self.current();
            }
        }
    }

    /// The adoption agency algorithm, section 13.2.6.4.7.
    fn adoption_agency(&mut self, subject: Name) {
        if let Some(current) = self.current()
            && current.is(&[subject])
            && self.position_active(current.node).is_none()
        {
            return self.pop();
        }
        for _ in 0..8 {
            let after_marker = self.active.iter().enumerate().rev().take_while(|(_, entry)| entry.is_some());
            let found =
                after_marker.filter_map(|(i, entry)| Some((i, (*entry)?))).find(|(_, open)| open.name == subject);
            let Some((active_index, formatting)) = found else {
                return self.any_other_end_tag(subject);
            };
            let Some(formatting_index) = self.position(formatting.node) else {
                self.active.remove(active_index);
                return;
            };
            if !self.node_in_scope(formatting.node) {
                return;
            }
            let Some(block_index) = (formatting_index..self.open.len()).find(|&i| self.open[i].special) else {
                self.pop_to(formatting_index);
                self.active.remove(active_index);
                return;
            };
            let block = self.open[block_index].node;
            let ancestor = self.open[formatting_index - 1];
            let mut bookmark = active_index + 1;
            let mut last = block;
            // Everything between the two becomes a copy around what was moved so far, from the inside out.
            for (inner, i) in (formatting_index + 1..block_index).rev().enumerate() {
                let node = self.open[i];
                let mut entry = self.position_active(node.node);
                if let Some(index) = entry.filter(|_| inner >= 3) {
                    self.active.remove(index);
                    bookmark -= usize::from(index < bookmark);
                    entry = None;
                }
                let Some(index) = entry else {
                    self.remove_open(i);
                    continue;
                };
                let copy = self.copy_element(node);
                self.open[i].node = copy;
                self.active[index] = Some(self.open[i]);
                if last == block {
                    bookmark = index + 1;
                }
                self.tree.detach(last);
                self.tree.insert(last, copy, None);
                last = copy;
            }
            self.tree.detach(last);
            let mut place = self.place_in(ancestor);
            if formatting_index > MAX_DEPTH
                && self.tree.depth(place.parent) > MAX_MOVED_DEPTH
                && let Some(parent) = self.tree[place.parent].parent
            {
                place = Place { parent, before: None };
            }
            self.tree.insert(last, place.parent, place.before);
            let copy = self.copy_element(formatting);
            while let Some(child) = self.tree[block].first_child {
                self.tree.detach(child);
                self.tree.insert(child, copy, None);
            }
            self.tree.insert(copy, block, None);
            let entry = Open { node: copy, ..formatting };
            self.active.insert(bookmark, Some(entry));
            if let Some(index) = self.position_active(formatting.node) {
                self.active.remove(index);
            }
            self.remove_open(formatting_index);
            if let Some(index) = self.position(block) {
                self.insert_open(index + 1, copy);
            }
        }
    }

    /// 13.2.6.4.1
    fn initial(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(_) => None,
            Token::Comment(_) | Token::Instruction(..) => self.insert_note_in(DOCUMENT, token),
            Token::Doctype(doctype) => {
                self.tree.quirks = quirks(&doctype);
                let [name, public, system] =
                    [doctype.name, doctype.public, doctype.system].map(Option::unwrap_or_default);
                let node = self.tree.add(Data::Doctype(name, public, system));
                self.tree.insert(node, DOCUMENT, None);
                self.mode = Mode::BeforeHtml;
                None
            }
            _ => {
                self.tree.quirks = Quirks::Yes;
                self.mode = Mode::BeforeHtml;
                Some(token)
            }
        }
    }

    /// 13.2.6.4.2
    fn before_html(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Doctype(_) | Token::Space(_) => None,
            Token::Comment(_) | Token::Instruction(..) => self.insert_note_in(DOCUMENT, token),
            Token::Start(tag) if tag.name == n::HTML => {
                self.insert_html(tag);
                self.mode = Mode::BeforeHead;
                None
            }
            Token::End(name) if !matches!(name, n::HEAD | n::BODY | n::HTML | n::BR) => None,
            _ => {
                self.insert_html(Tag::new(n::HTML));
                self.mode = Mode::BeforeHead;
                Some(token)
            }
        }
    }

    /// 13.2.6.4.3
    fn before_head(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(_) | Token::Doctype(_) => None,
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token),
            Token::Start(ref tag) if tag.name == n::HTML => self.in_body(token),
            Token::Start(tag) if tag.name == n::HEAD => {
                self.head = Some(self.insert_html(tag));
                self.mode = Mode::InHead;
                None
            }
            Token::End(name) if !matches!(name, n::HEAD | n::BODY | n::HTML | n::BR) => None,
            _ => {
                self.head = Some(self.insert_html(Tag::new(n::HEAD)));
                self.mode = Mode::InHead;
                Some(token)
            }
        }
    }

    /// 13.2.6.4.4
    fn in_head(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(text) => {
                self.insert_text(&text);
                None
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token),
            Token::Doctype(_) => None,
            Token::Start(tag) => match tag.name {
                n::HTML => self.in_body(Token::Start(tag)),
                n::BASE | n::BASEFONT | n::BGSOUND | n::LINK | n::META => {
                    self.insert_void(tag);
                    None
                }
                n::TITLE => self.insert_raw(tag, State::Rcdata),
                n::NOFRAMES | n::STYLE => self.insert_raw(tag, State::Rawtext),
                n::NOSCRIPT if self.scripting => self.insert_raw(tag, State::Rawtext),
                n::NOSCRIPT => {
                    self.insert_html(tag);
                    self.mode = Mode::InHeadNoscript;
                    None
                }
                n::SCRIPT => self.insert_raw(tag, State::ScriptData),
                n::TEMPLATE => {
                    self.active.push(None);
                    self.frameset_ok = false;
                    self.mode = Mode::InTemplate;
                    self.template_modes.push(Mode::InTemplate);
                    match self.shadow_host(&tag) {
                        Some(host) => {
                            // The template is open but stands nowhere. What it holds is the shadow root of its parent.
                            let node = self.tree.add_element(Ns::Html, tag.name, tag.attrs);
                            let contents = self.tree.element(node).and_then(|template| template.contents);
                            if let Data::Element(host) = &mut self.tree[host].data {
                                host.shadow = contents;
                            }
                            self.push(node);
                        }
                        None => {
                            self.insert_html(tag);
                        }
                    }
                    None
                }
                n::HEAD => None,
                _ => self.leave_head(Token::Start(tag)),
            },
            Token::End(name) => match name {
                n::HEAD => {
                    self.pop();
                    self.mode = Mode::AfterHead;
                    None
                }
                n::BODY | n::HTML | n::BR => self.leave_head(token),
                n::TEMPLATE => {
                    self.end_template();
                    None
                }
                _ => None,
            },
            Token::Text(_) | Token::Null | Token::Eof => self.leave_head(token),
        }
    }

    fn leave_head(&mut self, token: Token) -> Option<Token> {
        self.pop();
        self.mode = Mode::AfterHead;
        Some(token)
    }

    /// 13.2.6.4.5
    fn in_head_noscript(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Doctype(_) => None,
            Token::Start(ref tag) if tag.name == n::HTML => self.in_body(token),
            Token::Space(_) | Token::Comment(_) | Token::Instruction(..) => self.in_head(token),
            Token::Start(ref tag)
                if matches!(tag.name, n::BASEFONT | n::BGSOUND | n::LINK | n::META | n::NOFRAMES | n::STYLE) =>
            {
                self.in_head(token)
            }
            Token::Start(ref tag) if matches!(tag.name, n::HEAD | n::NOSCRIPT) => None,
            Token::End(name) if name != n::NOSCRIPT && name != n::BR => None,
            _ => {
                self.pop();
                self.mode = Mode::InHead;
                Some(token).filter(|token| !matches!(token, Token::End(n::NOSCRIPT)))
            }
        }
    }

    /// 13.2.6.4.6
    fn after_head(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(text) => {
                self.insert_text(&text);
                None
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token),
            Token::Doctype(_) => None,
            Token::Start(ref tag) if tag.name == n::HTML => self.in_body(token),
            Token::Start(tag) if tag.name == n::BODY => {
                self.insert_html(tag);
                self.frameset_ok = false;
                self.mode = Mode::InBody;
                None
            }
            Token::Start(tag) if tag.name == n::FRAMESET => {
                self.insert_html(tag);
                self.mode = Mode::InFrameset;
                None
            }
            Token::Start(ref tag) if is_head_tag(tag.name) => {
                if let Some(head) = self.head {
                    self.push(head);
                    let next = self.in_head(token);
                    if let Some(index) = self.position(head) {
                        self.remove_open(index);
                    }
                    return next;
                }
                None
            }
            Token::End(n::TEMPLATE) => self.in_head(token),
            Token::Start(ref tag) if tag.name == n::HEAD => None,
            Token::End(name) if !matches!(name, n::BODY | n::HTML | n::BR) => None,
            _ => {
                self.insert_html(Tag::new(n::BODY));
                self.frameset_ok = true;
                self.mode = Mode::InBody;
                Some(token)
            }
        }
    }

    /// 13.2.6.4.7
    fn in_body(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(text) => {
                self.reconstruct_active();
                self.insert_text(&text);
            }
            Token::Text(text) => {
                self.reconstruct_active();
                self.insert_text(&text);
                self.frameset_ok = false;
            }
            Token::Comment(_) | Token::Instruction(..) => return self.insert_note(token),
            Token::Start(tag) => return self.in_body_start(tag),
            Token::End(name) => return self.in_body_end(name),
            Token::Eof if !self.template_modes.is_empty() => return self.in_template(token),
            Token::Null | Token::Doctype(_) | Token::Eof => {}
        }
        None
    }

    fn in_body_start(&mut self, tag: Tag) -> Option<Token> {
        match tag.name {
            n::HTML => {
                if !self.has_open(n::TEMPLATE) {
                    self.add_missing_attributes(self.open[0].node, tag.attrs);
                }
            }
            name if is_head_tag(name) => return self.in_head(Token::Start(tag)),
            n::BODY => {
                if self.open.len() > 1 && self.open[1].is(&[n::BODY]) && !self.has_open(n::TEMPLATE) {
                    self.frameset_ok = false;
                    self.add_missing_attributes(self.open[1].node, tag.attrs);
                }
            }
            n::ADDRESS
            | n::ARTICLE
            | n::ASIDE
            | n::BLOCKQUOTE
            | n::CENTER
            | n::DETAILS
            | n::DIALOG
            | n::DIR
            | n::DIV
            | n::DL
            | n::FIELDSET
            | n::FIGCAPTION
            | n::FIGURE
            | n::FOOTER
            | n::HEADER
            | n::HGROUP
            | n::MAIN
            | n::MENU
            | n::NAV
            | n::OL
            | n::P
            | n::SEARCH
            | n::SECTION
            | n::SUMMARY
            | n::UL => {
                self.close_p();
                self.insert_html(tag);
            }
            name if HEADINGS.contains(&name) => {
                self.close_p();
                if self.current_is(HEADINGS) {
                    self.pop();
                }
                self.insert_html(tag);
            }
            n::PRE | n::LISTING => {
                self.close_p();
                self.insert_html(tag);
                self.skip_newline = true;
                self.frameset_ok = false;
            }
            n::PLAINTEXT => {
                self.close_p();
                self.insert_html(tag);
                self.tokens.state = State::Plaintext;
            }
            n::FORM => {
                let in_template = self.is_in_template();
                if self.form.is_none() || in_template {
                    self.close_p();
                    let node = self.insert_html(tag);
                    if !in_template {
                        self.form = Some(node);
                    }
                }
            }
            n::LI => {
                self.frameset_ok = false;
                self.close_item(&[n::LI]);
                self.insert_html(tag);
            }
            n::DD | n::DT => {
                self.frameset_ok = false;
                self.close_item(&[n::DD, n::DT]);
                self.insert_html(tag);
            }
            n::BUTTON => {
                self.end_in_scope(Scope::Default, &[n::BUTTON], None);
                self.reconstruct_active();
                self.insert_html(tag);
                self.frameset_ok = false;
            }
            n::A => {
                let after_marker = self.active.iter().rev().map_while(|entry| *entry);
                if let Some(old) = after_marker.into_iter().find(|open| open.name == n::A) {
                    self.adoption_agency(n::A);
                    if let Some(index) = self.position_active(old.node) {
                        self.active.remove(index);
                    }
                    if let Some(index) = self.position(old.node) {
                        self.remove_open(index);
                    }
                }
                self.insert_formatting(tag);
            }
            n::B
            | n::BIG
            | n::CODE
            | n::EM
            | n::FONT
            | n::I
            | n::S
            | n::SMALL
            | n::STRIKE
            | n::STRONG
            | n::TT
            | n::U => {
                self.insert_formatting(tag);
            }
            n::NOBR => {
                self.reconstruct_active();
                if self.in_scope(Scope::Default, &[n::NOBR]) {
                    self.adoption_agency(n::NOBR);
                }
                self.insert_formatting(tag);
            }
            n::APPLET | n::MARQUEE | n::OBJECT => {
                self.reconstruct_active();
                self.insert_html(tag);
                self.active.push(None);
                self.frameset_ok = false;
            }
            n::AREA | n::BR | n::EMBED | n::IMG | n::KEYGEN | n::WBR => {
                self.reconstruct_active();
                self.insert_void(tag);
                self.frameset_ok = false;
            }
            n::INPUT => {
                if self.context.is_some_and(|context| context.is(&[n::SELECT])) {
                    return None;
                }
                if self.in_scope(Scope::Default, &[n::SELECT]) {
                    self.pop_until(&[n::SELECT]);
                }
                self.reconstruct_active();
                self.frameset_ok &= is_hidden_input(&tag);
                self.insert_void(tag);
            }
            n::PARAM | n::SOURCE | n::TRACK => self.insert_void(tag),
            n::HR => {
                self.close_p();
                if self.in_scope(Scope::Default, &[n::SELECT]) {
                    self.generate_implied_end_tags(None);
                }
                self.insert_void(tag);
                self.frameset_ok = false;
            }
            n::IMAGE => return self.in_body_start(Tag { name: n::IMG, ..tag }),
            n::TEXTAREA => {
                self.skip_newline = true;
                self.frameset_ok = false;
                return self.insert_raw(tag, State::Rcdata);
            }
            n::XMP => {
                self.close_p();
                self.reconstruct_active();
                self.frameset_ok = false;
                return self.insert_raw(tag, State::Rawtext);
            }
            n::IFRAME => {
                self.frameset_ok = false;
                return self.insert_raw(tag, State::Rawtext);
            }
            n::NOEMBED => return self.insert_raw(tag, State::Rawtext),
            n::NOSCRIPT if self.scripting => return self.insert_raw(tag, State::Rawtext),
            n::SELECT => {
                if self.context.is_some_and(|context| context.is(&[n::SELECT])) {
                    return None;
                }
                if self.in_scope(Scope::Default, &[n::SELECT]) {
                    self.pop_until(&[n::SELECT]);
                } else {
                    self.reconstruct_active();
                    self.insert_html(tag);
                    self.frameset_ok = false;
                }
            }
            n::OPTION | n::OPTGROUP => {
                if self.in_scope(Scope::Default, &[n::SELECT]) {
                    self.generate_implied_end_tags(Some(n::OPTGROUP).filter(|_| tag.name == n::OPTION));
                } else if self.current_is(&[n::OPTION]) {
                    self.pop();
                }
                self.reconstruct_active();
                self.insert_html(tag);
            }
            n::RB | n::RTC | n::RP | n::RT => {
                if self.in_scope(Scope::Default, &[n::RUBY]) {
                    self.generate_implied_end_tags(Some(n::RTC).filter(|_| matches!(tag.name, n::RP | n::RT)));
                }
                self.insert_html(tag);
            }
            n::TABLE => {
                if self.tree.quirks != Quirks::Yes {
                    self.close_p();
                }
                self.insert_html(tag);
                self.frameset_ok = false;
                self.mode = Mode::InTable;
            }
            n::CAPTION
            | n::COL
            | n::COLGROUP
            | n::FRAME
            | n::HEAD
            | n::TBODY
            | n::TD
            | n::TFOOT
            | n::TH
            | n::THEAD
            | n::TR => {}
            n::FRAMESET => {
                if self.frameset_ok && self.open.len() > 1 && self.open[1].is(&[n::BODY]) {
                    self.tree.detach(self.open[1].node);
                    self.pop_to(1);
                    self.insert_html(tag);
                    self.mode = Mode::InFrameset;
                }
            }
            n::MATH | n::SVG => {
                self.reconstruct_active();
                let ns = if tag.name == n::SVG { Ns::Svg } else { Ns::Math };
                self.insert_foreign(tag, ns);
            }
            _ => {
                self.reconstruct_active();
                self.insert_html(tag);
            }
        }
        None
    }

    fn in_body_end(&mut self, name: Name) -> Option<Token> {
        match name {
            n::TEMPLATE => return self.in_head(Token::End(name)),
            n::BODY | n::HTML => {
                if self.in_scope(Scope::Default, &[n::BODY]) {
                    self.mode = Mode::AfterBody;
                    return Some(Token::End(name)).filter(|_| name == n::HTML);
                }
            }
            n::ADDRESS
            | n::ARTICLE
            | n::ASIDE
            | n::BLOCKQUOTE
            | n::BUTTON
            | n::CENTER
            | n::DETAILS
            | n::DIALOG
            | n::DIR
            | n::DIV
            | n::DL
            | n::FIELDSET
            | n::FIGCAPTION
            | n::FIGURE
            | n::FOOTER
            | n::HEADER
            | n::HGROUP
            | n::LISTING
            | n::MAIN
            | n::MENU
            | n::NAV
            | n::OL
            | n::PRE
            | n::SEARCH
            | n::SECTION
            | n::SELECT
            | n::SUMMARY
            | n::UL => {
                self.end_in_scope(Scope::Default, &[name], None);
            }
            n::P => {
                if !self.has_p_in_button_scope() {
                    self.insert_html(Tag::new(n::P));
                }
                self.close_p();
            }
            name if HEADINGS.contains(&name) => {
                self.end_in_scope(Scope::Default, HEADINGS, None);
            }
            n::FORM if self.is_in_template() => {
                self.end_in_scope(Scope::Default, &[n::FORM], None);
            }
            n::FORM => {
                if let Some(node) = self.form.take()
                    && self.node_in_scope(node)
                {
                    self.generate_implied_end_tags(None);
                    // Only the form goes. What is open inside it stays open.
                    if let Some(index) = self.position(node) {
                        self.remove_open(index);
                    }
                }
            }
            n::LI => {
                self.end_in_scope(Scope::ListItem, &[n::LI], Some(n::LI));
            }
            n::DD | n::DT => {
                self.end_in_scope(Scope::Default, &[name], Some(name));
            }
            n::A
            | n::B
            | n::BIG
            | n::CODE
            | n::EM
            | n::FONT
            | n::I
            | n::NOBR
            | n::S
            | n::SMALL
            | n::STRIKE
            | n::STRONG
            | n::TT
            | n::U => self.adoption_agency(name),
            n::APPLET | n::MARQUEE | n::OBJECT => {
                if self.end_in_scope(Scope::Default, &[name], None) {
                    self.clear_active_to_marker();
                }
            }
            n::BR => return self.in_body_start(Tag::new(n::BR)),
            _ => self.any_other_end_tag(name),
        }
        None
    }

    fn any_other_end_tag(&mut self, name: Name) {
        if !self.has_open(name) {
            return;
        }
        for i in (0..self.open.len()).rev() {
            if self.open[i].is(&[name]) {
                self.generate_implied_end_tags(Some(name));
                return self.pop_to(i);
            }
            if self.open[i].special {
                return;
            }
        }
    }

    /// What most end tags do: close everything up to the element, if it is in scope.
    fn end_in_scope(&mut self, scope: Scope, names: &[Name], keep: Option<Name>) -> bool {
        let found = self.in_scope(scope, names);
        if found {
            self.generate_implied_end_tags(keep);
            self.pop_until(names);
        }
        found
    }

    /// A new list item closes the one before it, unless a list or another block stands between them.
    fn close_item(&mut self, names: &[Name]) {
        if names.iter().any(|&name| self.has_open(name)) {
            for i in (0..self.open.len()).rev() {
                let open = self.open[i];
                if open.is(names) {
                    self.generate_implied_end_tags(Some(open.name));
                    self.pop_until(&[open.name]);
                    break;
                }
                if open.special && !open.is(&[n::ADDRESS, n::DIV, n::P]) {
                    break;
                }
            }
        }
        self.close_p();
    }

    fn insert_formatting(&mut self, tag: Tag) {
        self.reconstruct_active();
        let node = self.insert_html(tag);
        self.push_active(node);
    }

    /// 13.2.6.4.8
    fn text(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(text) | Token::Text(text) => {
                self.insert_text(&text);
                None
            }
            Token::Eof => {
                self.pop();
                self.mode = self.original_mode;
                Some(token)
            }
            Token::End(_) => {
                self.pop();
                self.mode = self.original_mode;
                None
            }
            // The tokenizer sends nothing else while it reads raw text.
            _ => None,
        }
    }

    /// 13.2.6.4.9
    fn in_table(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(_) | Token::Text(_) | Token::Null
                if self.current_is(TABLE_PARTS) || self.current_is(&[n::TEMPLATE]) =>
            {
                self.original_mode = self.mode;
                self.mode = Mode::InTableText;
                Some(token)
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token),
            Token::Doctype(_) => None,
            Token::Start(tag) => match tag.name {
                n::CAPTION => {
                    self.clear_back_to(TABLE_CONTEXT);
                    self.active.push(None);
                    self.insert_html(tag);
                    self.mode = Mode::InCaption;
                    None
                }
                n::COLGROUP => {
                    self.clear_back_to(TABLE_CONTEXT);
                    self.insert_html(tag);
                    self.mode = Mode::InColumnGroup;
                    None
                }
                n::COL => {
                    self.clear_back_to(TABLE_CONTEXT);
                    self.insert_html(Tag::new(n::COLGROUP));
                    self.mode = Mode::InColumnGroup;
                    Some(Token::Start(tag))
                }
                n::TBODY | n::TFOOT | n::THEAD => {
                    self.clear_back_to(TABLE_CONTEXT);
                    self.insert_html(tag);
                    self.mode = Mode::InTableBody;
                    None
                }
                n::TD | n::TH | n::TR => {
                    self.clear_back_to(TABLE_CONTEXT);
                    self.insert_html(Tag::new(n::TBODY));
                    self.mode = Mode::InTableBody;
                    Some(Token::Start(tag))
                }
                n::TABLE => self.end_table().then_some(Token::Start(tag)),
                n::STYLE | n::SCRIPT | n::TEMPLATE => self.in_head(Token::Start(tag)),
                n::INPUT if is_hidden_input(&tag) => {
                    self.insert_void(tag);
                    None
                }
                n::FORM => {
                    let in_template = self.is_in_template();
                    if self.form.is_none() || in_template {
                        let node = self.insert_html(tag);
                        self.pop();
                        if !in_template {
                            self.form = Some(node);
                        }
                    }
                    None
                }
                _ => self.fostered(Token::Start(tag)),
            },
            Token::End(n::TABLE) => {
                self.end_table();
                None
            }
            Token::End(n::TEMPLATE) => self.in_head(token),
            Token::End(name) if name == n::BODY || name == n::HTML || is_table_tag(name) => None,
            Token::Eof => self.in_body(token),
            Token::Space(_) | Token::Text(_) | Token::Null | Token::End(_) => self.fostered(token),
        }
    }

    /// What does not belong into a table goes in front of it.
    fn fostered(&mut self, token: Token) -> Option<Token> {
        self.foster_parenting = true;
        let next = self.in_body(token);
        self.foster_parenting = false;
        next
    }

    fn end_table(&mut self) -> bool {
        let found = self.in_scope(Scope::Table, &[n::TABLE]);
        if found {
            self.pop_until(&[n::TABLE]);
            self.reset_insertion_mode();
        }
        found
    }

    /// 13.2.6.4.10
    fn in_table_text(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Null => None,
            Token::Space(text) | Token::Text(text) => {
                self.table_text.push_str(&text);
                None
            }
            _ => {
                let text = take(&mut self.table_text);
                if text.chars().all(is_space) {
                    self.insert_text(&text);
                } else {
                    self.fostered(Token::Text(text));
                }
                self.mode = self.original_mode;
                Some(token)
            }
        }
    }

    /// 13.2.6.4.11
    fn in_caption(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::End(n::CAPTION) => {
                self.end_caption();
                None
            }
            Token::Start(ref tag) if is_table_tag(tag.name) => self.end_caption().then_some(token),
            Token::End(n::TABLE) => self.end_caption().then_some(token),
            Token::End(name) if name == n::BODY || name == n::HTML || is_table_tag(name) => None,
            _ => self.in_body(token),
        }
    }

    fn end_caption(&mut self) -> bool {
        let found = self.in_scope(Scope::Table, &[n::CAPTION]);
        if found {
            self.generate_implied_end_tags(None);
            self.pop_until(&[n::CAPTION]);
            self.clear_active_to_marker();
            self.mode = Mode::InTable;
        }
        found
    }

    /// 13.2.6.4.12
    fn in_column_group(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(text) => {
                self.insert_text(&text);
                None
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token),
            Token::Doctype(_) => None,
            Token::Start(ref tag) if tag.name == n::HTML => self.in_body(token),
            Token::Start(tag) if tag.name == n::COL => {
                self.insert_void(tag);
                None
            }
            Token::End(n::COL) => None,
            Token::Start(ref tag) if tag.name == n::TEMPLATE => self.in_head(token),
            Token::End(n::TEMPLATE) => self.in_head(token),
            Token::Eof => self.in_body(token),
            _ if self.current_is(&[n::COLGROUP]) => {
                self.pop();
                self.mode = Mode::InTable;
                Some(token).filter(|token| !matches!(token, Token::End(n::COLGROUP)))
            }
            Token::Text(text) => {
                self.insert_text(&only_space(&text));
                None
            }
            _ => None,
        }
    }

    /// 13.2.6.4.13
    fn in_table_body(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Start(tag) if tag.name == n::TR => {
                self.clear_back_to(BODY_CONTEXT);
                self.insert_html(tag);
                self.mode = Mode::InRow;
                None
            }
            Token::Start(ref tag) if matches!(tag.name, n::TH | n::TD) => {
                self.clear_back_to(BODY_CONTEXT);
                self.insert_html(Tag::new(n::TR));
                self.mode = Mode::InRow;
                Some(token)
            }
            Token::End(name @ (n::TBODY | n::TFOOT | n::THEAD)) => {
                self.end_table_body(&[name]);
                None
            }
            Token::Start(ref tag) if is_table_tag(tag.name) => {
                self.end_table_body(&[n::TBODY, n::THEAD, n::TFOOT]).then_some(token)
            }
            Token::End(n::TABLE) => self.end_table_body(&[n::TBODY, n::THEAD, n::TFOOT]).then_some(token),
            Token::End(name) if name == n::BODY || name == n::HTML || is_table_tag(name) => None,
            _ => self.in_table(token),
        }
    }

    fn end_table_body(&mut self, names: &[Name]) -> bool {
        let found = self.in_scope(Scope::Table, names);
        if found {
            self.clear_back_to(BODY_CONTEXT);
            self.pop();
            self.mode = Mode::InTable;
        }
        found
    }

    /// 13.2.6.4.14
    fn in_row(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Start(tag) if matches!(tag.name, n::TH | n::TD) => {
                self.clear_back_to(ROW_CONTEXT);
                self.insert_html(tag);
                self.mode = Mode::InCell;
                self.active.push(None);
                None
            }
            Token::End(n::TR) => {
                self.end_row();
                None
            }
            Token::Start(ref tag) if is_table_tag(tag.name) => self.end_row().then_some(token),
            Token::End(n::TABLE) => self.end_row().then_some(token),
            Token::End(name @ (n::TBODY | n::TFOOT | n::THEAD)) => {
                (self.in_scope(Scope::Table, &[name]) && self.end_row()).then_some(token)
            }
            Token::End(name) if name == n::BODY || name == n::HTML || is_table_tag(name) => None,
            _ => self.in_table(token),
        }
    }

    fn end_row(&mut self) -> bool {
        let found = self.in_scope(Scope::Table, &[n::TR]);
        if found {
            self.clear_back_to(ROW_CONTEXT);
            self.pop();
            self.mode = Mode::InTableBody;
        }
        found
    }

    /// 13.2.6.4.15
    fn in_cell(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::End(name @ (n::TD | n::TH)) => {
                if self.in_scope(Scope::Table, &[name]) {
                    self.close_cell(&[name]);
                }
                None
            }
            Token::Start(ref tag) if is_table_tag(tag.name) => {
                // Without a cell this is a fragment, where the tag means nothing.
                let found = self.in_scope(Scope::Table, &[n::TD, n::TH]);
                if found {
                    self.close_cell(&[n::TD, n::TH]);
                }
                found.then_some(token)
            }
            Token::End(name @ (n::TABLE | n::TBODY | n::TFOOT | n::THEAD | n::TR)) => {
                let found = self.in_scope(Scope::Table, &[name]);
                if found {
                    self.close_cell(&[n::TD, n::TH]);
                }
                found.then_some(token)
            }
            Token::End(n::BODY | n::CAPTION | n::COL | n::COLGROUP | n::HTML) => None,
            _ => self.in_body(token),
        }
    }

    fn close_cell(&mut self, names: &[Name]) {
        self.generate_implied_end_tags(None);
        self.pop_until(names);
        self.clear_active_to_marker();
        self.mode = Mode::InRow;
    }

    /// 13.2.6.4.16
    fn in_template(&mut self, token: Token) -> Option<Token> {
        let mode = match token {
            Token::Start(ref tag) => match tag.name {
                name if is_head_tag(name) => return self.in_head(token),
                n::CAPTION | n::COLGROUP | n::TBODY | n::TFOOT | n::THEAD => Mode::InTable,
                n::COL => Mode::InColumnGroup,
                n::TR => Mode::InTableBody,
                n::TD | n::TH => Mode::InRow,
                _ => Mode::InBody,
            },
            Token::End(n::TEMPLATE) => return self.in_head(token),
            Token::End(_) => return None,
            Token::Eof => return self.end_template().then_some(token),
            _ => return self.in_body(token),
        };
        self.template_modes.pop();
        self.template_modes.push(mode);
        self.mode = mode;
        Some(token)
    }

    /// The element that this template gives a shadow root, if it is a declarative one and the element can have it.
    fn shadow_host(&self, template: &Tag) -> Option<NodeId> {
        let mode = &template.attrs.iter().find(|attr| attr.name == n::SHADOWROOTMODE)?.value;
        let host = self.adjusted_current()?;
        let is_declarative = mode.eq_ignore_ascii_case("open") || mode.eq_ignore_ascii_case("closed");
        let has_none = self.tree.element(host.node)?.shadow.is_none();
        let fits = host.ns == Ns::Html && takes_shadow_root(host.name, self.tree.names.text(host.name));
        // Only a whole page may have them. A fragment has a context.
        (is_declarative && self.context.is_none() && self.open.len() > 1 && has_none && fits).then_some(host.node)
    }

    fn end_template(&mut self) -> bool {
        let found = self.has_open(n::TEMPLATE);
        if found {
            self.pop_until(&[n::TEMPLATE]);
            self.clear_active_to_marker();
            self.template_modes.pop();
            self.reset_insertion_mode();
        }
        found
    }

    /// 13.2.6.4.17
    fn after_body(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(_) => self.in_body(token),
            Token::Comment(_) | Token::Instruction(..) => self.insert_note_in(self.open[0].node, token),
            Token::Doctype(_) => None,
            Token::Start(ref tag) if tag.name == n::HTML => self.in_body(token),
            Token::End(n::HTML) => {
                if self.context.is_none() {
                    self.mode = Mode::AfterAfterBody;
                }
                None
            }
            Token::Eof => None,
            _ => {
                self.mode = Mode::InBody;
                Some(token)
            }
        }
    }

    /// 13.2.6.4.18
    fn in_frameset(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(text) => {
                self.insert_text(&text);
                None
            }
            Token::Text(text) => {
                self.insert_text(&only_space(&text));
                None
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token),
            Token::Start(tag) => match tag.name {
                n::HTML => self.in_body(Token::Start(tag)),
                n::FRAMESET => {
                    self.insert_html(tag);
                    None
                }
                n::FRAME => {
                    self.insert_void(tag);
                    None
                }
                n::NOFRAMES => self.in_head(Token::Start(tag)),
                _ => None,
            },
            Token::End(n::FRAMESET) if self.open.len() > 1 => {
                self.pop();
                if self.context.is_none() && !self.current_is(&[n::FRAMESET]) {
                    self.mode = Mode::AfterFrameset;
                }
                None
            }
            _ => None,
        }
    }

    /// 13.2.6.4.19
    fn after_frameset(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Space(text) => {
                self.insert_text(&text);
                None
            }
            Token::Text(text) => {
                self.insert_text(&only_space(&text));
                None
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token),
            Token::Start(ref tag) if tag.name == n::HTML => self.in_body(token),
            Token::Start(ref tag) if tag.name == n::NOFRAMES => self.in_head(token),
            Token::End(n::HTML) => {
                self.mode = Mode::AfterAfterFrameset;
                None
            }
            _ => None,
        }
    }

    /// 13.2.6.4.20
    fn after_after_body(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Comment(_) | Token::Instruction(..) => self.insert_note_in(DOCUMENT, token),
            Token::Doctype(_) | Token::Space(_) => self.in_body(token),
            Token::Start(ref tag) if tag.name == n::HTML => self.in_body(token),
            Token::Eof => None,
            _ => {
                self.mode = Mode::InBody;
                Some(token)
            }
        }
    }

    /// 13.2.6.4.21
    fn after_after_frameset(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Comment(_) | Token::Instruction(..) => self.insert_note_in(DOCUMENT, token),
            Token::Space(_) => self.in_body(token),
            Token::Text(text) if text.contains(is_space) => self.in_body(Token::Space(only_space(&text))),
            Token::Start(ref tag) if tag.name == n::HTML => self.in_body(token),
            Token::Start(ref tag) if tag.name == n::NOFRAMES => self.in_head(token),
            _ => None,
        }
    }

    /// 13.2.6.5: inside svg and math.
    fn in_foreign_content(&mut self, token: Token) -> Option<Token> {
        match token {
            Token::Null => {
                self.insert_text("\u{FFFD}");
                None
            }
            Token::Space(text) => {
                self.insert_text(&text);
                None
            }
            Token::Text(text) => {
                self.insert_text(&text);
                self.frameset_ok = false;
                None
            }
            Token::Start(ref tag) if breaks_out(tag) => self.break_out(token),
            Token::End(n::BR | n::P) => self.break_out(token),
            Token::Start(tag) => {
                let ns = self.adjusted_current().map_or(Ns::Html, |current| current.ns);
                self.insert_foreign(tag, ns);
                None
            }
            Token::End(name) => self.end_foreign(name),
            Token::Comment(_) | Token::Instruction(..) | Token::Doctype(_) | Token::Eof => self.insert_note(token),
        }
    }

    /// An HTML tag ends the svg or math around it.
    fn break_out(&mut self, token: Token) -> Option<Token> {
        let stays = |open: Open| open.ns == Ns::Html || open.html_integration_point || open.is_math_text();
        while !self.current().is_none_or(stays) {
            self.pop();
        }
        self.process(self.mode, token)
    }

    fn end_foreign(&mut self, name: Name) -> Option<Token> {
        let wanted = self.tree.names.text(name);
        for i in (1..self.open.len()).rev() {
            let open = self.open[i];
            if open.ns == Ns::Html {
                return self.process(self.mode, Token::End(name));
            }
            if self.tree.names.text(open.name).eq_ignore_ascii_case(wanted) {
                self.pop_to(i);
                return None;
            }
        }
        None
    }

    fn insert_foreign(&mut self, mut tag: Tag, ns: Ns) {
        let names = &mut self.tree.names;
        let mut adjust = |name: &mut Name, list: &[&str]| {
            if let Some(right) = list.iter().find(|right| right.eq_ignore_ascii_case(names.text(*name))) {
                *name = names.add(right);
            }
        };
        if ns == Ns::Svg {
            adjust(&mut tag.name, SVG_TAGS);
        }
        for attr in &mut tag.attrs {
            adjust(&mut attr.name, if ns == Ns::Svg { SVG_ATTRIBUTES } else { &["definitionURL"] });
        }
        for attr in &mut tag.attrs {
            let (ns, name) = match names.text(attr.name) {
                "xmlns" => (AttrNs::Xmlns, "xmlns"),
                "xmlns:xlink" => (AttrNs::Xmlns, "xlink"),
                "xml:lang" => (AttrNs::Xml, "lang"),
                "xml:space" => (AttrNs::Xml, "space"),
                "xlink:actuate" => (AttrNs::XLink, "actuate"),
                "xlink:arcrole" => (AttrNs::XLink, "arcrole"),
                "xlink:href" => (AttrNs::XLink, "href"),
                "xlink:role" => (AttrNs::XLink, "role"),
                "xlink:show" => (AttrNs::XLink, "show"),
                "xlink:title" => (AttrNs::XLink, "title"),
                "xlink:type" => (AttrNs::XLink, "type"),
                _ => continue,
            };
            (attr.ns, attr.name) = (ns, names.add(name));
        }
        if tag.self_closing {
            let node = self.tree.add_element(ns, tag.name, tag.attrs);
            self.attach(node, self.open.len());
        } else {
            self.insert_element(tag, ns);
        }
    }

    /// Section 13.4: sets the parser up as if it stood inside the context element.
    fn start_fragment(&mut self, context: &str) -> NodeId {
        let (ns, name) = match context.split_once(' ') {
            Some(("svg", name)) => (Ns::Svg, name),
            Some(("math", name)) => (Ns::Math, name),
            _ => (Ns::Html, context),
        };
        let name = self.tree.names.add(name);
        let context = self.tree.add_element(ns, name, Vec::new());
        self.context = self.describe(context);
        if ns == Ns::Html {
            self.tokens.state = match name {
                n::TITLE | n::TEXTAREA => State::Rcdata,
                n::STYLE | n::XMP | n::IFRAME | n::NOEMBED | n::NOFRAMES => State::Rawtext,
                n::NOSCRIPT if self.scripting => State::Rawtext,
                n::SCRIPT => State::ScriptData,
                n::PLAINTEXT => State::Plaintext,
                _ => State::Data,
            };
            self.form = Some(context).filter(|_| name == n::FORM);
            if name == n::TEMPLATE {
                self.template_modes.push(Mode::InTemplate);
            }
        }
        let root = self.tree.add_element(Ns::Html, n::HTML, Vec::new());
        self.tree.insert(root, DOCUMENT, None);
        self.push(root);
        self.reset_insertion_mode();
        root
    }
}
