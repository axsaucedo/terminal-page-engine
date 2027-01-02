//! From rules to one value for each property of each element.

use super::conditions::{self, Screen, Support};
use super::declarations::{self, Declaration, Names, Target, Value, Wide};
use super::font::{Fonts, Load, Source, WebFont};
use super::hints;
use super::properties::{
    Border, BoxOrient, Computed, Content, Display, Family, Float, Font, LONGHANDS, Line, LineHeight, Overflow,
    Position, Prop, Px, TextAlign, TextWrapMode, Visibility, WhiteSpaceCollapse, Words, WritingMode, font_size, word_size,
};
use super::selectors::{Facts, Key, Namespaces, Parser, Pseudo, Selector};
use super::syntax::{Cursor, Item, Range, Sheet, Token};
use super::values::{Color, Context, Length};
use crate::load::{self, Page};
use crate::parse::names::{self as n, Name};
use crate::parse::tree::{DOCUMENT, Data, NodeId, Ns};
use crate::parse::url::{self, Url};
use crate::pictures::{self, Pictures};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The styles of a page. An element that is not in the page has none.
pub struct Styles {
    elements: Vec<Option<Rc<Computed>>>,
    /// Only those that a rule speaks of. ::before and ::after are here only if they have content.
    pub pseudo: HashMap<(NodeId, Pseudo), Rc<Computed>>,
    pub fonts: Fonts,
    pub pictures: Pictures,
}

impl Styles {
    pub fn get(&self, node: NodeId) -> Option<&Rc<Computed>> {
        self.elements[node.index()].as_ref()
    }
}

/// What a @font-face says. None if it lacks a name or a file.
fn web_font(descriptors: &[(String, Vec<Token>)]) -> Option<WebFont> {
    let tokens = |name: &str| descriptors.iter().rfind(|(known, _)| known == name).map_or(&[][..], |(_, value)| value);
    let mut name = Cursor::new(tokens("font-family"));
    let family = match name.text() {
        Some(text) => text.to_string(),
        None => std::iter::from_fn(|| name.ident()).map(|word| &**word).collect::<Vec<_>>().join(" "),
    };
    let mut c = Cursor::new(tokens("src"));
    // A file in a form that is not known is passed over without loading it.
    let is_known = |mut part: Cursor| {
        part.next();
        part.function("format").and_then(|mut inside| inside.text().or(inside.ident()).cloned()).is_none_or(|format| {
            let format = format.to_ascii_lowercase();
            ["woff", "truetype", "opentype", "collection"].iter().any(|known| format.starts_with(known))
        })
    };
    let source = |mut part: Cursor| match part.peek()? {
        Token::Url(url) => is_known(part).then(|| Source::File(url.clone())),
        _ => part.function("local").and_then(|mut inside| {
            let name = inside.text().cloned();
            Some(Source::Installed(name.or_else(|| {
                Some(std::iter::from_fn(|| inside.ident()).map(|word| &**word).collect::<Vec<_>>().join(" ").into())
            })?))
        }),
    };
    let sources: Vec<Source> = std::iter::from_fn(|| c.part()).filter_map(source).collect();
    let numbers = |name: &str| -> Vec<f64> {
        let number = |token: &Token| match token {
            Token::Number(number) => Some(number.value),
            Token::Percent(value) => Some(*value),
            Token::Ident(word) if word.eq_ignore_ascii_case("bold") => Some(700.0),
            _ => None,
        };
        tokens(name).iter().filter_map(number).collect()
    };
    let weights = numbers("font-weight");
    let least = weights.first().copied().unwrap_or(400.0);
    let style = tokens("font-style").iter().find(|token| **token != Token::Space);
    let ranges = Cursor::new(tokens("unicode-range")).text().map(|text| {
        let hex = |text: &str| u32::from_str_radix(text, 16).ok();
        let range = |part: &str| {
            let part = part.trim().to_ascii_lowercase();
            let part = part.strip_prefix("u+")?;
            let (from, to) = part.split_once('-').unwrap_or((part, part));
            Some((hex(&from.replace('?', "0"))?, hex(&to.replace('?', "f"))?))
        };
        text.split(',').filter_map(range).collect()
    });
    (!family.is_empty() && !sources.is_empty()).then(|| WebFont {
        family: family.to_lowercase(),
        weights: (least, weights.last().copied().unwrap_or(least).max(least)),
        width: numbers("font-stretch").first().copied().unwrap_or(100.0),
        is_italic: matches!(style, Some(Token::Ident(word)) if !word.eq_ignore_ascii_case("normal")),
        ranges,
        adjust: numbers("size-adjust").first().copied().unwrap_or(100.0) / 100.0,
        overrides: ["ascent-override", "descent-override", "line-gap-override"].map(|name| numbers(name).first().map(|share| share / 100.0)),
        sources,
        member: Default::default(),
    })
}

pub type Custom = HashMap<Rc<str>, Rc<[Token]>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Origin {
    Browser,
    Author,
}

struct Rule {
    list: Rc<[Selector]>,
    index: usize,
    block: usize,
    origin: Origin,
    layer: usize,
}

struct Layer {
    name: Rc<str>,
    children: Vec<usize>,
    /// The higher one wins. Known when all sheets are read.
    rank: i64,
}

/// What @property says about a custom property.
struct Registered {
    syntax: Rc<str>,
    inherits: bool,
    first: Option<Rc<[Token]>>,
}

/// The rules of a page while they are read, and everything that reading them needs.
struct Rules<'a> {
    facts: &'a Facts<'a>,
    page: &'a Page,
    names: Names,
    fonts: Fonts,
    view: (f64, f64),
    first: Rc<Computed>,
    /// A line that is none has no width. Most elements share this.
    no_border: Rc<Border>,
    rules: Vec<Rule>,
    blocks: Vec<Rc<Vec<Declaration>>>,
    layers: Vec<Layer>,
    registered: HashMap<Rc<str>, Registered>,
    /// By the name of an animation: whether something clear as glass can be seen at its end, and whether it can at any time.
    shows: HashMap<Rc<str>, (bool, bool)>,
    warnings: Vec<String>,
    /// How many style sheets were imported.
    imports: usize,
    /// How many blocks are open around the one that is read.
    depth: usize,
    /// The colour of the text of the body, once it is known.
    body_color: Cell<Option<Color>>,
}

/// Where a rule stands.
struct Place<'a> {
    sheet: &'a Sheet,
    base: &'a Url,
    origin: Origin,
    layer: usize,
    namespaces: &'a Namespaces,
    parent: Option<Rc<[Selector]>>,
}

const DEFAULT: &str = include_str!("default.css");

/// The most imports of a page.
const MOST_IMPORTS: usize = 500;

/// What stands in more blocks than this is left out.
const MAX_DEPTH: usize = 500;

/// The style for somebody who reads. A page that is almost blank without its scripts shows what it hides.
pub fn compute_to_read(page: &mut Page, size: (u32, u32)) -> Styles {
    let styles = compute(page, size);
    if page.shows_hidden || !is_almost_blank(page, &styles) {
        return styles;
    }
    page.shows_hidden = true;
    let is_unseen = |node: NodeId| styles.get(node).is_some_and(|style| style.text.visibility != Visibility::Visible);
    let lies_over = |node: &NodeId| {
        let Some(style) = styles.get(*node) else { return false };
        let is_clear = style.paint.opacity == 0.0;
        match style.layout.position {
            Position::Fixed => is_clear || style.layout.is_hidden || is_unseen(*node),
            Position::Absolute => is_clear || style.layout.own_display == Display::None || is_unseen(*node) && !page.tree[*node].parent.is_some_and(is_unseen),
            _ => false,
        }
    };
    page.stays_hidden = page.tree.descendants(DOCUMENT).filter(lies_over).collect();
    let count = page.warnings.len();
    let mut styles = compute(page, size);
    if !page.stays_hidden.is_empty() && is_almost_blank(page, &styles) {
        page.lays_down = true;
        styles = compute(page, size);
    }
    // Its style sheets were read twice, and what went wrong with them is said once.
    page.warnings.truncate(count);
    styles
}

