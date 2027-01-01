//! The tree of a page: all nodes in one list, tied together by their numbers.

use super::names::{self as n, Name, Names};
use std::ops::{Index, IndexMut};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NodeId(u32);

impl NodeId {
    /// For lists that hold one thing for each node.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Every tree starts with its document.
pub const DOCUMENT: NodeId = NodeId(0);

pub struct Tree {
    nodes: Vec<Node>,
    pub names: Names,
    pub quirks: Quirks,
}

pub struct Node {
    pub parent: Option<NodeId>,
    pub previous: Option<NodeId>,
    pub next: Option<NodeId>,
    pub first_child: Option<NodeId>,
    pub last_child: Option<NodeId>,
    pub data: Data,
}

pub enum Data {
    Document,
    /// Name, public and system identifier.
    Doctype(String, String, String),
    Element(Element),
    Text(String),
    Comment(String),
    /// The target and the data of a processing instruction.
    Instruction(String, String),
    /// The root of what stands inside a template. It is in no other node, so a walk through the page passes it by.
    Contents,
}

pub struct Element {
    pub ns: Ns,
    pub name: Name,
    pub attrs: Vec<Attr>,
    /// Only a template has one.
    pub contents: Option<NodeId>,
    /// The root of a declarative shadow tree. A walk through the page passes it by too.
    pub shadow: Option<NodeId>,
}

#[derive(Clone, PartialEq)]
pub struct Attr {
    pub ns: AttrNs,
    pub name: Name,
    pub value: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Ns {
    Html,
    Svg,
    Math,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttrNs {
    None,
    XLink,
    Xml,
    Xmlns,
}

/// The mode of the document, which the DOCTYPE decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quirks {
    No,
    Limited,
    Yes,
}

impl Index<NodeId> for Tree {
    type Output = Node;
    fn index(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }
}

impl IndexMut<NodeId> for Tree {
    fn index_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.0 as usize]
    }
}

/// Reading.
impl Tree {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Every node, also those that stand nowhere.
    pub fn all(&self) -> impl Iterator<Item = NodeId> + use<> {
        (0..self.nodes.len() as u32).map(NodeId)
    }

    pub fn children(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self[id].first_child, |&child| self[child].next)
    }

    /// All nodes below this one, in the order of the page. What a template holds is not among them.
    pub fn descendants(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self[id].first_child, move |&node| {
            let up = |&node: &NodeId| self[node].parent.filter(|&parent| parent != id);
            let next_up = || std::iter::successors(Some(node), up).find_map(|node| self[node].next);
            self[node].first_child.or_else(next_up)
        })
    }

    /// The value of an attribute without a namespace: `tree.attr(node, names::HREF)`.
    /// Opens a details element, or closes it again.
    pub fn fold(&mut self, id: NodeId) {
        let Data::Element(element) = &mut self[id].data else { return };
        let count = element.attrs.len();
        element.attrs.retain(|attr| attr.name != n::OPEN);
        if element.attrs.len() == count {
            element.attrs.push(Attr { ns: AttrNs::None, name: n::OPEN, value: String::new() });
        }
    }

    pub fn attr(&self, id: NodeId, name: Name) -> Option<&str> {
        let mut attrs = self.element(id)?.attrs.iter();
        attrs.find(|attr| attr.name == name && attr.ns == AttrNs::None).map(|attr| attr.value.as_str())
    }

    pub fn classes(&self, id: NodeId) -> impl Iterator<Item = &str> {
        self.attr(id, n::CLASS).unwrap_or("").split_ascii_whitespace()
    }

    /// The text right inside an element, such as the source of a `style`.
    pub fn text(&self, id: NodeId) -> String {
        let text = |child| match &self[child].data {
            Data::Text(text) => Some(text.as_str()),
            _ => None,
        };
        self.children(id).filter_map(text).collect()
    }

    /// How many nodes stand above this one.
    pub fn depth(&self, id: NodeId) -> usize {
        std::iter::successors(self[id].parent, |&up| self[up].parent).count()
    }

    pub fn element(&self, id: NodeId) -> Option<&Element> {
        match &self[id].data {
            Data::Element(element) => Some(element),
            _ => None,
        }
    }
}

/// Changing.
impl Tree {
    pub fn new() -> Self {
        let mut tree = Tree { nodes: Vec::new(), names: Names::new(), quirks: Quirks::No };
        tree.add(Data::Document);
        tree
    }

    /// A new node that stands nowhere yet.
    pub fn add(&mut self, data: Data) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node { parent: None, previous: None, next: None, first_child: None, last_child: None, data });
        id
    }

    pub fn add_element(&mut self, ns: Ns, name: Name, attrs: Vec<Attr>) -> NodeId {
        let is_template = ns == Ns::Html && name == n::TEMPLATE;
        let contents = is_template.then(|| self.add(Data::Contents));
        self.add(Data::Element(Element { ns, name, attrs, contents, shadow: None }))
    }

    /// Puts a node that stands nowhere into a parent, before one of its children or at the end.
    pub fn insert(&mut self, id: NodeId, parent: NodeId, before: Option<NodeId>) {
        let previous = match before {
            Some(next) => self[next].previous.replace(id),
            None => self[parent].last_child.replace(id),
        };
        match previous {
            Some(previous) => self[previous].next = Some(id),
            None => self[parent].first_child = Some(id),
        }
        let node = &mut self[id];
        (node.parent, node.previous, node.next) = (Some(parent), previous, before);
    }

    pub fn detach(&mut self, id: NodeId) {
        let node = &mut self[id];
        let (parent, previous, next) = (node.parent.take(), node.previous.take(), node.next.take());
        let Some(parent) = parent else { return };
        match previous {
            Some(previous) => self[previous].next = next,
            None => self[parent].first_child = next,
        }
        match next {
            Some(next) => self[next].previous = previous,
            None => self[parent].last_child = previous,
        }
    }

    /// Text that follows text joins it, so two text nodes never stand side by side.
    pub fn insert_text(&mut self, text: &str, parent: NodeId, before: Option<NodeId>) {
        let previous = before.map_or(self[parent].last_child, |next| self[next].previous);
        if let Some(previous) = previous
            && let Data::Text(old) = &mut self[previous].data
        {
            old.push_str(text);
            return;
        }
        let id = self.add(Data::Text(text.to_string()));
        self.insert(id, parent, before);
    }
}
