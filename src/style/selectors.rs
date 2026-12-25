//! Selectors: read from tokens, and matched from right to left.

use super::syntax::{Cursor, Token};
use crate::parse::names::{self as n, Name};
use crate::parse::tree::{AttrNs, Data, NodeId, Ns, Quirks, Tree};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// One selector without commas. The compounds stand from right to left.
pub struct Selector {
    compounds: Vec<Compound>,
    pub pseudo: Option<Pseudo>,
    pub specificity: u32,
}

struct Compound {
    simples: Vec<Simple>,
    /// What leads from here to the next compound, which stands to its left.
    combinator: Combinator,
}

#[derive(Clone, Copy, PartialEq)]
enum Combinator {
    Descendant,
    Child,
    Next,
    Later,
}

/// The parts of an element that have a style of their own. Styles of all others are read and dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pseudo {
    Before,
    After,
    Marker,
    FirstLetter,
    FirstLine,
    Placeholder,
    Other,
}

enum Simple {
    /// The name as written, and in small letters for elements of HTML.
    Type(Option<Name>, Option<Name>),
    Namespace(Option<Ns>),
    Id(u32),
    Class(u32),
    Attr(Attr),
    Is(Rc<[Selector]>),
    Not(Rc<[Selector]>),
    Has(Rc<[Selector]>),
    Nth {
        step: i32,
        offset: i32,
        from_end: bool,
        of_type: bool,
        of: Option<Rc<[Selector]>>,
    },
    Lang(Vec<String>),
    Dir(bool),
    State(State),
    /// The element that a selector in :has() starts from.
    Anchor,
    Never,
}

struct Attr {
    any_ns: bool,
    ns: AttrNs,
    name: Option<Name>,
    small: Option<Name>,
    test: Option<(char, Rc<str>)>,
    ignores_case: bool,
    /// HTML lets some attributes ignore the case, but only on its own elements.
    ignores_case_in_html: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Root,
    Empty,
    Link,
    Checked,
    Default,
    Disabled,
    Enabled,
    Required,
    Optional,
    ReadWrite,
    ReadOnly,
    PlaceholderShown,
    Open,
    Defined,
    Indeterminate,
    InRange,
    OutOfRange,
    Valid,
    Invalid,
    Muted,
    Paused,
}

const ONE_ID: u32 = 1 << 20;
const ONE_CLASS: u32 = 1 << 10;
const ONE_TYPE: u32 = 1;

/// What a tree tells once, so that matching need not ask again and again.
pub struct Facts<'a> {
    pub tree: &'a Tree,
    pub quirks: bool,
    /// Classes and ids as numbers, by node.
    classes: Vec<Box<[u32]>>,
    ids: Vec<u32>,
    places: Vec<Place>,
    words: HashMap<String, u32>,
    has: RefCell<HashMap<(*const Selector, NodeId), bool>>,
}

/// The place among the siblings, from 1 on, and how many there are. The second pair counts only the same kind of element.
#[derive(Clone, Copy, Default)]
struct Place {
    index: i32,
    count: i32,
    type_index: i32,
    type_count: i32,
}

/// Where a rule is found: by the most telling part of its rightmost compound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Id(u32),
    Class(u32),
    Type(Name),
    Any,
}