/// Whether less than a tenth of the words can be seen, and a script is there that may show the others.
fn is_almost_blank(page: &Page, styles: &Styles) -> bool {
    let tree = &page.tree;
    let is_one_of = |node: NodeId, names: &[Name]| tree.element(node).is_some_and(|e| e.ns == Ns::Html && names.contains(&e.name));
    if !tree.descendants(DOCUMENT).any(|node| is_one_of(node, &[n::SCRIPT])) {
        return false;
    }
    let (mut shown, mut hidden) = (0, 0);
    let mut clear = HashSet::new();
    for node in tree.descendants(DOCUMENT) {
        let is_in_clear = tree[node].parent.is_some_and(|parent| clear.contains(&parent));
        if is_in_clear || styles.get(node).is_some_and(|style| style.paint.opacity == 0.0) {
            clear.insert(node);
        }
        let (Data::Text(text), Some(parent)) = (&tree[node].data, tree[node].parent) else { continue };
        // Nobody misses the text of these.
        if is_one_of(parent, &[n::SCRIPT, n::STYLE, n::TITLE, n::TEMPLATE, n::NOSCRIPT, n::OPTION, n::TEXTAREA]) {
            continue;
        }
        let is_shown = styles.get(parent).is_some_and(|style| !clear.contains(&parent) && !style.layout.is_hidden && style.text.visibility == Visibility::Visible);
        *(if is_shown { &mut shown } else { &mut hidden }) += text.split_whitespace().count();
    }
    hidden >= 100 && shown * 9 < hidden
}

/// Whether a style sheet hides something with this.
fn hides(declaration: &Declaration) -> bool {
    let Value::Tokens(tokens) = &declaration.value else { return false };
    let is_word = |words: &[&str]| matches!(&**tokens, [Token::Ident(word)] if words.iter().any(|known| word.eq_ignore_ascii_case(known)));
    match declaration.target {
        Target::Prop(Prop::Display) => is_word(&["none"]),
        Target::Prop(Prop::Visibility) => is_word(&["hidden", "collapse"]),
        _ => is_clear(declaration),
    }
}

/// Whether it makes something clear as glass.
fn is_clear(declaration: &Declaration) -> bool {
    let is_zero = |token: &Token| match token {
        Token::Number(number) => number.value == 0.0,
        Token::Percent(value) => *value == 0.0,
        _ => false,
    };
    declaration.target == Target::Prop(Prop::Opacity) && matches!(&declaration.value, Value::Tokens(tokens) if matches!(&**tokens, [token] if is_zero(token)))
}

/// The style of every element of a page, for a window of this size.
pub fn compute(page: &mut Page, size: (u32, u32)) -> Styles {
    let sheets = load::style_sheets(page);
    let (styles, warnings) = {
        let facts = Facts::new(&page.tree);
        let mut rules = Rules {
            facts: &facts,
            page,
            names: Names::new(),
            fonts: if page.is_plain { Fonts::default() } else { Fonts::new(font_loader(page), letters(page)) },
            view: (size.0 as f64, size.1 as f64),
            first: Rc::new(Computed::first()),
            no_border: no_border(),
            rules: Vec::new(),
            blocks: Vec::new(),
            layers: vec![Layer { name: "".into(), children: Vec::new(), rank: 0 }],
            registered: HashMap::new(),
            shows: HashMap::new(),
            warnings: Vec::new(),
            imports: 0,
            depth: 0,
            body_color: Cell::new(None),
        };
        rules.sheet(DEFAULT, &page.url, Origin::Browser, 0, &mut Vec::new());
        for sheet in sheets {
            let media = Sheet::new(&sheet.media);
            if conditions::media(&media.tokens, &rules.context()) {
                rules.sheet(&sheet.css, &sheet.url, Origin::Author, 0, &mut vec![sheet.url.to_string()]);
            }
        }
        rules.rank(0, &mut 0);
        rules.styles()
    };
    page.warnings.extend(warnings);
    styles
}

/// The fonts are loaded when a text needs them, and the last ones only in the layout.
fn font_loader(page: &Page) -> Load {
    let (from, root, files) = (page.url.clone(), page.root.clone(), page.files.clone());
    Box::new(move |url| {
        let url = url::parse(url, None).ok_or(format!("not a valid address: {url}"))?;
        load::load_part(&url, &from, root.as_deref(), &files, false).map(|(_, _, bytes)| bytes)
    })
}

/// Every character of the page, and a space, which gives a line its height.
fn letters(page: &Page) -> std::collections::HashSet<char> {
    let texts = page.tree.descendants(DOCUMENT).filter_map(|node| if let Data::Text(text) = &page.tree[node].data { Some(text.chars()) } else { None });
    texts.flatten().chain([' ']).collect()
}

/// var() needs a name with two dashes, and env() any name.
pub fn is_var_valid(tokens: &[Token]) -> bool {
    tokens.iter().enumerate().all(|(i, token)| {
        let Token::Function(name) = token else { return true };
        let is_var = name.eq_ignore_ascii_case("var");
        if !is_var && !name.eq_ignore_ascii_case("env") {
            return true;
        }
        let Some((_, mut inside)) = Cursor::new(&tokens[i..]).block() else { return false };
        let has_name = inside.ident().is_some_and(|name| !is_var || (name.starts_with("--") && name.len() > 2));
        has_name && (inside.is_done() || *inside.tokens.first().unwrap_or(&Token::Bad) == Token::Comma)
    })
}

