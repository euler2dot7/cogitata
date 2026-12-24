//! All the places where words looked for stand, as a list.
//!
//! The list is made only when it is asked for, a little at a time in
//! quiet moments, so that a long book holds nothing up. What is here is
//! the list alone: how a row looks is the side panel's business, and
//! going to a place the reader's.

use cogitata_engine::{Found, Session};

use crate::paged::PageText;

/// No more places than this are listed: a word that is everywhere is
/// not looked for by reading a list.
const MOST: usize = 1000;
/// Fixed pages looked through at a time.
const PAGES_AT_ONCE: usize = 8;

/// Where the words stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// In a book of text.
    Text(Found),
    /// On a fixed page: the page, and which of the places on it.
    Page { page: usize, nth: usize, context: String },
}

impl Place {
    /// The words with some of the text around them.
    pub fn context(&self) -> &str {
        match self {
            Place::Text(found) => &found.context,
            Place::Page { context, .. } => context,
        }
    }
}

/// The places found so far.
#[derive(Debug)]
pub struct Results {
    query: String,
    places: Vec<Place>,
    /// The chapter, or the fixed page, to be looked through next.
    next: usize,
    done: bool,
}

impl Results {
    pub fn new(query: &str) -> Self {
        Self { query: query.to_owned(), places: Vec::new(), next: 0, done: false }
    }

    /// The words, as they were typed.
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn places(&self) -> &[Place] {
        &self.places
    }

    /// Whether the whole book has been looked through (or as much of it
    /// as fills the list).
    pub fn done(&self) -> bool {
        self.done
    }

    /// Look through a little more of the book. Returns whether anything
    /// was found there.
    pub fn look_on(&mut self, session: &Session) -> bool {
        let (before, room) = (self.places.len(), MOST - self.places.len());
        let count = match session.book().pages() {
            Some(source) => {
                let needle = crate::paged::fold(&self.query);
                let to = (self.next + PAGES_AT_ONCE).min(source.page_count());
                for page in self.next..to {
                    let text = PageText::new(source.page_text(page));
                    let found = text.find(&needle).into_iter().enumerate();
                    self.places.extend(found.map(|(nth, (from, to))| Place::Page {
                        page,
                        nth,
                        context: text.around(from, to),
                    }));
                }
                self.places.truncate(MOST);
                self.next = to;
                source.page_count()
            }
            None => {
                self.places
                    .extend(session.find_all(self.next, &self.query, room).into_iter().map(Place::Text));
                self.next += 1;
                session.book().chapter_count()
            }
        };
        self.done = self.next >= count || self.places.len() >= MOST;
        self.places.len() > before
    }

    /// What there is to say about the list.
    pub fn summary(&self) -> String {
        let (query, count) = (&self.query, self.places.len());
        match (count, self.done) {
            (0, false) => format!("Looking for \u{201c}{query}\u{201d}…"),
            (0, true) => format!("\u{201c}{query}\u{201d} not found"),
            (1, true) => format!("\u{201c}{query}\u{201d}: 1 place"),
            (MOST.., _) => format!("\u{201c}{query}\u{201d}: the first {MOST} places"),
            (_, true) => format!("\u{201c}{query}\u{201d}: {count} places"),
            (_, false) => format!("\u{201c}{query}\u{201d}: {count} places so far…"),
        }
    }
}