impl<'a> Facts<'a> {
    pub fn new(tree: &'a Tree) -> Facts<'a> {
        let quirks = tree.quirks == Quirks::Yes;
        let mut facts = Facts {
            tree,
            quirks,
            classes: vec![Box::new([]); tree.len()],
            ids: vec![0; tree.len()],
            places: vec![Place::default(); tree.len()],
            words: HashMap::new(),
            has: RefCell::default(),
        };
        for node in tree.all() {
            let children: Vec<(NodeId, Ns, Name)> =
                tree.children(node).filter_map(|id| tree.element(id).map(|e| (id, e.ns, e.name))).collect();
            let mut types: HashMap<(Ns, Name), i32> = HashMap::new();
            for (i, (child, ns, name)) in children.iter().enumerate() {
                let type_index = types.entry((*ns, *name)).or_default();
                *type_index += 1;
                let place =
                    Place { index: i as i32 + 1, count: children.len() as i32, type_index: *type_index, type_count: 0 };
                facts.places[child.index()] = place;
            }
            for (child, ns, name) in &children {
                facts.places[child.index()].type_count = types[&(*ns, *name)];
            }
            if tree.element(node).is_some() {
                facts.ids[node.index()] =
                    tree.attr(node, n::ID).filter(|id| !id.is_empty()).map_or(0, |id| facts.add_word(id));
                facts.classes[node.index()] = tree.classes(node).map(|class| facts.add_word(class)).collect();
            }
        }
        facts
    }

    fn add_word(&mut self, word: &str) -> u32 {
        let next = self.words.len() as u32 + 1;
        if self.quirks {
            return *self.words.entry(word.to_ascii_lowercase()).or_insert(next);
        }
        match self.words.get(word) {
            Some(number) => *number,
            None => *self.words.entry(word.to_string()).or_insert(next),
        }
    }

    fn word(&self, word: &str) -> Option<u32> {
        if self.quirks { self.words.get(&word.to_ascii_lowercase()) } else { self.words.get(word) }.copied()
    }

    /// All keys under which rules for this element can stand.
    pub fn keys(&self, node: NodeId) -> impl Iterator<Item = Key> + '_ {
        let classes = self.classes[node.index()].iter().map(|class| Key::Class(*class));
        let id = Some(self.ids[node.index()]).filter(|id| *id != 0).map(Key::Id);
        let name = self.tree.element(node).map(|e| Key::Type(e.name));
        classes.chain(id).chain(name).chain([Key::Any])
    }

    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.tree[node].parent.filter(|parent| self.tree.element(*parent).is_some())
    }

    fn previous(&self, node: NodeId) -> Option<NodeId> {
        let mut at = self.tree[node].previous;
        while let Some(node) = at
            && self.tree.element(node).is_none()
        {
            at = self.tree[node].previous;
        }
        at
    }

    fn is_html(&self, node: NodeId, name: Name) -> bool {
        self.tree.element(node).is_some_and(|e| e.ns == Ns::Html && e.name == name)
    }

    fn has_attr(&self, node: NodeId, name: Name) -> bool {
        self.tree.attr(node, name).is_some()
    }

    fn input_type(&self, node: NodeId) -> String {
        if self.is_html(node, n::INPUT) {
            self.tree.attr(node, n::TYPE).unwrap_or("text").to_ascii_lowercase()
        } else {
            String::new()
        }
    }

    fn above(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.parent(node), |node| self.parent(*node))
    }

    fn is_disabled(&self, node: NodeId) -> bool {
        let Some(name) = self.tree.element(node).filter(|e| e.ns == Ns::Html).map(|e| e.name) else { return false };
        if !is_control(name) && !matches!(name, n::FIELDSET | n::OPTION | n::OPTGROUP) {
            return false;
        }
        if self.has_attr(node, n::DISABLED) {
            return true;
        }
        if name == n::OPTION {
            return self
                .parent(node)
                .is_some_and(|parent| self.is_html(parent, n::OPTGROUP) && self.has_attr(parent, n::DISABLED));
        }
        // A disabled fieldset spares what stands in its first legend.
        let mut child = node;
        for parent in self.above(node) {
            if name != n::OPTGROUP && self.is_html(parent, n::FIELDSET) && self.has_attr(parent, n::DISABLED) {
                let legend = self.tree.children(parent).find(|child| self.is_html(*child, n::LEGEND));
                if legend != Some(child) {
                    return true;
                }
            }
            child = parent;
        }
        false
    }

    /// A select that shows one option and opens a list for the others.
    pub fn is_drop_down(&self, node: NodeId) -> bool {
        let word = |name: &str| self.tree.names.find(name).and_then(|name| self.tree.attr(node, name));
        self.is_html(node, n::SELECT)
            && word("multiple").is_none()
            && word("size").and_then(|size| size.trim().parse::<u32>().ok()).unwrap_or(0) <= 1
    }

    /// The options of a list, and which of them are chosen from the start.
    fn is_selected(&self, option: NodeId) -> bool {
        let Some(select) = self.above(option).find(|node| self.is_html(*node, n::SELECT)) else {
            return self.has_attr(option, n::SELECTED);
        };
        let word = |name: &str| self.tree.names.find(name).and_then(|name| self.tree.attr(select, name));
        if word("multiple").is_some() {
            return self.has_attr(option, n::SELECTED);
        }
        let options = || self.tree.descendants(select).filter(|node| self.is_html(*node, n::OPTION));
        if let Some(last) = options().filter(|node| self.has_attr(*node, n::SELECTED)).last() {
            return last == option;
        }
        self.is_drop_down(select) && options().find(|node| !self.is_disabled(*node)) == Some(option)
    }

    fn is_checked(&self, node: NodeId) -> bool {
        match self.input_type(node).as_str() {
            "checkbox" => self.has_attr(node, n::CHECKED),
            // The last one of a group that is marked is the one.
            "radio" => {
                self.has_attr(node, n::CHECKED)
                    && self.group(node).filter(|other| self.has_attr(*other, n::CHECKED)).last() == Some(node)
            }
            _ => self.is_html(node, n::OPTION) && self.is_selected(node),
        }
    }

    /// All radio buttons with the same name in the same form.
    fn group(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let form = |node: NodeId| self.above(node).find(|above| self.is_html(*above, n::FORM));
        let (name, own) = (self.tree.attr(node, n::NAME).unwrap_or(""), form(node));
        let all = self.tree.all().filter(move |other| self.input_type(*other) == "radio");
        all.filter(move |other| {
            *other == node || (!name.is_empty() && self.tree.attr(*other, n::NAME) == Some(name) && form(*other) == own)
        })
    }

    fn is_text_field(&self, node: NodeId) -> bool {
        const OTHERS: [&str; 10] =
            ["", "checkbox", "radio", "button", "submit", "reset", "image", "file", "range", "color"];
        let kind = self.input_type(node);
        self.is_html(node, n::TEXTAREA) || (!OTHERS.contains(&kind.as_str()) && kind != "hidden")
    }

    /// Below, in or above what min and max allow. None if there is no limit.
    fn range(&self, node: NodeId) -> Option<bool> {
        let number = |name: &str| {
            self.tree.names.find(name).and_then(|name| self.tree.attr(node, name)?.trim().parse::<f64>().ok())
        };
        if !matches!(self.input_type(node).as_str(), "number" | "range") || number("min").or(number("max")).is_none() {
            return None;
        }
        let value = number("value").unwrap_or(number("min").unwrap_or(0.0));
        Some(value >= number("min").unwrap_or(f64::MIN) && value <= number("max").unwrap_or(f64::MAX))
    }

    /// Whether a form would send this field, or None for what has no say in it.
    fn validity(&self, node: NodeId) -> Option<bool> {
        let name = self.tree.element(node).filter(|e| e.ns == Ns::Html)?.name;
        if matches!(name, n::FORM | n::FIELDSET) {
            return Some(
                self.tree.descendants(node).all(|node| !self.is_field(node) || self.validity(node) != Some(false)),
            );
        }
        let kind = self.input_type(node);
        if !self.is_field(node) || self.is_disabled(node) || matches!(kind.as_str(), "hidden" | "button" | "reset") {
            return None;
        }
        let read_only = self.tree.names.find("readonly").is_some_and(|name| self.has_attr(node, name));
        if read_only {
            return None;
        }
        let value = self.tree.attr(node, n::VALUE).unwrap_or("");
        let is_empty = match kind.as_str() {
            "checkbox" => !self.is_checked(node),
            "radio" => !self.group(node).any(|other| self.has_attr(other, n::CHECKED)),
            "" if name == n::TEXTAREA => self.tree.text(node).is_empty(),
            "" if name == n::SELECT => {
                let chosen = self
                    .tree
                    .descendants(node)
                    .find(|option| self.is_html(*option, n::OPTION) && self.is_selected(*option));
                chosen.is_none_or(|option| {
                    self.tree.attr(option, n::VALUE).map_or(self.tree.text(option).trim().is_empty(), str::is_empty)
                })
            }
            _ => value.is_empty(),
        };
        let is_required = self.tree.names.find("required").is_some_and(|name| self.has_attr(node, name));
        let is_wrong = kind == "email"
            && !value.is_empty()
            && !value.trim().split_once('@').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
            || kind == "url" && !value.is_empty() && !value.contains(':');
        Some(!(is_required && is_empty) && !is_wrong && self.range(node) != Some(false))
    }

    fn is_field(&self, node: NodeId) -> bool {
        self.tree.element(node).is_some_and(|e| e.ns == Ns::Html && is_control(e.name))
    }

    fn is_editable(&self, node: NodeId) -> bool {
        let editable = self.tree.names.find("contenteditable");
        let own = |node: NodeId| {
            editable.and_then(|name| self.tree.attr(node, name)).map(|value| !value.eq_ignore_ascii_case("false"))
        };
        std::iter::once(node).chain(self.above(node)).find_map(own).unwrap_or(false)
    }

    fn state(&self, node: NodeId, state: State) -> bool {
        let named = |name: &str| self.tree.names.find(name).is_some_and(|name| self.has_attr(node, name));
        let takes_required = || {
            let kind = self.input_type(node);
            self.is_html(node, n::TEXTAREA)
                || self.is_html(node, n::SELECT)
                || !matches!(kind.as_str(), "" | "hidden" | "range" | "color" | "submit" | "reset" | "button" | "image")
        };
        match state {
            State::Root => self.parent(node).is_none(),
            State::Empty => !self.tree.children(node).any(|child| match &self.tree[child].data {
                Data::Element(_) => true,
                Data::Text(text) => !text.is_empty(),
                _ => false,
            }),
            State::Link => is_link(self.tree, node),
            State::Checked => self.is_checked(node),
            State::Default => match self.input_type(node).as_str() {
                "checkbox" | "radio" => self.has_attr(node, n::CHECKED),
                _ if self.is_html(node, n::OPTION) => self.has_attr(node, n::SELECTED),
                _ => {
                    let sends = |node: NodeId| {
                        let kind = self.tree.attr(node, n::TYPE).unwrap_or("").to_ascii_lowercase();
                        self.is_html(node, n::BUTTON) && !matches!(kind.as_str(), "button" | "reset")
                            || matches!(self.input_type(node).as_str(), "submit" | "image")
                    };
                    let form = self.above(node).find(|above| self.is_html(*above, n::FORM));
                    sends(node)
                        && form
                            .is_some_and(|form| self.tree.descendants(form).find(|other| sends(*other)) == Some(node))
                }
            },
            State::Disabled => self.is_disabled(node),
            State::Enabled => {
                let name = self.tree.element(node).filter(|e| e.ns == Ns::Html).map(|e| e.name);
                name.is_some_and(|name| is_control(name) || matches!(name, n::FIELDSET | n::OPTION | n::OPTGROUP))
                    && !self.is_disabled(node)
            }
            State::Required => takes_required() && named("required"),
            State::Optional => {
                (self.is_html(node, n::INPUT)
                    || self.is_html(node, n::TEXTAREA)
                    || self.is_html(node, n::SELECT)
                    || self.is_html(node, n::BUTTON))
                    && !(takes_required() && named("required"))
            }
            State::ReadWrite => {
                if self.is_text_field(node) {
                    !named("readonly") && !self.is_disabled(node)
                } else {
                    self.is_editable(node)
                }
            }
            State::ReadOnly => !self.state(node, State::ReadWrite),
            State::PlaceholderShown => {
                let has_text = if self.is_html(node, n::TEXTAREA) {
                    !self.tree.text(node).is_empty()
                } else {
                    self.tree.attr(node, n::VALUE).is_some_and(|value| !value.is_empty())
                };
                self.is_text_field(node) && !has_text && named("placeholder")
            }
            State::Open => {
                (self.is_html(node, n::DETAILS) || self.is_html(node, n::DIALOG)) && self.has_attr(node, n::OPEN)
            }
            State::Defined => {
                self.tree.element(node).is_some_and(|e| e.ns != Ns::Html || !self.tree.names.text(e.name).contains('-'))
            }
            State::Indeterminate => {
                self.is_html(node, n::PROGRESS) && !self.has_attr(node, n::VALUE)
                    || self.input_type(node) == "radio"
                        && !self.group(node).any(|other| self.has_attr(other, n::CHECKED))
            }
            State::InRange => self.range(node) == Some(true),
            State::OutOfRange => self.range(node) == Some(false),
            State::Valid => self.validity(node) == Some(true),
            State::Invalid => self.validity(node) == Some(false),
            State::Muted => (self.is_html(node, n::VIDEO) || self.is_media(node)) && named("muted"),
            State::Paused => self.is_html(node, n::VIDEO) || self.is_media(node),
        }
    }

    fn is_media(&self, node: NodeId) -> bool {
        self.tree.names.find("audio").is_some_and(|audio| self.is_html(node, audio))
    }

    fn language(&self, node: NodeId) -> Option<&str> {
        let own = |node: NodeId| {
            let xml = self.tree.element(node)?.attrs.iter().find(|attr| attr.ns == AttrNs::Xml && attr.name == n::LANG);
            xml.map(|attr| attr.value.as_str()).or(self.tree.attr(node, n::LANG))
        };
        std::iter::once(node).chain(self.above(node)).find_map(own)
    }

    /// Whether the text runs from right to left, as the attribute dir says it.
    pub fn is_rtl(&self, node: NodeId) -> bool {
        std::iter::once(node).chain(self.above(node)).find_map(|node| self.own_direction(node)).unwrap_or(false)
    }

    /// Some if the element itself says its direction: true from right to left.
    pub fn own_direction(&self, node: NodeId) -> Option<bool> {
        self.tree.element(node).filter(|e| e.ns == Ns::Html)?;
        let word = self.tree.attr(node, n::DIR).unwrap_or("");
        if word.eq_ignore_ascii_case("ltr") || word.eq_ignore_ascii_case("rtl") {
            return Some(word.eq_ignore_ascii_case("rtl"));
        }
        if !word.eq_ignore_ascii_case("auto") && !self.is_html(node, n::BDI) {
            return None;
        }
        if self.is_html(node, n::INPUT) {
            return Some(self.tree.attr(node, n::VALUE).and_then(first_direction).unwrap_or(false));
        }
        // What has a direction of its own does not speak for its parent.
        let mut stack: Vec<NodeId> = self.tree[node].first_child.into_iter().collect();
        while let Some(at) = stack.pop() {
            stack.extend(self.tree[at].next);
            match &self.tree[at].data {
                Data::Text(text) => {
                    if let Some(is_rtl) = first_direction(text) {
                        return Some(is_rtl);
                    }
                }
                Data::Element(e) => {
                    let is_apart = matches!(e.name, n::BDI | n::SCRIPT | n::STYLE | n::TEXTAREA)
                        || self.tree.attr(at, n::DIR).is_some();
                    stack.extend(self.tree[at].first_child.filter(|_| !is_apart));
                }
                _ => {}
            }
        }
        Some(false)
    }

    // Matching.

    pub fn matches(&self, selector: &Selector, node: NodeId) -> bool {
        self.walk(selector, 0, node, node) == Found::Yes
    }

    fn walk(&self, selector: &Selector, at: usize, node: NodeId, anchor: NodeId) -> Found {
        let compound = &selector.compounds[at];
        if !compound.simples.iter().all(|simple| self.is(simple, node, anchor)) {
            return Found::NotHere;
        }
        if at + 1 == selector.compounds.len() {
            return Found::Yes;
        }
        // What one step to the left finds out also holds for the other ways that lead there, so no way is tried twice.
        let mut at_node = node;
        loop {
            let next = match compound.combinator {
                Combinator::Descendant | Combinator::Child => self.parent(at_node),
                Combinator::Next | Combinator::Later => self.previous(at_node),
            };
            let is_up = matches!(compound.combinator, Combinator::Descendant | Combinator::Child);
            let Some(next) = next else { return if is_up { Found::Nowhere } else { Found::NotAmongSiblings } };
            let found = self.walk(selector, at + 1, next, anchor);
            match (compound.combinator, found) {
                (_, Found::Yes | Found::Nowhere) => return found,
                (Combinator::Child, _) => return Found::NotAmongSiblings,
                (Combinator::Next, _) => return found,
                (Combinator::Later, Found::NotAmongSiblings) => return found,
                _ => at_node = next,
            }
        }
    }

    fn any(&self, list: &[Selector], node: NodeId, anchor: NodeId) -> bool {
        list.iter().any(|selector| selector.pseudo.is_none() && self.walk(selector, 0, node, anchor) == Found::Yes)
    }

    fn is(&self, simple: &Simple, node: NodeId, anchor: NodeId) -> bool {
        let Some(element) = self.tree.element(node) else { return false };
        match simple {
            Simple::Type(name, small) => (if element.ns == Ns::Html { small } else { name }) == &Some(element.name),
            Simple::Namespace(ns) => Some(element.ns) == *ns,
            Simple::Id(id) => self.ids[node.index()] == *id,
            Simple::Class(class) => self.classes[node.index()].contains(class),
            Simple::Attr(test) => {
                let name = if element.ns == Ns::Html { test.small } else { test.name };
                let fits =
                    |attr: &&crate::parse::tree::Attr| Some(attr.name) == name && (test.any_ns || attr.ns == test.ns);
                element.attrs.iter().filter(fits).any(|attr| test.fits(&attr.value, element.ns == Ns::Html))
            }
            Simple::Is(list) => self.any(list, node, anchor),
            Simple::Not(list) => !self.any(list, node, anchor),
            Simple::Has(list) => list.iter().any(|selector| self.has(selector, node)),
            Simple::Nth { step, offset, from_end, of_type, of } => {
                let place = self.places[node.index()];
                let index = match (of, of_type, from_end) {
                    (Some(list), _, _) => {
                        if !self.any(list, node, anchor) {
                            return false;
                        }
                        let near = |id: NodeId| if *from_end { self.tree[id].next } else { self.tree[id].previous };
                        let others = std::iter::successors(near(node), |id| near(*id));
                        others.filter(|id| self.tree.element(*id).is_some() && self.any(list, *id, anchor)).count()
                            as i32
                            + 1
                    }
                    (_, true, false) => place.type_index,
                    (_, true, true) => place.type_count - place.type_index + 1,
                    (_, false, false) => place.index,
                    (_, false, true) => place.count - place.index + 1,
                };
                let rest = index as i64 - *offset as i64;
                let step = *step as i64;
                if step == 0 { rest == 0 } else { rest % step == 0 && rest / step >= 0 }
            }
            Simple::Lang(ranges) => {
                let language = self.language(node).unwrap_or("");
                ranges.iter().any(|range| fits_language(language, range))
            }
            Simple::Dir(is_rtl) => self.is_rtl(node) == *is_rtl,
            Simple::State(state) => self.state(node, *state),
            Simple::Anchor => node == anchor,
            Simple::Never => false,
        }
    }

    fn has(&self, selector: &Selector, anchor: NodeId) -> bool {
        let key = (selector as *const Selector, anchor);
        if let Some(known) = self.has.borrow().get(&key) {
            return *known;
        }
        let first = selector.compounds.iter().rev().nth(1).map(|compound| compound.combinator);
        let fits =
            |node: NodeId| self.tree.element(node).is_some() && self.walk(selector, 0, node, anchor) == Found::Yes;
        let found = if matches!(first, Some(Combinator::Next | Combinator::Later)) {
            // Only the siblings themselves, unless the rest of the selector leads down from them.
            let goes_down =
                selector.compounds.iter().any(|c| matches!(c.combinator, Combinator::Descendant | Combinator::Child));
            let siblings = std::iter::successors(self.tree[anchor].next, |id| self.tree[*id].next);
            siblings.into_iter().any(|id| fits(id) || (goes_down && self.tree.descendants(id).any(fits)))
        } else {
            self.tree.descendants(anchor).any(fits)
        };
        self.has.borrow_mut().insert(key, found);
        found
    }
}