/// Reading sheets.
impl<'a> Rules<'a> {
    /// What values mean before there is an element: in conditions, and to see if a declaration is valid.
    fn context(&self) -> Context<'_> {
        Context {
            fonts: &self.fonts,
            font: &self.first.font,
            root: &self.first.font,
            is_vertical: false,
            view: self.view,
            quirks: false,
            is_dark: false,
            color: Color::BLACK,
            parts: &[],
            is_own: Cell::new(false),
            attrs: &|_| None,
        }
    }

    fn sheet(&mut self, css: &str, base: &Url, origin: Origin, layer: usize, chain: &mut Vec<String>) {
        let sheet = Sheet::new(css);
        let mut namespaces = Namespaces::new();
        // Imports come first, then namespaces, and @layer without a block may stand before them.
        let (mut may_import, mut may_name) = (true, true);
        let items = sheet.items(sheet.all(), true);
        let mut start = 0;
        for item in &items {
            let (word, prelude) = match item {
                Item::At { name, prelude, block: None } => (name.to_ascii_lowercase(), prelude.clone()),
                _ => break,
            };
            let tokens = &sheet.tokens[sheet.trim(prelude)];
            match word.as_str() {
                "import" if may_import => self.import(tokens, base, origin, layer, chain),
                "namespace" if may_name => {
                    may_import = false;
                    let mut c = Cursor::new(tokens);
                    let prefix = c.ident().cloned().unwrap_or("".into());
                    let address = c.text().cloned().or_else(|| match c.next() {
                        Some(Token::Url(url)) => Some(url.clone()),
                        _ => None,
                    });
                    if let Some(address) = address {
                        namespaces.push((prefix, address));
                    }
                }
                "layer" => self.name_layers(tokens, layer),
                "charset" | "import" | "namespace" => {}
                _ => (may_import, may_name) = (false, false),
            }
            start += 1;
        }
        let place = Place { sheet: &sheet, base, origin, layer, namespaces: &namespaces, parent: None };
        self.body(&place, &items[start..], &None);
    }

    fn import(&mut self, tokens: &[Token], base: &Url, origin: Origin, layer: usize, chain: &mut Vec<String>) {
        let mut c = Cursor::new(tokens);
        let whole = declarations::with_whole_urls(tokens, base);
        let mut address = Cursor::new(&whole);
        let href = match address.next() {
            Some(Token::Text(text)) => text.clone(),
            Some(Token::Url(url)) => url.clone(),
            _ => return,
        };
        c.component();
        let mut into = layer;
        if c.keyword("layer") {
            into = self.layer(layer, None);
        } else if let Some(inside) = c.function("layer") {
            let Some(names) = layer_names(inside.tokens) else { return };
            into = names.into_iter().fold(layer, |parent, name| self.layer(parent, Some(name)));
        }
        if let Some(inside) = c.function("supports") {
            let fits = {
                let (none, context) = (Namespaces::new(), || self.context());
                let support = self.support(&none, &context);
                support.declaration(inside.tokens).unwrap_or_else(|| support.fits(inside.tokens))
            };
            if !fits {
                return;
            }
        }
        if !conditions::media(c.tokens, &self.context()) {
            return;
        }
        let Some(url) = url::parse(&href, Some(base)) else { return };
        // One that leads back to itself is left out.
        let name = url.to_string();
        if chain.contains(&name) {
            return;
        }
        self.imports += 1;
        if self.imports > MOST_IMPORTS {
            if self.imports == MOST_IMPORTS + 1 {
                self.warnings.push(format!("more than {MOST_IMPORTS} imports of style sheets, the rest is left out"));
            }
            return;
        }
        match load::style_sheet(&url, base, self.page) {
            Ok((url, css)) => {
                chain.push(name);
                self.sheet(&css, &url, origin, into, chain);
                chain.pop();
            }
            Err(why) => self.warnings.push(format!("no style sheet: {why}")),
        }
    }

    fn support<'b, 'c>(&'b self, namespaces: &'b Namespaces, context: &'b dyn Fn() -> Context<'c>) -> Support<'b, 'c> {
        Support { names: &self.names, facts: self.facts, namespaces, context }
    }

    /// The layer with this name in its parent, or a new one.
    fn layer(&mut self, parent: usize, name: Option<Rc<str>>) -> usize {
        if let Some(name) = &name
            && let Some(known) = self.layers[parent].children.iter().find(|child| self.layers[**child].name == *name)
        {
            return *known;
        }
        self.layers.push(Layer { name: name.unwrap_or("".into()), children: Vec::new(), rank: 0 });
        let new = self.layers.len() - 1;
        self.layers[parent].children.push(new);
        new
    }

    fn name_layers(&mut self, tokens: &[Token], layer: usize) {
        let mut c = Cursor::new(tokens);
        let lists: Option<Vec<_>> = std::iter::from_fn(|| c.part()).map(|part| layer_names(part.tokens)).collect();
        for names in lists.unwrap_or_default() {
            names.into_iter().fold(layer, |parent, name| self.layer(parent, Some(name)));
        }
    }

    /// Layers win in the order in which they first appear, and what stands in none of the inner ones wins over them.
    fn rank(&mut self, layer: usize, next: &mut i64) {
        for child in self.layers[layer].children.clone() {
            self.rank(child, next);
        }
        self.layers[layer].rank = *next;
        *next += 1;
    }

    /// What stands in a block or in a sheet. The selectors are those of the rule around it.
    fn body(&mut self, place: &Place, items: &[Item], selectors: &Option<Rc<[Selector]>>) {
        // The sheet itself is the first body, around all blocks.
        if self.depth > MAX_DEPTH {
            return;
        }
        self.depth += 1;
        let mut block = Vec::new();
        for item in items {
            if let Item::Declaration { name, value, important } = item {
                self.declaration(place, name, value.clone(), *important, &mut block);
                continue;
            }
            // What follows a nested rule counts after it.
            self.close(place, &mut block, selectors);
            match item {
                Item::Rule { prelude, block } => {
                    let parser = Parser {
                        facts: self.facts,
                        namespaces: place.namespaces,
                        parent: place.parent.clone(),
                        is_strict: false,
                        has_parent: Cell::new(false),
                        in_has: Cell::new(false),
                    };
                    let mut c = Cursor::new(&place.sheet.tokens[place.sheet.trim(prelude.clone())]);
                    let Some(list) = parser.list(&mut c) else { continue };
                    let list: Rc<[Selector]> = list.into();
                    let items = place.sheet.items(block.clone(), false);
                    let has_rules = items.iter().any(|item| !matches!(item, Item::Declaration { .. }));
                    if !has_rules && list.iter().all(Selector::is_hopeless) {
                        continue;
                    }
                    let place = Place { parent: Some(list.clone()), ..*place };
                    self.body(&place, &items, &Some(list));
                }
                Item::At { name, prelude, block } => {
                    self.at_rule(place, name, prelude.clone(), block.clone(), selectors)
                }
                Item::Declaration { .. } => {}
            }
        }
        self.close(place, &mut block, selectors);
        self.depth -= 1;
    }

    fn close(&mut self, place: &Place, block: &mut Vec<Declaration>, selectors: &Option<Rc<[Selector]>>) {
        let block = std::mem::take(block);
        let Some(list) = selectors.as_ref().filter(|_| !block.is_empty()) else { return };
        self.blocks.push(Rc::new(block));
        for (index, selector) in list.iter().enumerate() {
            if !selector.is_hopeless() && selector.pseudo != Some(Pseudo::Other) {
                self.rules.push(Rule {
                    list: list.clone(),
                    index,
                    block: self.blocks.len() - 1,
                    origin: place.origin,
                    layer: place.layer,
                });
            }
        }
    }

    fn declaration(&self, place: &Place, name: &str, value: Range, important: bool, out: &mut Vec<Declaration>) {
        let tokens = declarations::with_whole_urls(&place.sheet.tokens[value], place.base);
        let count = out.len();
        declarations::read(&self.names, name, tokens, important, self.facts.quirks, &mut self.context(), out);
        if self.page.shows_hidden && place.origin == Origin::Author && out[count..].iter().any(hides) {
            out.truncate(count);
        }
    }

    fn at_rule(
        &mut self,
        place: &Place,
        name: &str,
        prelude: Range,
        block: Option<Range>,
        selectors: &Option<Rc<[Selector]>>,
    ) {
        let sheet = place.sheet;
        let tokens = &sheet.tokens[sheet.trim(prelude)];
        let name = name.to_ascii_lowercase();
        let Some(block) = block else {
            if name == "layer" && selectors.is_none() {
                self.name_layers(tokens, place.layer);
            }
            return;
        };
        match name.as_str() {
            "media" | "supports" | "quirks" => {
                let fits = match name.as_str() {
                    "media" => conditions::media(tokens, &self.context()),
                    "supports" => self.support(place.namespaces, &|| self.context()).fits(tokens),
                    // Our own word, for our own sheet.
                    _ => place.origin == Origin::Browser && self.facts.quirks,
                };
                if fits {
                    self.body(place, &sheet.items(block, selectors.is_none()), selectors);
                }
            }
            "layer" => {
                let layer = if tokens.is_empty() {
                    self.layer(place.layer, None)
                } else {
                    let Some(names) = layer_names(tokens) else { return };
                    names.into_iter().fold(place.layer, |parent, name| self.layer(parent, Some(name)))
                };
                let place = Place { layer, parent: place.parent.clone(), ..*place };
                self.body(&place, &sheet.items(block, selectors.is_none()), selectors);
            }
            "font-face" if selectors.is_none() => {
                let descriptors = sheet.items(block, false).into_iter().filter_map(|item| match item {
                    Item::Declaration { name, value, .. } => Some((
                        name.to_ascii_lowercase(),
                        declarations::with_whole_urls(&sheet.tokens[value], place.base),
                    )),
                    _ => None,
                });
                self.fonts.web.extend(web_font(&descriptors.collect::<Vec<_>>()));
            }
            "keyframes" | "-webkit-keyframes" => {
                let (Some(Token::Ident(name) | Token::Text(name)), mut shows) = (tokens.first(), (false, false)) else { return };
                for item in sheet.items(block, false) {
                    let Item::Rule { prelude, block } = item else { continue };
                    let is_end = |token: &Token| matches!(token, Token::Percent(100.0)) || matches!(token, Token::Ident(word) if word.eq_ignore_ascii_case("to"));
                    let is_end = sheet.tokens[prelude].iter().any(is_end);
                    let mut found = Vec::new();
                    for item in sheet.items(block, false) {
                        if let Item::Declaration { name, value, .. } = item {
                            self.declaration(place, &name, value, false, &mut found);
                        }
                    }
                    let is_seen = found.iter().any(|declaration| declaration.target == Target::Prop(Prop::Opacity) && !is_clear(declaration));
                    shows = (shows.0 || is_end && is_seen, shows.1 || is_seen);
                }
                self.shows.insert(name.clone(), shows);
            }
            "property" if selectors.is_none() => {
                if let [Token::Ident(name)] = tokens
                    && name.starts_with("--")
                {
                    self.register(sheet, name, block);
                }
            }
            _ => {}
        }
    }

    fn register(&mut self, sheet: &Sheet, name: &Rc<str>, block: Range) {
        let (mut syntax, mut inherits, mut first) = (None, None, None);
        for item in sheet.items(block, false) {
            let Item::Declaration { name, value, .. } = item else { continue };
            let tokens = &sheet.tokens[value];
            match (name.to_ascii_lowercase().as_str(), tokens) {
                ("syntax", [Token::Text(text)]) => syntax = Some(text.clone()),
                ("inherits", [Token::Ident(word)]) if word.eq_ignore_ascii_case("true") => inherits = Some(true),
                ("inherits", [Token::Ident(word)]) if word.eq_ignore_ascii_case("false") => inherits = Some(false),
                ("initial-value", tokens) => first = Some(tokens),
                _ => {}
            }
        }
        let (Some(syntax), Some(inherits)) = (syntax, inherits) else { return };
        let first = match first {
            Some(tokens) => match typed(&syntax, tokens, &self.context()) {
                Some(tokens) => Some(tokens),
                None => return,
            },
            None if syntax.trim() == "*" => None,
            None => return,
        };
        self.registered.insert(name.clone(), Registered { syntax, inherits, first });
    }
}

