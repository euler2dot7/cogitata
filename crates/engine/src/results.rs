//! All the places where words looked for stand, as a list.
//!
//! The list is made only when it is asked for, a little at a time in
//! quiet moments, so that a long book holds nothing up. What is here is
//! the list, which of its places the search is at, and going to one: how
//! a row looks is the front end's business.

use std::time::{Duration, Instant};

use cogitata_locale::say;

use crate::{fold, Found, PageText, Paged, Session};

/// No more places than this are listed: a word that is everywhere is
/// not looked for by reading a list.
const MOST: usize = 1000;
/// Fixed pages looked through at a time.
const PAGES_AT_ONCE: usize = 8;
/// How often, at most, a list that grows is worth showing anew.
const INTERVAL: Duration = Duration::from_millis(100);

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

    /// The page of the book it is on, from 0.
    pub fn page(&self, session: &Session) -> usize {
        match self {
            Place::Text(found) => session.book_page_of(&found.start),
            Place::Page { page, .. } => *page,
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
    /// How many places there were when the list was last worth showing,
    /// and when that was.
    told: (usize, Option<Instant>),
}

impl Results {
    pub fn new(query: &str) -> Self {
        Self { query: query.to_owned(), places: Vec::new(), next: 0, done: false, told: (0, None) }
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

    /// Look through a little more of the book: a chapter, or a few fixed
    /// pages. Returns whether the list is worth showing anew: at its
    /// first places, now and then while it grows, and when it is done.
    pub fn look_on(&mut self, session: &Session) -> bool {
        if self.done {
            return false;
        }
        let count = match session.book().pages() {
            Some(source) => {
                let needle = fold(&self.query);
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
                let room = MOST - self.places.len();
                self.places
                    .extend(session.find_all(self.next, &self.query, room).into_iter().map(Place::Text));
                self.next += 1;
                session.book().chapter_count()
            }
        };
        self.done = self.next >= count || self.places.len() >= MOST;
        let (before, when) = self.told;
        let grown = self.places.len() > before && when.is_none_or(|when| when.elapsed() >= INTERVAL);
        if self.done || grown {
            self.told = (self.places.len(), Some(Instant::now()));
        }
        self.done || grown
    }

    /// The place in the list that the search is at. `pages` are those of
    /// a book whose pages are fixed, which has its search there.
    pub fn current(&self, session: &Session, pages: Option<&Paged>) -> Option<usize> {
        match pages {
            Some(paged) => {
                let at = paged.current_hit()?;
                let is_there = |p: &Place| matches!(p, Place::Page { page, nth, .. } if (*page, *nth) == at);
                self.places.iter().position(is_there)
            }
            None => {
                let is_there = |place: &Place| matches!(place, Place::Text(found) if session.is_at(found));
                self.places.iter().position(is_there)
            }
        }
    }

    /// Go to one of the places in the list; the search goes on from it.
    /// `None`: there is no such place. Else what to tell the reader of
    /// it, which is nothing in a book of text.
    pub fn go_to(&self, index: usize, session: &mut Session, pages: Option<&mut Paged>) -> Option<String> {
        match (self.places.get(index)?, pages) {
            (Place::Text(found), _) => session.go_to_found(found).then(String::new),
            (&Place::Page { page, nth, .. }, Some(paged)) => {
                let told = paged.go_to_hit(session.book().pages()?, page, nth);
                paged.lead(session);
                Some(told)
            }
            (Place::Page { .. }, None) => None,
        }
    }

    /// What there is to say about the list.
    pub fn summary(&self) -> String {
        let (query, count) = (&self.query, self.places.len());
        match (count, self.done) {
            (0, false) => say::looking_for(query),
            (0, true) => say::not_found(query),
            (MOST.., _) => say::places_first(query, MOST),
            (_, true) => say::places_found(query, count),
            (_, false) => say::places_so_far(query, count),
        }
    }
}
