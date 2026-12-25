//! The contents of a book as the reader is shown them.
//!
//! A book names most entries of its contents itself. One it has no name
//! for - a list made of its pages, notes without a heading - comes with
//! an empty title and is named here, in the language spoken, by what the
//! chapter it leads to is. A format knows what a chapter is; what that is
//! called is not its business.

use cogitata_locale::say;
use cogitata_model::paged::page_of_key;
use cogitata_model::{BookSource, ChapterKind, TocEntry};

/// The contents of `book` with a name for every entry that it left
/// without one. `None` if it named them all, as most books do: its own
/// list then serves as it is, and nothing is copied.
pub(crate) fn named(book: &dyn BookSource) -> Option<Vec<TocEntry>> {
    let mut nameless = false;
    TocEntry::walk(book.toc(), &mut |_, entry| nameless |= entry.title.is_empty());
    nameless.then(|| with_names(book, book.toc()))
}

fn with_names(book: &dyn BookSource, entries: &[TocEntry]) -> Vec<TocEntry> {
    let named = |entry: &TocEntry| TocEntry {
        title: if entry.title.is_empty() { name(book, entry) } else { entry.title.clone() },
        target: entry.target.clone(),
        children: with_names(book, &entry.children),
    };
    entries.iter().map(named).collect()
}

/// What an entry without a title is called: "Pages 21-40", "Notes",
/// "Section 3".
fn name(book: &dyn BookSource, entry: &TocEntry) -> String {
    let chapter = entry.target.chapter;
    match book.chapter_kind(chapter) {
        ChapterKind::Section => say::section_number(chapter + 1),
        ChapterKind::Notes => say::BOOK_NOTES.into(),
        ChapterKind::Pages(pages) => {
            // An entry that leads into the chapter is the page it leads
            // to; one that leads to its start is all its pages.
            let aim = entry.target.anchor.as_deref().and_then(|key| page_of_key(key, pages.end));
            match aim.filter(|page| *page > pages.start) {
                Some(page) => say::page_number(page + 1),
                None if pages.len() <= 1 => say::page_number(pages.start + 1),
                None => say::pages_from_to(pages.start + 1, pages.end),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use cogitata_model::{BookError, Chapter, Metadata, Result, Target};

    use super::*;

    /// A book that is its contents and what its chapters are.
    struct Listed(Vec<TocEntry>, Vec<ChapterKind>);

    impl BookSource for Listed {
        fn metadata(&self) -> &Metadata {
            unimplemented!("not asked for")
        }
        fn toc(&self) -> &[TocEntry] {
            &self.0
        }
        fn chapter_count(&self) -> usize {
            self.1.len()
        }
        fn chapter(&self, index: usize) -> Result<Chapter> {
            Err(BookError::NotFound(index.to_string()))
        }
        fn chapter_weight(&self, _: usize) -> u64 {
            1
        }
        fn resource(&self, path: &str) -> Result<Vec<u8>> {
            Err(BookError::NotFound(path.to_owned()))
        }
        fn chapter_kind(&self, index: usize) -> ChapterKind {
            self.1[index].clone()
        }
    }

    fn entry(title: &str, chapter: usize, anchor: Option<&str>, children: Vec<TocEntry>) -> TocEntry {
        TocEntry { title: title.into(), target: Target { chapter, anchor: anchor.map(Into::into) }, children }
    }

    #[test]
    fn an_entry_without_a_title_is_named_by_what_it_leads_to() {
        let kinds = vec![
            ChapterKind::Pages(0..20),
            ChapterKind::Pages(20..21),
            ChapterKind::Section,
            ChapterKind::Notes,
        ];
        let within = vec![entry("", 0, Some("page-1"), Vec::new()), entry("", 0, Some("page-7"), Vec::new())];
        let toc = vec![
            entry("", 0, None, within),
            entry("", 1, None, Vec::new()),
            entry("", 2, None, Vec::new()),
            entry("Given", 2, None, Vec::new()),
            entry("", 3, None, Vec::new()),
        ];
        let mut titles = Vec::new();
        let named = named(&Listed(toc, kinds.clone())).expect("some have no name");
        TocEntry::walk(&named, &mut |depth, entry| titles.push((depth, entry.title.as_str())));
        assert_eq!(
            titles,
            [
                (0, "Pages 1\u{2013}20"),
                // To the first page of a chapter is to the chapter; further in, to that page.
                (1, "Pages 1\u{2013}20"),
                (1, "Page 7"),
                (0, "Page 21"),
                (0, "Section 3"),
                (0, "Given"),
                (0, "Notes"),
            ]
        );
        // A book that names all its entries keeps its own list.
        let own = vec![entry("One", 0, None, vec![entry("Two", 1, None, Vec::new())])];
        assert!(super::named(&Listed(own, kinds)).is_none());
    }
}