fn layer_names(tokens: &[Token]) -> Option<Vec<Rc<str>>> {
    let mut c = Cursor::new(tokens);
    let mut names = vec![c.ident()?.clone()];
    while let [Token::Delim('.'), Token::Ident(name), rest @ ..] = c.tokens {
        names.push(name.clone());
        c.tokens = rest;
    }
    c.is_done().then_some(names)
}

/// The value of a registered property as its syntax has it, with lengths in pixels. None if it does not fit.
fn typed(syntax: &str, tokens: &[Token], x: &Context) -> Option<Rc<[Token]>> {
    if syntax.trim() == "*" {
        return Some(tokens.into());
    }
    let one = |c: &mut Cursor, kind: &str| -> Option<Vec<Token>> {
        let before = c.tokens;
        let mut text = String::new();
        let mut print = |length: Length| length.print(&mut text);
        match kind {
            "<length>" => print(Length::Px(x.px(c)?)),
            "<length-percentage>" => print(x.length(c)?),
            "<percentage>" => print(Length::Percent(x.percent(c)? as f32)),
            "<color>" => x.color(c)?.print(&mut text),
            "<number>" => return x.number(c).map(|_| before[..before.len() - c.tokens.len()].to_vec()),
            "<integer>" => return x.integer(c).map(|_| before[..before.len() - c.tokens.len()].to_vec()),
            "<angle>" | "<time>" | "<resolution>" | "<image>" | "<url>" | "<transform-function>" | "<string>" => {
                return c.component().map(<[Token]>::to_vec);
            }
            "<custom-ident>" => return c.ident().map(|name| vec![Token::Ident(name.clone())]),
            word => return c.keyword(word).then(|| vec![Token::Ident(word.into())]),
        }
        Some(Sheet::new(&text).tokens)
    };
    syntax.split('|').find_map(|kind| {
        let (kind, mut c) = (kind.trim(), Cursor::new(tokens));
        let (kind, many) =
            match kind.strip_suffix('+').map(|kind| (kind, '+')).or(kind.strip_suffix('#').map(|kind| (kind, '#'))) {
                Some((kind, mark)) => (kind, Some(mark)),
                None => (kind, None),
            };
        let mut out = one(&mut c, kind)?;
        while !c.is_done() {
            match many? {
                '#' => {
                    c.eat(&Token::Comma).then_some(())?;
                    out.push(Token::Comma);
                }
                _ => out.push(Token::Space),
            }
            out.extend(one(&mut c, kind)?);
        }
        Some(out.into())
    })
}

/// One block that speaks of an element, and how much it counts.
struct Run<'a> {
    block: &'a [Declaration],
    important: bool,
    origin: Origin,
    layer: i64,
}

/// The attributes of old HTML count less than any layer, and the attribute style more than all.
const HINTS: i64 = -1;
const INLINE: i64 = i64::MAX;

/// More tokens than any page needs, and few enough that a page that doubles them again and again does no harm.
const MOST_TOKENS: usize = 65_536;

