use std::fmt;

/// Index of a node inside its [`Document`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(u32);

#[derive(Debug)]
enum NodeData {
    /// The synthetic root that owns all top-level nodes.
    Root,
    Element {
        name: Box<str>,
        attrs: Vec<(Box<str>, Box<str>)>,
    },
    Text(Box<str>),
}

#[derive(Debug)]
struct Node {
    data: NodeData,
    parent: Option<NodeId>,
    first_child: Option<NodeId>,
    last_child: Option<NodeId>,
    next_sibling: Option<NodeId>,
}

/// A parsed document: an arena of nodes.
#[derive(Debug)]
pub struct Document {
    nodes: Vec<Node>,
}

impl Document {
    pub(crate) fn new() -> Self {
        let root = Node {
            data: NodeData::Root,
            parent: None,
            first_child: None,
            last_child: None,
            next_sibling: None,
        };
        Self { nodes: vec![root] }
    }

    pub(crate) const ROOT: NodeId = NodeId(0);

    fn push(&mut self, parent: NodeId, data: NodeData) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            data,
            parent: Some(parent),
            first_child: None,
            last_child: None,
            next_sibling: None,
        });
        match self.nodes[parent.0 as usize].last_child.replace(id) {
            Some(prev) => self.nodes[prev.0 as usize].next_sibling = Some(id),
            None => self.nodes[parent.0 as usize].first_child = Some(id),
        }
        id
    }

    pub(crate) fn push_element(
        &mut self,
        parent: NodeId,
        name: &str,
        attrs: Vec<(Box<str>, Box<str>)>,
    ) -> NodeId {
        self.push(parent, NodeData::Element { name: name.into(), attrs })
    }

    pub(crate) fn push_text(&mut self, parent: NodeId, text: &str) {
        if !text.is_empty() {
            self.push(parent, NodeData::Text(text.into()));
        }
    }

    pub(crate) fn name_of(&self, id: NodeId) -> &str {
        match &self.nodes[id.0 as usize].data {
            NodeData::Element { name, .. } => name,
            _ => "",
        }
    }

    /// The synthetic root node; its children are the top-level nodes.
    pub fn root(&self) -> NodeRef<'_> {
        NodeRef { doc: self, id: Self::ROOT }
    }

    /// Resolve an id obtained from [`NodeRef::id`].
    pub fn get(&self, id: NodeId) -> NodeRef<'_> {
        NodeRef { doc: self, id }
    }
}

/// A cheap, copyable handle to one node of a [`Document`].
#[derive(Clone, Copy)]
pub struct NodeRef<'a> {
    doc: &'a Document,
    id: NodeId,
}

impl fmt::Debug for NodeRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.node().data {
            NodeData::Root => write!(f, "#root"),
            NodeData::Element { name, .. } => write!(f, "<{name}>"),
            NodeData::Text(t) => write!(f, "{t:?}"),
        }
    }
}

impl<'a> NodeRef<'a> {
    fn node(&self) -> &'a Node {
        &self.doc.nodes[self.id.0 as usize]
    }

    fn at(&self, id: NodeId) -> Self {
        Self { doc: self.doc, id }
    }

    pub fn id(&self) -> NodeId {
        self.id
    }

    pub fn is_element(&self) -> bool {
        matches!(self.node().data, NodeData::Element { .. })
    }

    /// Qualified element name as written (`dc:title`); empty for non-elements.
    pub fn name(&self) -> &'a str {
        match &self.node().data {
            NodeData::Element { name, .. } => name,
            _ => "",
        }
    }

    /// Element name without its namespace prefix (`title` for `dc:title`).
    pub fn local_name(&self) -> &'a str {
        local(self.name())
    }

    /// The text of a text node; `None` for elements.
    pub fn as_text(&self) -> Option<&'a str> {
        match &self.node().data {
            NodeData::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Attribute value by qualified name, or by local name if no qualified
    /// attribute matches (so `attr("href")` finds `xlink:href`).
    pub fn attr(&self, name: &str) -> Option<&'a str> {
        let NodeData::Element { attrs, .. } = &self.node().data else {
            return None;
        };
        attrs
            .iter()
            .find(|(k, _)| &**k == name)
            .or_else(|| attrs.iter().find(|(k, _)| local(k) == name))
            .map(|(_, v)| &**v)
    }

    pub fn parent(&self) -> Option<Self> {
        self.node().parent.map(|id| self.at(id))
    }

    /// Nearest ancestor that is an element.
    pub fn parent_element(&self) -> Option<Self> {
        self.parent().filter(Self::is_element)
    }

    pub fn children(&self) -> impl Iterator<Item = NodeRef<'a>> {
        let this = *self;
        let mut next = self.node().first_child;
        std::iter::from_fn(move || {
            let child = this.at(next?);
            next = child.node().next_sibling;
            Some(child)
        })
    }

    /// Child elements only.
    pub fn elements(&self) -> impl Iterator<Item = NodeRef<'a>> {
        self.children().filter(Self::is_element)
    }

    /// First direct child element with this local name.
    pub fn child(&self, local_name: &str) -> Option<Self> {
        self.elements().find(|e| e.local_name() == local_name)
    }

    /// All descendants in document order (excluding `self`).
    pub fn descendants(&self) -> impl Iterator<Item = NodeRef<'a>> {
        let this = *self;
        let mut next = self.node().first_child;
        std::iter::from_fn(move || {
            let current = this.at(next?);
            next = current.node().first_child.or_else(|| {
                // No children: climb until a next sibling exists, staying
                // inside the subtree we were asked to walk.
                let mut up = current;
                loop {
                    if up.id == this.id {
                        return None;
                    }
                    if let Some(sibling) = up.node().next_sibling {
                        return Some(sibling);
                    }
                    up = up.parent()?;
                }
            });
            Some(current)
        })
    }

    /// First descendant element with this local name.
    pub fn find(&self, local_name: &str) -> Option<Self> {
        self.descendants().find(|n| n.is_element() && n.local_name() == local_name)
    }

    /// Concatenated text of this node and all its descendants.
    pub fn text(&self) -> String {
        let mut out = String::new();
        if let Some(t) = self.as_text() {
            out.push_str(t);
        }
        for node in self.descendants() {
            if let Some(t) = node.as_text() {
                out.push_str(t);
            }
        }
        out
    }
}

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}