/// How far a search went wrong, which tells how far to go back.
#[derive(Clone, Copy, PartialEq)]
enum Found {
    Yes,
    /// Another sibling or ancestor may do.
    NotHere,
    /// Another ancestor may do.
    NotAmongSiblings,
    Nowhere,
}

pub fn is_link(tree: &Tree, node: NodeId) -> bool {
    tree.element(node).is_some_and(|e| match e.ns {
        Ns::Html => matches!(e.name, n::A | n::AREA) && tree.attr(node, n::HREF).is_some(),
        Ns::Svg => e.name == n::A && e.attrs.iter().any(|attr| attr.name == n::HREF),
        Ns::Math => false,
    })
}

fn is_control(name: Name) -> bool {
    matches!(name, n::BUTTON | n::INPUT | n::SELECT | n::TEXTAREA)
}

/// True for the first letter of a script that runs from right to left, false for one of any other.
fn first_direction(text: &str) -> Option<bool> {
    text.chars().find_map(|c| match c as u32 {
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF => {
            Some(true).filter(|_| c.is_alphabetic())
        }
        _ => c.is_alphabetic().then_some(false),
    })
}

/// "en" fits "en-GB", and * stands for any part.
fn fits_language(language: &str, range: &str) -> bool {
    if range.is_empty() || language.is_empty() {
        return range.is_empty() && language.is_empty();
    }
    let (mut parts, mut wanted) = (language.split('-'), range.split('-'));
    let (first, own) = (wanted.next().unwrap_or(""), parts.next().unwrap_or(""));
    if first != "*" && !first.eq_ignore_ascii_case(own) {
        return false;
    }
    wanted.all(|word| {
        word == "*" || {
            let mut rest = parts.by_ref().take_while(|part| part.len() > 1 || part.eq_ignore_ascii_case(word));
            rest.any(|part| part.eq_ignore_ascii_case(word))
        }
    })
}