/// Finding the styles.
impl Rules<'_> {
    fn styles(mut self) -> (Styles, Vec<String>) {
        let tree = self.facts.tree;
        let mut found: HashMap<Key, Vec<u32>> = HashMap::new();
        for (i, rule) in self.rules.iter().enumerate() {
            for key in rule.list[rule.index].keys() {
                found.entry(key).or_default().push(i as u32);
            }
        }
        let mut styles = Styles {
            pictures: Pictures::default(),
            elements: vec![None; tree.len()],
            pseudo: HashMap::new(),
            fonts: Fonts::default(),
        };
        let base = load::document_base(self.page);
        let mut texts: HashMap<(bool, String), usize> = HashMap::new();
        // Elements with the same parent style and the same rules have the same style.
        let mut shared: HashMap<(usize, n::Name, Vec<u32>), Rc<Computed>> = HashMap::new();
        let mut lists: HashMap<NodeId, Rc<Computed>> = HashMap::new();
        let mut root_font: Option<Rc<Font>> = None;
        let first = self.first.clone();
        for node in tree.descendants(DOCUMENT) {
            let Some(element) = tree.element(node) else { continue };
            let mut matched: Vec<u32> = Vec::new();
            for key in self.facts.keys(node) {
                let rules = found.get(&key).into_iter().flatten().copied();
                matched.extend(rules.filter(|i| {
                    let rule = &self.rules[*i as usize];
                    self.facts.matches(&rule.list[rule.index], node)
                }));
            }
            matched.sort_by_cached_key(|i| {
                let rule = &self.rules[*i as usize];
                (rule.origin, self.layers[rule.layer].rank, rule.list[rule.index].specificity, *i)
            });
            matched.dedup();
            let mut add = |is_hint: bool, css: String, rules: &mut Self| -> Option<usize> {
                if css.is_empty() {
                    return None;
                }
                let key = (is_hint, css);
                if let Some(known) = texts.get(&key) {
                    return Some(*known);
                }
                let sheet = Sheet::new(&key.1);
                let place = Place {
                    sheet: &sheet,
                    base: &base,
                    origin: Origin::Author,
                    layer: 0,
                    namespaces: &Vec::new(),
                    parent: None,
                };
                let mut block = Vec::new();
                for item in sheet.items(sheet.all(), false) {
                    if let Item::Declaration { name, value, important } = item {
                        rules.declaration(&place, &name, value, important, &mut block);
                    }
                }
                rules.blocks.push(Rc::new(block));
                texts.insert(key, rules.blocks.len() - 1);
                Some(rules.blocks.len() - 1)
            };
            let sized_by = pictures::sized_by(tree, node, || Screen::new((self.view.0 as u32, self.view.1 as u32)));
            let hint = add(true, hints::css(self.facts, node, sized_by), &mut self);
            let inline = add(false, tree.attr(node, n::STYLE).unwrap_or("").to_string(), &mut self);

            let parent = self.facts.parent(node).and_then(|parent| styles.get(parent)).cloned();
            let above = parent.as_ref().unwrap_or(&first);
            // What stands in a select is drawn in a list of its own, and takes its style from there.
            let is_in_select =
                self.facts.parent(node).filter(|up| tree.element(*up).is_some_and(|e| e.name == n::SELECT));
            let above = match is_in_select {
                Some(select) => &*lists.entry(select).or_insert_with(|| Rc::new(self.list_of(above))),
                None => above,
            };
            let (own, others): (Vec<u32>, Vec<u32>) = matched.into_iter().partition(|i| self.pseudo(*i).is_none());
            let mut key = own.clone();
            key.extend([u32::MAX, hint.map_or(u32::MAX, |i| i as u32), inline.map_or(u32::MAX, |i| i as u32)]);
            let key = (Rc::as_ptr(above) as usize, element.name, key);
            let style = match shared.get(&key) {
                Some(style) => style.clone(),
                None => {
                    let runs = self.runs(&own, hint, inline);
                    let (style, is_own) = self.apply(&runs, above, parent.is_none(), node, root_font.as_ref(), None);
                    let style = Rc::new(style);
                    if !is_own {
                        shared.insert(key, style.clone());
                    }
                    style
                }
            };
            if parent.is_none() {
                root_font = Some(style.font.clone());
            }
            for pseudo in [
                Pseudo::Before,
                Pseudo::After,
                Pseudo::Marker,
                Pseudo::FirstLetter,
                Pseudo::FirstLine,
                Pseudo::Placeholder,
            ] {
                let own: Vec<u32> = others.iter().copied().filter(|i| self.pseudo(*i) == Some(pseudo)).collect();
                if own.is_empty() {
                    continue;
                }
                let (part, _) =
                    self.apply(&self.runs(&own, None, None), &style, false, node, root_font.as_ref(), Some(pseudo));
                let is_empty = matches!(part.extra.content, Content::Normal | Content::None);
                if !(is_empty && matches!(pseudo, Pseudo::Before | Pseudo::After)) {
                    styles.pseudo.insert((node, pseudo), Rc::new(part));
                }
            }
            if element.name == n::BODY && self.body_color.get().is_none() {
                self.body_color.set(Some(style.text.color));
            }
            styles.elements[node.index()] = Some(style);
        }
        styles.fonts = self.fonts;
        (styles, self.warnings)
    }

    /// The style of the box between a select and its options.
    fn list_of(&self, select: &Computed) -> Computed {
        let mut style = Computed::child_of(select, &self.first);
        let layout = Rc::make_mut(&mut style.layout);
        layout.outer_mode = select.text.writing_mode;
        layout.is_hidden = select.layout.is_hidden;
        layout.display = Display::Contents;
        let text = Rc::make_mut(&mut style.text);
        (text.white_space_collapse, text.text_wrap_mode) = (WhiteSpaceCollapse::Collapse, TextWrapMode::Wrap);
        style
    }

    fn pseudo(&self, rule: u32) -> Option<Pseudo> {
        let rule = &self.rules[rule as usize];
        rule.list[rule.index].pseudo
    }

    /// All blocks for an element, the one that counts most first.
    fn runs(&self, matched: &[u32], hint: Option<usize>, inline: Option<usize>) -> Vec<Run<'_>> {
        let mut out: Vec<Run> = Vec::new();
        let run = |block: usize, important: bool, origin: Origin, layer: i64| {
            let block = &self.blocks[block][..];
            block.iter().any(|declaration| declaration.important == important).then_some(Run {
                block,
                important,
                origin,
                layer,
            })
        };
        let of_rule = |i: &u32, important: bool| {
            let rule = &self.rules[*i as usize];
            run(rule.block, important, rule.origin, self.layers[rule.layer].rank)
        };
        // What is important turns the order of origins and layers around.
        let split = matched.partition_point(|i| self.rules[*i as usize].origin == Origin::Browser);
        let (browser, author) = matched.split_at(split);
        out.extend(browser.iter().rev().filter_map(|i| of_rule(i, true)));
        out.extend(inline.and_then(|block| run(block, true, Origin::Author, INLINE)));
        let mut important: Vec<Run> = author.iter().rev().filter_map(|i| of_rule(i, true)).collect();
        important.sort_by_key(|run| run.layer);
        out.extend(important);
        out.extend(inline.and_then(|block| run(block, false, Origin::Author, INLINE)));
        out.extend(author.iter().rev().filter_map(|i| of_rule(i, false)));
        out.extend(hint.and_then(|block| run(block, false, Origin::Author, HINTS)));
        out.extend(browser.iter().rev().filter_map(|i| of_rule(i, false)));
        out
    }

    /// The style of an element, and whether it hangs on more than its parent and its rules.
    fn apply(
        &self,
        runs: &[Run],
        parent: &Rc<Computed>,
        is_root: bool,
        node: NodeId,
        root: Option<&Rc<Font>>,
        pseudo: Option<Pseudo>,
    ) -> (Computed, bool) {
        let tree = self.facts.tree;
        let mut style = Computed::child_of(parent, &self.first);
        let is_table = tree.element(node).is_some_and(|e| e.name == n::TABLE && e.ns == Ns::Html) && pseudo.is_none();
        if is_table {
            // Without a doctype a table takes the colour of the body and not of what is around it.
            if let Some(color) = self.body_color.get().filter(|_| self.facts.quirks) {
                Rc::make_mut(&mut style.text).color = color;
            }
            // The old attributes align a table and not what is in it.
            if matches!(
                parent.text.text_align,
                TextAlign::WebkitLeft | TextAlign::WebkitCenter | TextAlign::WebkitRight
            ) {
                Rc::make_mut(&mut style.text).text_align = TextAlign::Start;
            }
        }
        let attrs = |name: &str| {
            let name = tree.names.find(&name.to_ascii_lowercase())?;
            tree.attr(node, name).map(String::from)
        };
        let is_own = Cell::new(false);
        let root = root.cloned().unwrap_or(self.first.font.clone());
        style.custom = self.custom(runs, parent, &parent.font, &root);
        let custom = RefCell::new(style.custom.clone());
        let mut last_shorthand: Option<(*const Token, Vec<(Target, Option<Vec<Token>>)>)> = None;

        // The tokens of a value, once its var() are filled in.
        let mut tokens_of = |target: &Target, value: &Value, x: &mut Context| -> Result<Rc<[Token]>, Wide> {
            match value {
                Value::Wide(wide) => Err(*wide),
                Value::Tokens(tokens) => Ok(tokens.clone()),
                Value::Var(short, tokens) => {
                    let fill = |tokens: &[Token]| {
                        substitute(tokens, &mut |name| custom.borrow().get(name).cloned()).ok_or(Wide::Unset)
                    };
                    let Some(short) = short else {
                        let tokens = fill(tokens)?;
                        return match declarations::wide(&tokens) {
                            Some(wide) => Err(wide),
                            None => Ok(tokens.into()),
                        };
                    };
                    if last_shorthand.as_ref().is_none_or(|(last, _)| *last != tokens.as_ptr()) {
                        let filled = fill(tokens)?;
                        if let Some(wide) = declarations::wide(&filled) {
                            return Err(wide);
                        }
                        x.quirks = false;
                        let parts = declarations::expand(&self.names, short, &filled, x).unwrap_or_default();
                        last_shorthand = Some((tokens.as_ptr(), parts));
                    }
                    let parts = last_shorthand.as_ref().map_or(&[][..], |(_, parts)| parts);
                    match parts.iter().find(|(part, _)| part == target) {
                        Some((_, Some(tokens))) => Ok(tokens.clone().into()),
                        Some((_, None)) => Err(Wide::Initial),
                        None => Err(Wide::Unset),
                    }
                }
            }
        };

        let mut winners = self.winners(runs, None);
        if runs.iter().any(|run| run.block.iter().any(|d| matches!(d.target, Target::Logical(_)))) {
            // The sides hang on the writing mode, so that one is read before all others.
            for prop in [Prop::Direction, Prop::WritingMode] {
                if let Some((target, value)) = &winners[prop as usize] {
                    let mut x = self.context();
                    match tokens_of(target, value, &mut x) {
                        Ok(tokens) => drop(Computed::read(prop, &mut Cursor::new(&tokens), &x, Some(&mut style))),
                        Err(Wide::Initial) => style.copy(prop, &self.first),
                        Err(_) => {}
                    }
                }
            }
            winners = self.winners(runs, Some((style.text.writing_mode, style.text.direction)));
        }

        if self.facts.quirks {
            // Layout passes over some margins if the page has not set them itself.
            let is_usual = |prop: Prop| {
                winners[prop as usize].as_ref().is_some_and(|(_, value)| {
                    let usual = runs.iter().filter(|run| run.origin == Origin::Browser);
                    usual.flat_map(|run| run.block.iter()).any(|d| std::ptr::eq(&d.value, *value))
                })
            };
            let sides = [Prop::MarginTop, Prop::MarginRight, Prop::MarginBottom, Prop::MarginLeft].map(is_usual);
            if sides != [false; 4] {
                Rc::make_mut(&mut style.layout).usual_margins = sides;
            }
        }

        // The font itself is measured in the font of the parent, and all else in the new one.
        let mut around: Rc<Font> = parent.font.clone();
        let mut root = root;
        for (i, winner) in winners.iter().enumerate() {
            let (_, prop, is_inherited) = LONGHANDS[i];
            if prop == Prop::FontSize && is_monospace(&style.font) != is_monospace(&parent.font) {
                let font = Rc::make_mut(&mut around);
                // What is inherited keeps its word, and what an em is measured in does not.
                Rc::make_mut(&mut style.font).font_size =
                    other_size(font, is_monospace(&style.font), self.facts.quirks);
                font.size_word = None;
                font.font_size = other_size(font, is_monospace(&style.font), self.facts.quirks);
            }
            if prop == Prop::LineHeight {
                around = style.font.clone();
                if is_root {
                    root = style.font.clone();
                }
                if !self.registered.is_empty() {
                    // A typed one may be measured in the font of its own element.
                    style.custom = self.custom(runs, parent, &around, &root);
                    custom.replace(style.custom.clone());
                }
            }
            let Some((target, value)) = winner else { continue };
            let mut x = Context {
                fonts: &self.fonts,
                font: &around,
                root: &root,
                is_vertical: style.text.writing_mode != WritingMode::HorizontalTb,
                view: self.view,
                quirks: false,
                is_dark: style.text.color_scheme.is_dark(),
                color: if prop == Prop::Color { parent.text.color } else { style.text.color },
                parts: &[],
                is_own: is_own.clone(),
                attrs: &attrs,
            };
            match tokens_of(target, value, &mut x) {
                Ok(tokens) => {
                    x.quirks = self.facts.quirks && declarations::is_quirky(&Target::Prop(prop));
                    let mut c = Cursor::new(&tokens);
                    if prop == Prop::FontSize {
                        if let Some(size) = font_size(&mut c, &x, is_monospace(&style.font)).filter(|_| c.is_done()) {
                            let font = Rc::make_mut(&mut style.font);
                            (font.font_size, font.size_word, font.is_absolute) = (size.px, size.word, size.is_absolute);
                        }
                    } else {
                        Computed::read(prop, &mut c, &x, Some(&mut style));
                    }
                    is_own.set(is_own.get() || x.is_own.get());
                }
                Err(Wide::Initial) => {
                    style.copy(prop, &self.first);
                    if prop == Prop::FontSize {
                        let size = word_size(3, is_monospace(&style.font), self.facts.quirks);
                        let font = Rc::make_mut(&mut style.font);
                        (font.font_size, font.size_word, font.is_absolute) = (size, Some(3), false);
                    }
                }
                Err(Wide::Inherit) if !is_inherited => style.copy(prop, parent),
                // The style started from the value of the parent, or from the first one, so nothing is left to do.
                Err(_) => {}
            }
        }
        self.finish(&mut style, parent, is_root, node, pseudo);
        (style, is_own.get())
    }

    /// For each property the declaration that counts, and the name under which it was written.
    fn winners<'b>(
        &self,
        runs: &'b [Run<'b>],
        sides: Option<(WritingMode, super::properties::Direction)>,
    ) -> Vec<Option<(Target, &'b Value)>> {
        #[derive(Clone, Copy)]
        enum Slot {
            Open,
            Done,
            /// Goes back behind the page, or behind one layer. Chromium then passes over the higher layers too, which matters for what is important.
            SkipOrigin,
            SkipLayer(Origin, i64),
        }
        let mut slots = vec![Slot::Open; LONGHANDS.len()];
        let mut out: Vec<Option<(Target, &Value)>> = vec![None; LONGHANDS.len()];
        for run in runs {
            for declaration in run.block.iter().rev().filter(|declaration| declaration.important == run.important) {
                let mut offer = |i: usize| {
                    match slots[i] {
                        Slot::Done => return,
                        Slot::SkipOrigin if run.origin == Origin::Author => return,
                        Slot::SkipLayer(origin, layer) if origin == run.origin && run.layer >= layer => return,
                        _ => {}
                    }
                    slots[i] = match declaration.value {
                        Value::Wide(Wide::Revert) if run.origin == Origin::Author => Slot::SkipOrigin,
                        Value::Wide(Wide::RevertLayer) => Slot::SkipLayer(run.origin, run.layer),
                        _ => {
                            out[i] = Some((declaration.target.clone(), &declaration.value));
                            Slot::Done
                        }
                    };
                };
                match &declaration.target {
                    Target::Prop(prop) => offer(*prop as usize),
                    Target::Logical(line) => {
                        if let Some((mode, direction)) = sides {
                            offer(declarations::physical(*line, mode, direction) as usize);
                        }
                    }
                    Target::All => (0..LONGHANDS.len())
                        .filter(|i| !matches!(LONGHANDS[*i].1, Prop::Direction | Prop::UnicodeBidi))
                        .for_each(offer),
                    Target::Custom(_) => {}
                }
            }
        }
        out
    }

    /// The custom properties of an element, with all var() filled in.
    fn custom(&self, runs: &[Run], parent: &Computed, font: &Rc<Font>, root: &Rc<Font>) -> Rc<Custom> {
        let mut wanted: HashMap<&Rc<str>, (&Value, bool)> = HashMap::new();
        let mut skipped: HashMap<&Rc<str>, (Origin, Option<i64>)> = HashMap::new();
        for run in runs {
            for declaration in run.block.iter().rev().filter(|declaration| declaration.important == run.important) {
                let Target::Custom(name) = &declaration.target else { continue };
                if wanted.contains_key(name) {
                    continue;
                }
                if let Some((origin, layer)) = skipped.get(name)
                    && *origin == run.origin
                    && layer.is_none_or(|layer| run.layer >= layer)
                {
                    continue;
                }
                match declaration.value {
                    Value::Wide(Wide::Revert) => drop(skipped.insert(name, (run.origin, None))),
                    Value::Wide(Wide::RevertLayer) => drop(skipped.insert(name, (run.origin, Some(run.layer)))),
                    _ => drop(wanted.insert(name, (&declaration.value, false))),
                }
            }
        }
        if wanted.is_empty() && self.registered.is_empty() {
            return parent.custom.clone();
        }
        let mut out: Custom = (*parent.custom).clone();
        for (name, registered) in &self.registered {
            if !registered.inherits || !out.contains_key(name) {
                match &registered.first {
                    Some(first) => drop(out.insert(name.clone(), first.clone())),
                    None => drop(out.remove(name)),
                }
            }
        }
        let start = out.clone();
        let mut finder = Finder {
            wanted: &wanted,
            start: &start,
            parent: &parent.custom,
            rules: self,
            root,
            font,
            done: HashMap::new(),
            open: Vec::new(),
            rings: Vec::new(),
        };
        for name in wanted.keys() {
            match finder.find(name) {
                Some(tokens) => drop(out.insert((*name).clone(), tokens)),
                None => drop(out.remove(*name)),
            }
        }
        Rc::new(out)
    }

    /// An animation whose frames are not there is taken for one that shows something, because a script may bring them.
    fn is_faded_in(&self, names: &Words) -> bool {
        let known: Vec<_> = names.0.split(' ').filter_map(|name| self.shows.get(name)).collect();
        let is_shown = |(at_end, ever): &&(bool, bool)| *at_end || *ever && names.has("infinite");
        if known.is_empty() { !names.has("none") && *names.0 != *"" } else { known.iter().any(is_shown) }
    }

    /// What hangs on several properties at once, or on the parent.
    fn finish(&self, style: &mut Computed, parent: &Computed, is_root: bool, node: NodeId, pseudo: Option<Pseudo>) {
        let first = &self.first;
        if !Rc::ptr_eq(&style.layout, &first.layout)
            || is_root
            || parent.layout.blockifies
            || parent.layout.is_hidden
            || style.text.writing_mode != outer_mode(parent)
        {
            let stays_hidden = pseudo.is_none() && self.page.stays_hidden.contains(&node);
            if stays_hidden && self.page.lays_down {
                Rc::make_mut(&mut style.layout).position = Position::Static;
            }
            let is_away = matches!(style.layout.position, Position::Absolute | Position::Fixed);
            let own = style.layout.display;
            let layout = Rc::make_mut(&mut style.layout);
            layout.own_display = own;
            if is_away {
                layout.float = Float::None;
            }
            if own == Display::Contents && pseudo.is_none() && (is_root || is_without_box(self.facts, node)) {
                layout.display = if is_root { Display::Block } else { Display::None };
            }
            if stays_hidden && !self.page.lays_down {
                layout.display = Display::None;
            }
            let is_legend = pseudo.is_none() && self.facts.tree.element(node).is_some_and(|e| e.name == n::LEGEND);
            if is_away || layout.float != Float::None || is_root || parent.layout.blockifies || is_legend {
                layout.display = as_block(layout.display);
            }
            if pseudo.is_none() && !style.extra.appearance.has("none") && is_control(self.facts, node) {
                layout.display = as_control(layout.display);
                if self.facts.is_drop_down(node) {
                    Rc::make_mut(&mut style.font).line_height = LineHeight::Normal;
                }
            }
            // The parts of a table run as the table does, whatever they say.
            use Display::*;
            if matches!(
                layout.display,
                TableRow | TableRowGroup | TableHeaderGroup | TableFooterGroup | TableColumn | TableColumnGroup
            ) && style.text.writing_mode != outer_mode(parent)
            {
                Rc::make_mut(&mut style.text).writing_mode = outer_mode(parent);
            }
            // The old way to cut a text after some lines makes a box of its own kind.
            if layout.display == Display::WebkitBox
                && style.flex.line_clamp.is_some()
                && style.flex.box_orient == BoxOrient::Vertical
            {
                layout.display = Display::FlowRoot;
            }
            // A line cannot hold text that runs another way, but a box can.
            if layout.display == Display::Inline && style.text.writing_mode != outer_mode(parent) && !is_root {
                layout.display = Display::InlineBlock;
            }
            layout.outer_mode = outer_mode(parent);
            layout.is_hidden = parent.layout.is_hidden || layout.display == Display::None;
            let is_in_math = matches!(parent.layout.display, Display::Math | Display::BlockMath);
            layout.is_item =
                (parent.layout.blockifies || is_in_math) && !is_away && !layout.is_hidden && own != Display::Contents;
            let is_math = self.facts.tree.element(node).is_some_and(|e| e.ns == Ns::Math);
            match layout.display {
                Math if !is_math => layout.display = Inline,
                BlockMath if !is_math => layout.display = Block,
                _ => {}
            }
            layout.blockifies = match layout.display {
                Contents => parent.layout.blockifies,
                Flex | InlineFlex | Grid | InlineGrid => true,
                _ => false,
            };
            if layout.overflow_x == Overflow::Visible
                && self.facts.tree.element(node).is_some_and(|e| e.name == n::TEXTAREA && pseudo.is_none())
            {
                layout.overflow_x = Overflow::Auto;
            }
            // A box that scrolls in one direction cannot let the other one spill.
            let scrolls = |overflow: Overflow| !matches!(overflow, Overflow::Visible | Overflow::Clip);
            let (x, y) = (layout.overflow_x, layout.overflow_y);
            let fix = |overflow: Overflow, other: Overflow| match overflow {
                Overflow::Visible if scrolls(other) => Overflow::Auto,
                overflow => overflow,
            };
            (layout.overflow_x, layout.overflow_y) = (fix(x, y), fix(y, x));
        }
        // Nothing moves here. What begins clear as glass and is faded in stands as it is at the end.
        if style.paint.opacity == 0.0 && self.is_faded_in(&style.extra.animation_name) {
            Rc::make_mut(&mut style.paint).opacity = 1.0;
        }
        let border = &style.border;
        let is_none = |line: Line| matches!(line, Line::None | Line::Hidden);
        let nones =
            [border.border_top_style, border.border_right_style, border.border_bottom_style, border.border_left_style]
                .map(is_none);
        let widths =
            [border.border_top_width, border.border_right_width, border.border_bottom_width, border.border_left_width];
        if nones.iter().zip(widths).any(|(is_none, width)| *is_none && width != Px(0.0)) {
            if Rc::ptr_eq(&style.border, &first.border) {
                style.border = self.no_border.clone();
            } else {
                let border = Rc::make_mut(&mut style.border);
                let widths = [
                    &mut border.border_top_width,
                    &mut border.border_right_width,
                    &mut border.border_bottom_width,
                    &mut border.border_left_width,
                ];
                for (width, is_none) in widths.into_iter().zip(nones) {
                    if is_none {
                        *width = Px(0.0);
                    }
                }
            }
        }
        let align = match (style.text.text_align, parent.text.text_align) {
            (TextAlign::ThCenter, TextAlign::Start) => TextAlign::Center,
            (TextAlign::ThCenter, of_parent) => of_parent,
            (TextAlign::MatchParent, of_parent) => match (of_parent, parent.text.direction) {
                (TextAlign::Start, super::properties::Direction::Ltr)
                | (TextAlign::End, super::properties::Direction::Rtl) => TextAlign::Left,
                (TextAlign::Start | TextAlign::End, _) => TextAlign::Right,
                _ => of_parent,
            },
            _ => return,
        };
        Rc::make_mut(&mut style.text).text_align = align;
    }
}

