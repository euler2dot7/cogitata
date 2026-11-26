/// What the selector matcher needs to know about a tree node.
///
/// Implement this for your own element type to use [`crate::Stylesheet`]
/// with any document tree.
pub trait Element: Sized {
    /// Element name, lower-case, without namespace prefix.
    fn tag(&self) -> &str;
    fn id(&self) -> Option<&str>;
    fn has_class(&self, class: &str) -> bool;
    fn parent(&self) -> Option<Self>;
}

/// Selector weight as `(ids, classes, tags)`; compares in cascade order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Specificity(pub u16, pub u16, pub u16);

/// `tag#id.class.class` - conditions on a single element.
#[derive(Debug, Default, PartialEq, Eq)]
struct Compound {
    tag: Option<Box<str>>,
    id: Option<Box<str>>,
    classes: Vec<Box<str>>,
}

impl Compound {
    fn matches<E: Element>(&self, element: &E) -> bool {
        self.tag.as_deref().is_none_or(|t| element.tag().eq_ignore_ascii_case(t))
            && self.id.as_deref().is_none_or(|i| element.id() == Some(i))
            && self.classes.iter().all(|c| element.has_class(c))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
}

/// A complex selector, stored right to left: the subject compound first,
/// then each ancestor condition with the combinator leading to it.
#[derive(Debug)]
pub(crate) struct Selector {
    subject: Compound,
    ancestors: Vec<(Combinator, Compound)>,
}

impl Selector {
    /// Parse one complex selector; `None` if it uses unsupported syntax.
    pub(crate) fn parse(source: &str) -> Option<Self> {
        let mut parts: Vec<(Combinator, Compound)> = Vec::new();
        let mut pending = Combinator::Descendant;
        let spaced = source.replace('>', " > ");
        for token in spaced.split_whitespace() {
            if token == ">" {
                pending = Combinator::Child;
            } else {
                parts.push((pending, parse_compound(token)?));
                pending = Combinator::Descendant;
            }
        }
        // `parts[i].0` is the combinator *before* compound i; re-associate
        // it with the ancestor it leads to while reversing.
        let (mut link, subject) = parts.pop()?;
        let mut ancestors = Vec::with_capacity(parts.len());
        while let Some((before, compound)) = parts.pop() {
            ancestors.push((link, compound));
            link = before;
        }
        Some(Self { subject, ancestors })
    }

    pub(crate) fn specificity(&self) -> Specificity {
        let mut s = Specificity::default();
        for c in std::iter::once(&self.subject).chain(self.ancestors.iter().map(|(_, c)| c)) {
            s.0 += u16::from(c.id.is_some());
            s.1 += c.classes.len() as u16;
            s.2 += u16::from(c.tag.is_some());
        }
        s
    }

    pub(crate) fn matches<E: Element>(&self, element: &E) -> bool {
        self.subject.matches(element) && matches_ancestors(&self.ancestors, element)
    }
}

fn matches_ancestors<E: Element>(conditions: &[(Combinator, Compound)], element: &E) -> bool {
    let Some(((combinator, compound), rest)) = conditions.split_first() else {
        return true;
    };
    let mut candidate = element.parent();
    while let Some(ancestor) = candidate {
        if compound.matches(&ancestor) && matches_ancestors(rest, &ancestor) {
            return true;
        }
        if *combinator == Combinator::Child {
            return false;
        }
        candidate = ancestor.parent();
    }
    false
}

fn parse_compound(token: &str) -> Option<Compound> {
    let mut compound = Compound::default();
    let mut rest = token;
    // Leading type selector or `*`.
    let head_len = rest.find(['.', '#']).unwrap_or(rest.len());
    let (head, tail) = rest.split_at(head_len);
    if !head.is_empty() && head != "*" {
        if !is_identifier(head) {
            return None;
        }
        compound.tag = Some(head.to_ascii_lowercase().into());
    }
    rest = tail;
    while !rest.is_empty() {
        let kind = rest.as_bytes()[0];
        let body = &rest[1..];
        let len = body.find(['.', '#']).unwrap_or(body.len());
        let (name, tail) = body.split_at(len);
        if !is_identifier(name) {
            return None;
        }
        match kind {
            b'.' => compound.classes.push(name.into()),
            _ => compound.id = Some(name.into()),
        }
        rest = tail;
    }
    Some(compound)
}

/// Rejects everything we do not implement: `:hover`, `[attr]`, `+`, `~`...
fn is_identifier(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}