impl Attr {
    fn fits(&self, value: &str, is_html: bool) -> bool {
        let Some((kind, wanted)) = &self.test else { return true };
        let (small, small_wanted);
        let (value, wanted) = if self.ignores_case || (is_html && self.ignores_case_in_html) {
            (small, small_wanted) = (value.to_ascii_lowercase(), wanted.to_ascii_lowercase());
            (small.as_str(), small_wanted.as_str())
        } else {
            (value, &**wanted)
        };
        match kind {
            '=' => value == wanted,
            '~' => !wanted.is_empty() && value.split_ascii_whitespace().any(|word| word == wanted),
            '|' => value.strip_prefix(wanted).is_some_and(|rest| rest.is_empty() || rest.starts_with('-')),
            '^' => !wanted.is_empty() && value.starts_with(wanted),
            '$' => !wanted.is_empty() && value.ends_with(wanted),
            _ => !wanted.is_empty() && value.contains(wanted),
        }
    }
}

impl Selector {
    /// A selector that names something the page does not have can never match, and its rule can be left out.
    pub fn is_hopeless(&self) -> bool {
        self.compounds.iter().any(|compound| compound.simples.iter().any(Simple::is_hopeless))
    }

    pub fn keys(&self) -> Vec<Key> {
        let simples = &self.compounds[0].simples;
        let best = |simple: &Simple| match simple {
            Simple::Id(id) => (0, vec![Key::Id(*id)]),
            Simple::Class(class) => (1, vec![Key::Class(*class)]),
            Simple::Type(name, small) => (2, [*name, *small].into_iter().flatten().map(Key::Type).collect()),
            Simple::Is(list) => {
                let keys: Vec<Key> = list.iter().flat_map(Selector::keys).collect();
                (if keys.contains(&Key::Any) { 3 } else { 1 }, keys)
            }
            _ => (3, Vec::new()),
        };
        let found = simples.iter().map(best).min_by_key(|(rank, _)| *rank).filter(|(rank, _)| *rank < 3);
        let mut keys = found.map_or(vec![Key::Any], |(_, keys)| keys);
        keys.sort_by_key(|key| format!("{key:?}"));
        keys.dedup();
        keys
    }
}