/// The writing mode of the box around the children of an element.
fn outer_mode(parent: &Computed) -> WritingMode {
    if parent.layout.display == Display::Contents { parent.layout.outer_mode } else { parent.text.writing_mode }
}

fn no_border() -> Rc<Border> {
    let mut border = (*Computed::first().border).clone();
    let none = Px(0.0);
    (border.border_top_width, border.border_right_width, border.border_bottom_width, border.border_left_width) =
        (none, none, none, none);
    Rc::new(border)
}

fn is_monospace(font: &Font) -> bool {
    matches!(&font.font_family[..], [Family::Generic(name)] if **name == *"monospace")
}

/// The size of a font when the family goes from a usual one to monospace alone, or back.
fn other_size(font: &Font, is_monospace: bool, is_quirky: bool) -> f32 {
    match font.size_word {
        Some(word) => word_size(word, is_monospace, is_quirky),
        None if font.is_absolute => font.font_size,
        None if is_monospace => font.font_size * 13.0 / 16.0,
        None => font.font_size * 16.0 / 13.0,
    }
}

/// Elements that are a picture, a control or a break have no contents to show in their place.
fn is_without_box(facts: &Facts, node: NodeId) -> bool {
    facts.tree.element(node).is_some_and(|e| {
        let is_other = matches!(facts.tree.names.text(e.name), "audio" | "canvas" | "meter" | "frame");
        e.ns == Ns::Html
            && (is_other
                || matches!(
                    e.name,
                    n::IMG
                        | n::BR
                        | n::WBR
                        | n::INPUT
                        | n::TEXTAREA
                        | n::SELECT
                        | n::IFRAME
                        | n::EMBED
                        | n::OBJECT
                        | n::VIDEO
                        | n::PROGRESS
                ))
    })
}

