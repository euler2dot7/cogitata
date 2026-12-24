//! Page numbers through the whole book.
//!
//! A book of text has no pages of its own: how many there are depends on
//! the size of the view and of the text, and is known only once every
//! chapter has been laid out. That is too much work to do before the
//! first page is shown, so the map is filled in as chapters are laid
//! out - the one being read at once, the others in quiet moments - and
//! until then goes by estimates, from how long each chapter is.

use cogitata_layout::ChapterLayout;
use cogitata_model::{Position, TocEntry};

/// Where the pages in view are among all pages of the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookPages {
    /// The first and the last page in view, counted from zero.
    pub first: usize,
    pub last: usize,
    /// Pages in the book.
    pub count: usize,
    /// Every chapter has been counted. Otherwise these are estimates.
    pub exact: bool,
}

/// As readers are told it: "12 / 340", "12–13 / 340" with two pages in
/// view, and "~12 / 340" while these are estimates.
impl std::fmt::Display for BookPages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let about = if self.exact { "" } else { "~" };
        let (first, last, count) = (self.first + 1, self.last + 1, self.count);
        if first == last {
            write!(f, "{about}{first} / {count}")
        } else {
            write!(f, "{about}{first}–{last} / {count}")
        }
    }
}

/// How the book falls into pages, as far as that is known.
#[derive(Debug, Default)]
pub(crate) struct PageMap {
    weights: Vec<u64>,
    /// Where each page of a chapter begins; `None`: not laid out yet.
    chapters: Vec<Option<Box<[Position]>>>,
    /// For each entry of the contents, in depth-first order, its page
    /// within its chapter.
    entries: Vec<usize>,
    /// Pages before each chapter, and at the end of all: partly
    /// estimates until every chapter is known.
    before: Vec<usize>,
}

impl PageMap {
    /// `weights`: how long each chapter is, in any unit.
    pub fn new(weights: Vec<u64>, toc: &[TocEntry]) -> Self {
        let mut entries = 0;
        TocEntry::walk(toc, &mut |_, _| entries += 1);
        let chapters = vec![None; weights.len()];
        Self { before: vec![0; weights.len() + 1], weights, chapters, entries: vec![0; entries] }
    }

    /// The view or the text has changed: nothing is known any more.
    pub fn clear(&mut self) {
        self.chapters.fill(None);
    }

    /// A chapter was laid out, in pages of its own.
    pub fn record(&mut self, chapter: usize, layout: &ChapterLayout, toc: &[TocEntry]) {
        let Some(known) = self.chapters.get_mut(chapter) else { return };
        let mut starts: Vec<Position> = layout.pages.iter().map(|page| page.start).collect();
        if starts.is_empty() {
            starts.push(Position::default());
        }
        *known = Some(starts.into());
        let mut index = 0;
        TocEntry::walk(toc, &mut |_, entry| {
            if entry.target.chapter == chapter {
                let anchor = entry.target.anchor.as_deref();
                self.entries[index] = anchor.and_then(|id| layout.page_of_anchor(id)).unwrap_or(0);
            }
            index += 1;
        });
        self.add_up();
    }

    /// Pages before each chapter. Chapters not laid out yet are taken
    /// to hold as many for their length as the others do.
    fn add_up(&mut self) {
        let (mut pages, mut weight) = (0u64, 0u64);
        for (known, own) in self.chapters.iter().zip(&self.weights) {
            if let Some(starts) = known {
                pages += starts.len() as u64;
                weight += own;
            }
        }
        let rate = pages as f64 / weight.max(1) as f64;
        let mut total = 0;
        for (index, known) in self.chapters.iter().enumerate() {
            self.before[index] = total;
            total += match known {
                Some(starts) => starts.len(),
                None => ((self.weights[index] as f64 * rate).round() as usize).max(1),
            };
        }
        self.before[self.chapters.len()] = total;
    }

    /// The first chapter that has not been laid out.
    pub fn missing(&self) -> Option<usize> {
        self.chapters.iter().position(Option::is_none)
    }

    pub fn count(&self) -> usize {
        self.before.last().copied().unwrap_or(0).max(1)
    }

    /// Pages in a chapter.
    pub fn pages_in(&self, chapter: usize) -> usize {
        match (self.before.get(chapter), self.before.get(chapter + 1)) {
            (Some(from), Some(to)) => (to - from).max(1),
            _ => 1,
        }
    }

    /// The page of the book that is page `page` of a chapter.
    pub fn page(&self, chapter: usize, page: usize) -> usize {
        let from = self.before.get(chapter).copied().unwrap_or(0);
        (from + page.min(self.pages_in(chapter) - 1)).min(self.count() - 1)
    }

    /// The page that holds a position.
    pub fn page_of(&self, chapter: usize, position: Position) -> usize {
        let starts = self.chapters.get(chapter).and_then(Option::as_deref).unwrap_or_default();
        self.page(chapter, starts.partition_point(|&start| start <= position).saturating_sub(1))
    }

    /// The page an entry of the contents leads to.
    pub fn page_of_entry(&self, entry: usize, chapter: usize) -> usize {
        let known = self.chapters.get(chapter).is_some_and(Option::is_some);
        let page = if known { self.entries.get(entry).copied().unwrap_or(0) } else { 0 };
        self.page(chapter, page)
    }

    /// The chapter a page of the book is in, and its number there.
    pub fn find(&self, page: usize) -> Option<(usize, usize)> {
        if self.chapters.is_empty() || page >= self.count() {
            return None;
        }
        let chapter = self.before.partition_point(|&before| before <= page).checked_sub(1)?;
        Some((chapter, page - self.before[chapter]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_told_from_one_and_estimates_as_such() {
        let one = BookPages { first: 11, last: 11, count: 340, exact: true };
        assert_eq!(one.to_string(), "12 / 340");
        assert_eq!(BookPages { last: 12, exact: false, ..one }.to_string(), "~12–13 / 340");
    }
}