impl Simple {
    fn is_hopeless(&self) -> bool {
        match self {
            Simple::Never | Simple::Type(None, None) => true,
            Simple::Attr(test) => test.name.is_none() && test.small.is_none(),
            Simple::Is(list) => list.iter().all(Selector::is_hopeless),
            _ => false,
        }
    }
}

// Reading.

/// What @namespace has named: the prefix, empty for the usual one, and the address.
pub type Namespaces = Vec<(Rc<str>, Rc<str>)>;

pub struct Parser<'a> {
    pub facts: &'a Facts<'a>,
    pub namespaces: &'a Namespaces,
    /// What & stands for. None at the top, where it is the root.
    pub parent: Option<Rc<[Selector]>>,
    /// @supports refuses some things that a rule lets pass.
    pub is_strict: bool,
    pub has_parent: Cell<bool>,
    pub in_has: Cell<bool>,
}

fn highest(list: &[Selector]) -> u32 {
    list.iter().map(|selector| selector.specificity).max().unwrap_or(0)
}

/// How a list treats what it does not know: the whole list falls, or only that one selector.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Whole,
    Forgiving,
}

impl Parser<'_> {
    /// The list of a rule. None if one of them is not valid. In a nested rule each one starts from the parent.
    pub fn list(&self, c: &mut Cursor) -> Option<Vec<Selector>> {
        let mut out = Vec::new();
        loop {
            let mut part = c.part().unwrap_or(Cursor::new(&[]));
            out.push(self.complex(&mut part, self.parent.is_some(), true)?);
            let is_at_end = c.tokens.is_empty();
            if is_at_end {
                return Some(out);
            }
        }
    }

    fn inner_list(&self, c: &mut Cursor, kind: Kind) -> Option<Rc<[Selector]>> {
        let mut out = Vec::new();
        while let Some(mut part) = c.part() {
            match self.complex(&mut part, false, false) {
                Some(selector) => out.push(selector),
                None if kind == Kind::Whole || self.is_strict => return None,
                None => {}
            }
        }
        (!out.is_empty() || (kind == Kind::Forgiving && !self.is_strict)).then(|| out.into())
    }

    fn combinator(&self, c: &mut Cursor) -> Option<Combinator> {
        let had_space = c.space();
        for (mark, combinator) in [('>', Combinator::Child), ('+', Combinator::Next), ('~', Combinator::Later)] {
            if c.eat(&Token::Delim(mark)) {
                c.space();
                return Some(combinator);
            }
        }
        (had_space && !c.is_done()).then_some(Combinator::Descendant)
    }

    fn parent_simple(&self) -> (Simple, u32) {
        self.has_parent.set(true);
        match &self.parent {
            Some(list) => (Simple::Is(list.clone()), highest(list)),
            None => (Simple::State(State::Root), 0),
        }
    }

    /// Reads from left to right and keeps the compounds the other way round.
    pub fn complex(&self, c: &mut Cursor, is_nested: bool, with_pseudo: bool) -> Option<Selector> {
        c.space();
        let had_parent = self.has_parent.replace(false);
        let from_anchor = self.in_has.replace(false);
        let first = self.combinator(c);
        if first.is_some() && !is_nested && !from_anchor {
            return None;
        }
        let (mut compounds, mut specificity, mut pseudo) = (Vec::new(), 0, None);
        let mut combinator = first.unwrap_or(Combinator::Descendant);
        loop {
            let (simples, weight) = self.compound(c, &mut pseudo)?;
            specificity += weight;
            compounds.push(Compound { simples, combinator });
            match self.combinator(c) {
                Some(next) if pseudo.is_none() => combinator = next,
                Some(_) => return None,
                None => break,
            }
        }
        if !c.is_done() || (pseudo.is_some() && !with_pseudo) {
            return None;
        }
        let start = if from_anchor {
            Some((Simple::Anchor, 0))
        } else {
            (is_nested && (first.is_some() || !self.has_parent.get())).then(|| self.parent_simple())
        };
        if let Some((simple, weight)) = start {
            specificity += weight;
            compounds.insert(0, Compound { simples: vec![simple], combinator: Combinator::Descendant });
        }
        self.has_parent.set(had_parent || self.has_parent.get());
        compounds.reverse();
        Some(Selector { compounds, pseudo, specificity })
    }

    fn compound(&self, c: &mut Cursor, pseudo: &mut Option<Pseudo>) -> Option<(Vec<Simple>, u32)> {
        let (mut simples, mut weight, mut is_empty) = (Vec::new(), 0, true);
        if let Some((namespace, name)) = self.type_name(c)? {
            is_empty = false;
            simples.extend(namespace);
            if let Some(name) = name {
                weight += ONE_TYPE;
                let find = |name: &str| self.facts.tree.names.find(name);
                simples.push(Simple::Type(find(&name), find(&name.to_ascii_lowercase())));
            }
        }
        while let Some(token) = c.tokens.first() {
            match token {
                Token::Hash(name, true) => {
                    c.next();
                    simples.push(self.facts.word(name).map_or(Simple::Never, Simple::Id));
                    weight += ONE_ID;
                }
                Token::Delim('.') => {
                    c.next();
                    let Some(Token::Ident(name)) = c.tokens.first() else { return None };
                    c.next();
                    simples.push(self.facts.word(name).map_or(Simple::Never, Simple::Class));
                    weight += ONE_CLASS;
                }
                Token::Delim('&') => {
                    c.next();
                    let (simple, more) = self.parent_simple();
                    simples.push(simple);
                    weight += more;
                }
                Token::Open('[') => {
                    let (_, mut inside) = c.block()?;
                    simples.push(self.attribute(&mut inside)?);
                    weight += ONE_CLASS;
                }
                Token::Colon if c.tokens.get(1) == Some(&Token::Colon) => {
                    c.tokens = &c.tokens[2..];
                    *pseudo = Some(self.pseudo_element(c, *pseudo)?);
                    weight += ONE_TYPE;
                }
                Token::Colon => {
                    c.tokens = &c.tokens[1..];
                    if let Some(Token::Ident(name)) = c.tokens.first()
                        && let Some(old) = old_pseudo(name)
                    {
                        pseudo.is_none().then_some(())?;
                        c.next();
                        *pseudo = Some(old);
                        weight += ONE_TYPE;
                    } else {
                        let (simple, more) = self.pseudo_class(c)?;
                        if let Some(kind) = *pseudo {
                            // Such a state never holds, and only few parts can have one at all.
                            (kind == Pseudo::Other).then_some(())?;
                            simples.push(Simple::Never);
                        } else {
                            simples.push(simple);
                        }
                        weight += more;
                    }
                }
                _ => break,
            }
            is_empty = false;
        }
        (!is_empty).then_some((simples, weight))
    }

    /// A type with or without a namespace. The outer None is a mistake, the inner one no type at all.
    #[allow(clippy::type_complexity)]
    fn type_name(&self, c: &mut Cursor) -> Option<Option<(Option<Simple>, Option<Rc<str>>)>> {
        // What this gives stands for a name, * and nothing.
        let word = |token: Option<&Token>| match token {
            Some(Token::Ident(name)) => Some(Some(name.clone())),
            Some(Token::Delim('*')) => Some(None),
            _ => None,
        };
        let usual = || self.namespace("").map(Simple::Namespace);
        let first = word(c.tokens.first());
        let bar = first.is_some() as usize;
        let is_bar = c.tokens.get(bar) == Some(&Token::Delim('|'));
        if is_bar && let Some(name) = word(c.tokens.get(bar + 1)) {
            c.tokens = &c.tokens[bar + 2..];
            let namespace = match first {
                None => Some(Simple::Never),
                Some(None) => None,
                Some(Some(prefix)) => Some(Simple::Namespace(self.namespace(&prefix)?)),
            };
            return Some(Some((namespace, name)));
        }
        Some(match first {
            Some(name) => {
                c.tokens = &c.tokens[1..];
                Some((usual(), name))
            }
            None => None,
        })
    }

    /// The namespace that a prefix names. The inner None is one that no element of a page can have.
    fn namespace(&self, prefix: &str) -> Option<Option<Ns>> {
        let (_, address) = self.namespaces.iter().rev().find(|(name, _)| **name == *prefix)?;
        Some(match &**address {
            "http://www.w3.org/1999/xhtml" => Some(Ns::Html),
            "http://www.w3.org/2000/svg" => Some(Ns::Svg),
            "http://www.w3.org/1998/Math/MathML" => Some(Ns::Math),
            _ => None,
        })
    }

    fn attribute(&self, c: &mut Cursor) -> Option<Simple> {
        let bar = Token::Delim('|');
        let is_prefixed = |c: &Cursor, at: usize| {
            c.tokens.get(at) == Some(&bar) && matches!(c.tokens.get(at + 1), Some(Token::Ident(_)))
        };
        c.space();
        let (mut any_ns, mut ns) = (false, Some(AttrNs::None));
        if is_prefixed(c, 0) {
            c.next();
        } else if c.tokens.first() == Some(&Token::Delim('*')) && is_prefixed(c, 1) {
            any_ns = true;
            c.tokens = &c.tokens[2..];
        } else if let Some(Token::Ident(prefix)) = c.tokens.first()
            && is_prefixed(c, 1)
        {
            let (_, address) = self.namespaces.iter().rev().find(|(name, _)| name == prefix)?;
            ns = match &**address {
                "http://www.w3.org/1999/xlink" => Some(AttrNs::XLink),
                "http://www.w3.org/XML/1998/namespace" => Some(AttrNs::Xml),
                _ => None,
            };
            c.tokens = &c.tokens[2..];
        }
        let name = c.ident()?;
        let small = name.to_ascii_lowercase();
        let mut test = None;
        if !c.is_done() {
            let mut kind = '=';
            if let Some(Token::Delim(mark @ ('~' | '|' | '^' | '$' | '*'))) = c.peek() {
                kind = *mark;
                c.next();
                (c.tokens.first() == Some(&Token::Delim('='))).then_some(())?;
            }
            c.eat(&Token::Delim('=')).then_some(())?;
            let value = c.text().or_else(|| c.ident())?;
            test = Some((kind, value.clone()));
        }
        let ignores_case = test.is_some() && c.keyword("i");
        c.is_done().then_some(())?;
        let find = |name: &str| self.facts.tree.names.find(name);
        let Some(ns) = ns else { return Some(Simple::Never) };
        let ignores_case_in_html = LOOSE_ATTRS.split_ascii_whitespace().any(|loose| loose == small);
        Some(Simple::Attr(Attr {
            any_ns,
            ns,
            name: find(name),
            small: find(&small),
            test,
            ignores_case,
            ignores_case_in_html,
        }))
    }

    fn pseudo_element(&self, c: &mut Cursor, before: Option<Pseudo>) -> Option<Pseudo> {
        let token = c.tokens.first()?;
        let name = match token {
            Token::Ident(name) | Token::Function(name) => name.to_ascii_lowercase(),
            _ => return None,
        };
        if let Token::Function(_) = token {
            let (_, inside) = c.block()?;
            let is_known = matches!(
                name.as_str(),
                "cue"
                    | "part"
                    | "slotted"
                    | "highlight"
                    | "picker"
                    | "scroll-button"
                    | "view-transition-group"
                    | "view-transition-old"
                    | "view-transition-new"
                    | "view-transition-image-pair"
            );
            return (is_known && !inside.tokens.is_empty() && before.is_none()).then_some(Pseudo::Other);
        }
        c.next();
        let pseudo = match name.as_str() {
            "before" => Pseudo::Before,
            "after" => Pseudo::After,
            "marker" => Pseudo::Marker,
            "first-letter" => Pseudo::FirstLetter,
            "first-line" => Pseudo::FirstLine,
            "placeholder" | "-webkit-input-placeholder" => Pseudo::Placeholder,
            _ if PSEUDO_ELEMENTS.split_ascii_whitespace().any(|known| known == name) => Pseudo::Other,
            // A page may use one that only another browser of this family has, and the rest of its list still counts.
            _ if name.starts_with("-webkit-") && !self.is_strict => Pseudo::Other,
            _ => return None,
        };
        match before {
            None => Some(pseudo),
            Some(Pseudo::Before | Pseudo::After) if pseudo == Pseudo::Marker => Some(Pseudo::Other),
            Some(Pseudo::Other) => Some(Pseudo::Other),
            _ => None,
        }
    }

    fn pseudo_class(&self, c: &mut Cursor) -> Option<(Simple, u32)> {
        let token = c.tokens.first()?;
        if let Token::Ident(name) = token {
            c.next();
            let nth = |from_end, of_type| Simple::Nth { step: 0, offset: 1, from_end, of_type, of: None };
            let name = name.to_ascii_lowercase();
            let state = match name.as_str() {
                "first-child" => return Some((nth(false, false), ONE_CLASS)),
                "last-child" => return Some((nth(true, false), ONE_CLASS)),
                "first-of-type" => return Some((nth(false, true), ONE_CLASS)),
                "last-of-type" => return Some((nth(true, true), ONE_CLASS)),
                "only-child" | "only-of-type" => {
                    let both = [false, true].map(|from_end| Compound {
                        simples: vec![nth(from_end, name == "only-of-type")],
                        combinator: Combinator::Descendant,
                    });
                    let [first, last] = both;
                    let simples = first.simples.into_iter().chain(last.simples).collect();
                    let selector = Selector {
                        compounds: vec![Compound { simples, combinator: Combinator::Descendant }],
                        pseudo: None,
                        specificity: ONE_CLASS,
                    };
                    return Some((Simple::Is(Rc::new([selector])), ONE_CLASS));
                }
                "root" | "scope" => State::Root,
                "empty" => State::Empty,
                "link" | "any-link" | "-webkit-any-link" => State::Link,
                "checked" => State::Checked,
                "default" => State::Default,
                "disabled" => State::Disabled,
                "enabled" => State::Enabled,
                "required" => State::Required,
                "optional" => State::Optional,
                "read-write" => State::ReadWrite,
                "read-only" => State::ReadOnly,
                "placeholder-shown" => State::PlaceholderShown,
                "open" => State::Open,
                "defined" => State::Defined,
                "indeterminate" => State::Indeterminate,
                "in-range" => State::InRange,
                "out-of-range" => State::OutOfRange,
                "valid" => State::Valid,
                "invalid" => State::Invalid,
                "muted" => State::Muted,
                "paused" => State::Paused,
                _ => {
                    let is_known = QUIET.split_ascii_whitespace().any(|known| known == name);
                    return is_known.then_some((Simple::Never, ONE_CLASS));
                }
            };
            return Some((Simple::State(state), ONE_CLASS));
        }
        let (name, mut inside) = c.block()?;
        let name = name.to_ascii_lowercase();
        Some(match name.as_str() {
            "is" | "where" | "-webkit-any" => {
                let list =
                    self.inner_list(&mut inside, if name == "-webkit-any" { Kind::Whole } else { Kind::Forgiving })?;
                let weight = if name == "where" { 0 } else { highest(&list) };
                (Simple::Is(list), weight)
            }
            "not" => {
                let list = self.inner_list(&mut inside, Kind::Whole)?;
                let weight = highest(&list);
                (Simple::Not(list), weight)
            }
            "has" => {
                let mut out = Vec::new();
                while let Some(mut part) = inside.part() {
                    // One in another is not valid, and neither is one that comes in by way of :is().
                    (!part
                        .tokens
                        .iter()
                        .any(|token| matches!(token, Token::Function(name) if name.eq_ignore_ascii_case("has"))))
                    .then_some(())?;
                    self.in_has.set(true);
                    let selector = self.complex(&mut part, false, false);
                    self.in_has.set(false);
                    out.push(selector?);
                }
                (!out.is_empty()).then_some(())?;
                let weight = highest(&out);
                (Simple::Has(out.into()), weight)
            }
            "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                let (step, offset) = an_plus_b(&mut inside)?;
                let of_type = name.ends_with("of-type");
                let of = if !of_type && inside.keyword("of") {
                    Some(self.inner_list(&mut inside, Kind::Whole)?)
                } else {
                    None
                };
                inside.is_done().then_some(())?;
                let weight = ONE_CLASS + of.as_deref().map_or(0, highest);
                (Simple::Nth { step, offset, from_end: name.contains("last"), of_type, of }, weight)
            }
            "lang" => {
                let name = inside.ident()?.to_string();
                inside.is_done().then_some(())?;
                (Simple::Lang(vec![name]), ONE_CLASS)
            }
            "dir" => {
                let word = inside.ident()?.to_ascii_lowercase();
                inside.is_done().then_some(())?;
                let simple = match word.as_str() {
                    "ltr" => Simple::Dir(false),
                    "rtl" => Simple::Dir(true),
                    _ => Simple::Never,
                };
                (simple, ONE_CLASS)
            }
            "host" | "host-context" | "state" | "active-view-transition-type" if !inside.is_done() => {
                (Simple::Never, ONE_CLASS)
            }
            _ => return None,
        })
    }
}