/// Form controls, which are drawn as a whole.
fn is_control(facts: &Facts, node: NodeId) -> bool {
    facts.tree.element(node).is_some_and(|e| {
        e.ns == Ns::Html
            && (matches!(e.name, n::BUTTON | n::SELECT | n::TEXTAREA | n::PROGRESS)
                || (e.name == n::INPUT
                    && !facts.tree.attr(node, n::TYPE).is_some_and(|kind| kind.eq_ignore_ascii_case("image")))
                || facts.tree.names.text(e.name) == "meter")
    })
}

/// A control is never a line of text, a table or a list item.
fn as_control(display: Display) -> Display {
    use Display::*;
    match display {
        Table | ListItem => Block,
        Inline | InlineTable | TableRowGroup | TableHeaderGroup | TableFooterGroup | TableRow | TableCell
        | TableColumn | TableColumnGroup | TableCaption => InlineBlock,
        display => display,
    }
}

fn as_block(display: Display) -> Display {
    use Display::*;
    match display {
        Inline | InlineBlock | TableRowGroup | TableHeaderGroup | TableFooterGroup | TableRow | TableCell
        | TableColumn | TableColumnGroup | TableCaption | RubyText => Block,
        InlineListItem => ListItem,
        InlineBlockListItem => FlowRootListItem,
        InlineFlex => Flex,
        InlineGrid => Grid,
        InlineTable => Table,
        Ruby => BlockRuby,
        Math => BlockMath,
        WebkitInlineBox => WebkitBox,
        display => display,
    }
}

