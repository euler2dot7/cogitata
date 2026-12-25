//! The highlights, notes and bookmarks of the open book as a document:
//! which part of the book and which page each is in is known here.

use std::io;
use std::path::PathBuf;

use cogitata_annotations::{to_markdown, Entry, Exporter};
use cogitata_locale::say;
use cogitata_model::{Block, Chapter, Inline, Locator, Position, TocEntry};

use crate::Session;

impl Session {
    /// Write out the book's highlights, notes and bookmarks. `title`:
    /// what the book is called. Returns where they went; `None` if the
    /// book has none.
    ///
    /// The pages of a book of text that are not counted yet are counted
    /// first: a page number that is only an estimate is not for a file.
    pub fn export_notes(&mut self, title: &str, exporter: &dyn Exporter) -> io::Result<Option<PathBuf>> {
        if self.annotations().is_empty() {
            return Ok(None);
        }
        while self.book().pages().is_none() && self.count_pages() {}
        let sections = self.sections();
        let entries: Vec<Entry<'_>> = self
            .annotations()
            .iter()
            .zip(sections)
            .map(|(annotation, section)| {
                let place = Locator { chapter: annotation.chapter, position: annotation.start };
                let page = match self.book().pages() {
                    Some(source) => (source.page_at(&place) + 1).to_string(),
                    // How many there are says how large they are.
                    None => say::page_of(self.book_page_of(&place) + 1, self.book_pages().count),
                };
                Entry { annotation, section, page }
            })
            .collect();
        let text = to_markdown(title, &self.metadata().authors, &entries);
        text.map(|text| exporter.export(&text)).transpose()
    }

    /// For each annotation the title of the entry of the contents it
    /// comes under. Only chapters that have annotations, and entries
    /// that lead to a place inside them, are read.
    fn sections(&self) -> Vec<Option<&str>> {
        let mut entries = Vec::new();
        TocEntry::walk(self.toc(), &mut |_, entry| entries.push(entry));
        let mut read: Option<(usize, Vec<Position>)> = None;
        let mut sections = Vec::with_capacity(self.annotations().len());
        // (In reading order, so that each chapter is read once.)
        for annotation in self.annotations().iter() {
            let chapter = annotation.chapter;
            if read.as_ref().is_none_or(|(of, _)| *of != chapter) {
                read = Some((chapter, self.starts(&entries, chapter)));
            }
            let mut starts = read.iter().flat_map(|(_, starts)| starts);
            let mut section = None;
            for entry in &entries {
                let reached = match entry.target.chapter {
                    earlier if earlier < chapter => true,
                    same if same == chapter => starts.next().is_some_and(|&start| start <= annotation.start),
                    _ => false,
                };
                if reached {
                    section = Some(entry.title.as_str());
                }
            }
            sections.push(section);
        }
        sections
    }

    /// Where in a chapter each of the entries that lead to it begins.
    fn starts(&self, entries: &[&TocEntry], chapter: usize) -> Vec<Position> {
        let anchors: Vec<Option<&str>> = entries
            .iter()
            .filter(|entry| entry.target.chapter == chapter)
            .map(|entry| entry.target.anchor.as_deref())
            .collect();
        let content =
            if anchors.iter().any(Option::is_some) { self.book().chapter(chapter).ok() } else { None };
        let start = |anchor: Option<&str>| place_of(content.as_ref()?, anchor?);
        anchors.into_iter().map(|anchor| start(anchor).unwrap_or_default()).collect()
    }
}

/// Where in a chapter a named place is.
fn place_of(chapter: &Chapter, anchor: &str) -> Option<Position> {
    chapter.blocks.iter().zip(0u32..).find_map(|(content, block)| {
        let Block::Paragraph(paragraph) = content else { return None };
        let named = |inline: &Inline| matches!(inline, Inline::Anchor(name) if **name == *anchor);
        let inline = paragraph.inlines.iter().position(named)? as u32;
        Some(Position { block, inline, byte: 0 })
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use cogitata_annotations::HighlightColor;

    use super::*;

    #[derive(Default)]
    struct Kept(RefCell<String>);

    impl Exporter for Kept {
        fn export(&self, text: &str) -> io::Result<PathBuf> {
            *self.0.borrow_mut() = text.to_owned();
            Ok("kept.md".into())
        }
    }

    #[test]
    fn annotations_come_with_their_section_and_page() {
        let mut session = crate::tests::open(None);
        let kept = Kept::default();
        assert_eq!(session.export_notes("Fake", &kept).unwrap(), None);
        assert!(!session.pages_counted(), "nothing is counted for nothing");
        // The contents: "Zero" at chapter 0, "Two" at chapter 2 and "Two,
        // later" at its paragraph p9.
        let place = |block, byte| Position { block, inline: 1, byte };
        for (chapter, block, quote) in [(2, 9, "nine"), (2, 8, "eight"), (1, 0, "one"), (0, 3, "three")] {
            let color = HighlightColor::Yellow;
            session.add_highlight(chapter, place(block, 0), place(block, 4), color, quote.into()).unwrap();
        }
        assert_eq!(session.export_notes("Fake", &kept).unwrap(), Some("kept.md".into()));
        let text = kept.0.into_inner();
        let shown: Vec<&str> = text
            .lines()
            .filter(|line| line.starts_with("### ") || line.len() > 3 && line.starts_with("> "))
            .collect();
        let page = |chapter, block| {
            let place = Locator { chapter, position: place(block, 0) };
            format!("> — page {} of {}", session.book_page_of(&place) + 1, session.book_pages().count)
        };
        assert!(session.pages_counted());
        let expected = [
            "### Zero",
            "> three",
            &page(0, 3),
            "> one",
            &page(1, 0),
            "### Two",
            "> eight",
            &page(2, 8),
            "### Two, later",
            "> nine",
            &page(2, 9),
        ];
        assert_eq!(shown, expected);
    }
}