fn old_pseudo(name: &str) -> Option<Pseudo> {
    Some(match name.to_ascii_lowercase().as_str() {
        "before" => Pseudo::Before,
        "after" => Pseudo::After,
        "first-letter" => Pseudo::FirstLetter,
        "first-line" => Pseudo::FirstLine,
        _ => return None,
    })
}

/// 2n+1 and all its other forms. The tokenizer splits them in many ways, so this reads the characters again.
fn an_plus_b(c: &mut Cursor) -> Option<(i32, i32)> {
    if c.keyword("even") {
        return Some((2, 0));
    }
    if c.keyword("odd") {
        return Some((2, 1));
    }
    if let Some(Token::Number(number)) = c.peek() {
        c.next();
        return number.is_integer.then_some((0, number.value as i32));
    }
    // A plus may stand before n, but nothing between the two.
    let has_plus = c.eat(&Token::Delim('+'));
    if has_plus && !matches!(c.tokens.first(), Some(Token::Ident(_))) {
        return None;
    }
    let (step, rest) = match c.next()? {
        Token::Dimension(number, unit) if number.is_integer => (number.value as i32, unit.to_ascii_lowercase()),
        Token::Ident(name) => {
            let name = name.to_ascii_lowercase();
            match name.strip_prefix('-') {
                Some(rest) if !has_plus => (-1, rest.to_string()),
                _ => (1, name),
            }
        }
        _ => return None,
    };
    let rest = rest.strip_prefix('n')?;
    let digits = |text: &str| {
        Some(text).filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))?.parse::<i32>().ok()
    };
    let plain = |c: &mut Cursor| match c.next()? {
        Token::Number(number) if number.is_integer && !number.has_sign => Some(number.value as i32),
        _ => None,
    };
    let offset = match rest {
        "" => match c.peek() {
            Some(Token::Number(number)) if number.is_integer && number.has_sign => {
                c.next();
                number.value as i32
            }
            Some(Token::Delim(sign @ ('+' | '-'))) => {
                c.next();
                let number = plain(c)?;
                if *sign == '-' { -number } else { number }
            }
            _ => 0,
        },
        "-" => -plain(c)?,
        rest => -digits(rest.strip_prefix('-')?)?,
    };
    Some((step, offset))
}

