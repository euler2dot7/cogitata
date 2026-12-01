//! The table of contents as a tree whose branches open and close.
//!
//! Only what is open and what is not is kept here, by the number of each
//! entry in depth-first order (the order of [`TocEntry::walk`], and of
//! `Session::current_toc_index`). The titles and where the entries lead
//! stay in the book; how a row looks is the front end's business.

use cogitata_model::TocEntry;

/// Contents with at most this many entries are shown whole to begin
/// with; longer ones begin with their branches closed.
const OPEN_WHOLE: usize = 40;

#[derive(Debug, Clone, Copy)]
struct Node {
    depth: usize,
    parent: Option<usize>,
    /// How many entries lie below this one, at any depth.
    below: usize,
    open: bool,
}

/// Which branches of a table of contents are open.
#[derive(Debug, Clone, Default)]
pub struct Outline {
    nodes: Vec<Node>,
}

impl Outline {
    pub fn new(toc: &[TocEntry]) -> Self {
        let mut nodes: Vec<Node> = Vec::new();
        // The entries on the way down to the one being visited.
        let mut path: Vec<usize> = Vec::new();
        TocEntry::walk(toc, &mut |depth, _| {
            path.truncate(depth);
            for &above in &path {
                nodes[above].below += 1;
            }
            path.push(nodes.len());
            let parent = depth.checked_sub(1).and_then(|at| path.get(at).copied());
            nodes.push(Node { depth, parent, below: 0, open: false });
        });
        let whole = nodes.len() <= OPEN_WHOLE;
        for node in &mut nodes {
            node.open = whole && node.below > 0;
        }
        Self { nodes }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn depth(&self, entry: usize) -> usize {
        self.nodes.get(entry).map_or(0, |node| node.depth)
    }

    pub fn parent(&self, entry: usize) -> Option<usize> {
        self.nodes.get(entry)?.parent
    }

    /// The first entry below a branch.
    pub fn first_child(&self, entry: usize) -> Option<usize> {
        self.nodes.get(entry).filter(|node| node.below > 0).map(|_| entry + 1)
    }

    /// Whether an entry is a branch, and then whether it is open:
    /// `None` for an entry with nothing below it.
    pub fn branch(&self, entry: usize) -> Option<bool> {
        self.nodes.get(entry).filter(|node| node.below > 0).map(|node| node.open)
    }

    /// Whether any entry has others below it: whether there is anything
    /// to open or close at all.
    pub fn has_branches(&self) -> bool {
        self.nodes.iter().any(|node| node.below > 0)
    }

    /// Open or close a branch. Returns whether that changed anything.
    pub fn set_open(&mut self, entry: usize, open: bool) -> bool {
        match self.nodes.get_mut(entry) {
            Some(node) if node.below > 0 && node.open != open => {
                node.open = open;
                true
            }
            _ => false,
        }
    }

    /// Open a closed branch, close an open one.
    pub fn toggle(&mut self, entry: usize) -> bool {
        self.branch(entry).is_some_and(|open| self.set_open(entry, !open))
    }

    /// Open every branch, or close every one.
    pub fn set_all(&mut self, open: bool) {
        for node in self.nodes.iter_mut().filter(|node| node.below > 0) {
            node.open = open;
        }
    }

    /// Open what an entry lies under, so that it is in view.
    pub fn reveal(&mut self, entry: usize) {
        let mut above = self.parent(entry);
        while let Some(at) = above {
            self.nodes[at].open = true;
            above = self.nodes[at].parent;
        }
    }

    /// The entry itself if it is in view, or else the nearest one above
    /// it that is: the closed branch it lies in.
    pub fn shown_for(&self, entry: usize) -> usize {
        let mut shown = entry;
        let mut above = self.parent(entry);
        while let Some(at) = above {
            if !self.nodes[at].open {
                shown = at;
            }
            above = self.nodes[at].parent;
        }
        shown
    }

    /// The entries in view, in order: those under no closed branch.
    pub fn visible(&self) -> impl Iterator<Item = usize> + '_ {
        let mut next = 0;
        std::iter::from_fn(move || {
            let entry = next;
            let node = self.nodes.get(entry)?;
            // What lies below a closed branch is stepped over.
            next = entry + 1 + if node.open { 0 } else { node.below };
            Some(entry)
        })
    }
}

#[cfg(test)]
mod tests {
    use cogitata_model::Target;

    use super::*;

    fn entry(title: &str, children: Vec<TocEntry>) -> TocEntry {
        TocEntry { title: title.into(), target: Target { chapter: 0, anchor: None }, children }
    }

    /// 0 Part one { 1 A { 2 a, 3 b }, 4 B }, 5 Part two { 6 C }, 7 End.
    fn book() -> Vec<TocEntry> {
        let a = entry("A", vec![entry("a", vec![]), entry("b", vec![])]);
        vec![
            entry("Part one", vec![a, entry("B", vec![])]),
            entry("Part two", vec![entry("C", vec![])]),
            entry("End", vec![]),
        ]
    }

    fn shown(outline: &Outline) -> Vec<usize> {
        outline.visible().collect()
    }

    #[test]
    fn short_contents_are_whole_and_branches_close_and_open() {
        let mut outline = Outline::new(&book());
        assert_eq!((outline.len(), outline.has_branches()), (8, true));
        assert_eq!(shown(&outline), [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!((outline.branch(0), outline.branch(2), outline.branch(7)), (Some(true), None, None));
        assert_eq!(
            (outline.depth(3), outline.parent(3), outline.parent(4), outline.parent(7)),
            (2, Some(1), Some(0), None)
        );
        assert_eq!((outline.first_child(1), outline.first_child(4)), (Some(2), None));
        // A closed branch hides all that is below it, at any depth.
        assert!(outline.toggle(0) && !outline.toggle(3));
        assert_eq!(shown(&outline), [0, 5, 6, 7]);
        assert_eq!((outline.shown_for(3), outline.shown_for(6), outline.shown_for(0)), (0, 6, 0));
        // An inner branch keeps its own state under a closed outer one.
        assert!(outline.set_open(1, false) && !outline.set_open(1, false));
        assert!(outline.toggle(0));
        assert_eq!(shown(&outline), [0, 1, 4, 5, 6, 7]);
        assert_eq!(outline.shown_for(2), 1);
        outline.set_all(false);
        assert_eq!(shown(&outline), [0, 5, 7]);
        // An entry is brought into view by opening what it lies under.
        outline.reveal(3);
        assert_eq!(shown(&outline), [0, 1, 2, 3, 4, 5, 7]);
        outline.set_all(true);
        assert_eq!(shown(&outline).len(), 8);
    }

    #[test]
    fn long_contents_begin_closed_and_flat_ones_have_nothing_to_open() {
        let chapter =
            |n: usize| entry(&format!("Chapter {n}"), vec![entry("One", vec![]), entry("Two", vec![])]);
        let long: Vec<TocEntry> = (0..20).map(chapter).collect();
        let outline = Outline::new(&long);
        assert_eq!((outline.len(), outline.visible().count()), (60, 20));
        assert_eq!(outline.branch(3), Some(false));
        let flat: Vec<TocEntry> = (0..100).map(|n| entry(&n.to_string(), vec![])).collect();
        let mut outline = Outline::new(&flat);
        assert!(!outline.has_branches() && !outline.toggle(5));
        assert_eq!(outline.visible().count(), 100);
        assert!(Outline::new(&[]).is_empty());
        // Numbers past the end are nobody's.
        assert_eq!((outline.branch(500), outline.parent(500), outline.shown_for(500)), (None, None, 500));
        outline.reveal(500);
    }
}