/// Fills in the custom properties of one element, each when the first one asks for it.
struct Finder<'a> {
    wanted: &'a HashMap<&'a Rc<str>, (&'a Value, bool)>,
    start: &'a Custom,
    parent: &'a Custom,
    rules: &'a Rules<'a>,
    root: &'a Rc<Font>,
    font: &'a Rc<Font>,
    done: HashMap<Rc<str>, Option<Rc<[Token]>>>,
    open: Vec<Rc<str>>,
    rings: Vec<Rc<str>>,
}

impl Finder<'_> {
    fn find(&mut self, name: &str) -> Option<Rc<[Token]>> {
        if let Some(known) = self.done.get(name) {
            return known.clone();
        }
        let Some((name, (value, _))) = self.wanted.get_key_value(&Rc::from(name)) else {
            return self.start.get(name).cloned();
        };
        // Whatever asks for itself has no value, and neither has anything on the way.
        if let Some(at) = self.open.iter().position(|open| open == *name) {
            self.rings.extend_from_slice(&self.open[at..]);
            return None;
        }
        let registered = self.rules.registered.get(&***name);
        let start = || self.start.get(&***name).cloned();
        let mut wide = None;
        let mut tokens = match value {
            Value::Wide(word) => {
                wide = Some(*word);
                None
            }
            Value::Tokens(tokens) => Some(tokens.clone()),
            Value::Var(_, tokens) => {
                self.open.push((*name).clone());
                let filled = substitute(tokens, &mut |name| self.find(name));
                self.open.pop();
                match filled {
                    Some(filled) => {
                        wide = declarations::wide(&filled);
                        Some(filled.into())
                    }
                    // A typed one falls back to where it started.
                    None if registered.is_some() => {
                        wide = Some(Wide::Unset);
                        None
                    }
                    None => None,
                }
            }
        };
        if let Some(wide) = wide {
            tokens = match wide {
                Wide::Initial => registered.and_then(|registered| registered.first.clone()),
                Wide::Inherit => self.parent.get(&***name).cloned(),
                _ => start(),
            };
        } else if let Some(registered) = registered
            && let Some(raw) = &tokens
        {
            let x = Context { font: self.font, root: self.root, ..self.rules.context() };
            tokens = typed(&registered.syntax, raw, &x).or_else(start);
        }
        if self.rings.contains(name) {
            tokens = None;
        }
        self.done.insert((*name).clone(), tokens.clone());
        tokens
    }
}

/// Puts values in the place of var() and env(). None if one is missing and has nothing to fall back to.
fn substitute(tokens: &[Token], find: &mut dyn FnMut(&str) -> Option<Rc<[Token]>>) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut c = Cursor::new(tokens);
    while let Some(token) = c.tokens.first() {
        let is = |word: &str| matches!(token, Token::Function(name) if name.eq_ignore_ascii_case(word));
        if !is("var") && !is("env") {
            out.push(token.clone());
            c.tokens = &c.tokens[1..];
            continue;
        }
        let (_, mut inside) = c.block()?;
        let name = inside.ident()?;
        let value = if is("var") {
            find(name)
        } else {
            // Nothing covers the edges of this screen.
            let is_edge = name.starts_with("safe-area-");
            is_edge.then(|| Rc::from(Sheet::new("0px").tokens))
        };
        match value {
            Some(value) => out.extend(value.iter().cloned()),
            None if inside.eat(&Token::Comma) => out.extend(substitute(inside.tokens, find)?),
            None => return None,
        }
        if out.len() > MOST_TOKENS {
            return None;
        }
    }
    Some(out)
}