/// States that no page without scripts and without a person at it can be in. The names are those that Chromium knows.
const QUIET: &str = "active autofill buffering current focus focus-visible focus-within fullscreen future host hover interest-source
    interest-target modal past picture-in-picture playing popover-open seeking stalled target user-invalid user-valid visited volume-locked
    xr-overlay target-current target-before target-after active-view-transition -webkit-autofill -webkit-full-screen -webkit-drag
    -webkit-full-page-media horizontal vertical window-inactive increment decrement start end no-button corner-present double-button
    single-button -internal-list-box";

const PSEUDO_ELEMENTS: &str = "selection backdrop file-selector-button cue grammar-error spelling-error target-text details-content checkmark
    picker-icon scroll-marker scroll-marker-group column search-text view-transition -webkit-scrollbar -webkit-scrollbar-button
    -webkit-scrollbar-corner -webkit-scrollbar-thumb -webkit-scrollbar-track -webkit-scrollbar-track-piece -webkit-resizer
    -webkit-file-upload-button -webkit-inner-spin-button -webkit-outer-spin-button -webkit-search-cancel-button -webkit-search-decoration
    -webkit-search-results-button -webkit-search-results-decoration -webkit-slider-runnable-track -webkit-slider-thumb
    -webkit-slider-container -webkit-progress-bar -webkit-progress-value -webkit-progress-inner-element -webkit-meter-bar
    -webkit-meter-even-less-good-value -webkit-meter-optimum-value -webkit-meter-suboptimum-value -webkit-meter-inner-element
    -webkit-calendar-picker-indicator -webkit-clear-button -webkit-color-swatch -webkit-color-swatch-wrapper -webkit-date-and-time-value
    -webkit-datetime-edit -webkit-datetime-edit-fields-wrapper -webkit-datetime-edit-text -webkit-datetime-edit-year-field
    -webkit-datetime-edit-month-field -webkit-datetime-edit-day-field -webkit-datetime-edit-hour-field -webkit-datetime-edit-minute-field
    -webkit-datetime-edit-second-field -webkit-datetime-edit-ampm-field -webkit-textfield-decoration-container
    -webkit-media-controls -webkit-media-controls-panel";

/// The attributes whose values HTML compares without regard to case.
const LOOSE_ATTRS: &str = "accept accept-charset align alink axis bgcolor charset checked clear codetype color compact declare defer dir
    direction disabled enctype face frame hreflang http-equiv lang language link media method multiple nohref noresize noshade nowrap
    readonly rel rev rules scope scrolling selected shape target text type valign valuetype vlink";
