//! What a book tells the app: where the reader is, its lists, its texts.
//!
//! All of it goes to the Java side as records of text, the fields in the
//! order `wire.rs` gives them.

use std::cell::RefCell;
use std::io;
use std::path::PathBuf;

use cogitata_annotations::{AnnotationId, Exporter};
use cogitata_engine::BookPages;
use cogitata_locale::say;
use cogitata_model::paged::page_of_key;
use cogitata_model::{Locator, PageSource, Position, Target, TocEntry};

use crate::book;
use crate::pages::Pages;
use crate::reading::{Reading, NOTE_MOST};
use crate::wire::{field, flag, list, record, records, text};

impl Reading {
    /// What the book is called: by itself, or by its file.
    pub fn title(&self) -> String {
        // A book without a title is called by its file. The formats see only where Android keeps
        // the file for now (a descriptor, a copy), so a title that is that file's name is none.
        let own = self.session.metadata().title.trim();
        match if self.stem == own { "" } else { own } {
            "" => match book::title_of(&self.name) {
                name if name.is_empty() => say::UNTITLED.into(),
                name => name,
            },
            own => own.to_owned(),
        }
    }

    /// The page of the book that a place is on, from 1.
    fn page_of(&self, place: &Locator) -> usize {
        match self.pages() {
            Some(pages) => pages.page_at(place) + 1,
            None => self.session.book_page_of(place) + 1,
        }
    }

    /// Where the reader is and what the app shows around the page, as
    /// one record (`wire::field`). The notice in it is told once: it is
    /// gone after.
    pub fn state(&mut self) -> String {
        let info = self.session.page_info();
        let place = self.session.locator();
        // (Asked first: the text of a page may have to be read for it.)
        let ends = match &mut self.fixed {
            Some(pages) => pages.selection_ends(&self.session),
            None => self.selection_ends(),
        };
        let in_view = self.fixed.as_ref().map(|pages| (pages.in_view(), pages.count()));
        let (pages, share) = match in_view {
            Some(((first, last), count)) => {
                let share = first as f32 / count.saturating_sub(1).max(1) as f32;
                (BookPages { first, last, count, exact: true }, share)
            }
            None => {
                let pages = self.session.book_pages();
                let share = match pages.exact {
                    true => pages.first as f32 / pages.count.saturating_sub(1).max(1) as f32,
                    false => info.progress,
                };
                (pages, share)
            }
        };
        let bookmarked = match in_view {
            Some(((first, last), _)) => self.session.bookmark_on_pages(first, last).is_some(),
            None => self.session.bookmark_in_view().is_some(),
        };
        let fixed = self.fixed.as_ref();
        let flags = [
            (flag::CAN_GO_BACK, self.session.can_go_back()),
            (flag::BOOKMARKED, bookmarked),
            (flag::FIXED, fixed.is_some()),
            (flag::COUNTING, fixed.is_none() && !self.session.pages_counted()),
            (flag::SELECTING, self.session.selection().is_some() || fixed.is_some_and(Pages::selecting)),
            (flag::TWO_PAGES, pages.last > pages.first || info.shown > 1),
            (flag::HAS_CONTENTS, !self.session.toc().is_empty()),
            (flag::ENLARGED, fixed.is_some_and(Pages::enlarged)),
            (flag::MOVES, fixed.is_some_and(Pages::moves) || self.session.is_scrolling()),
            // Pages that are pictures can always be drawn ahead; a book
            // of text has its pages to count.
            (flag::WORK, fixed.is_some() || !self.session.pages_counted()),
        ];
        let flags: i32 = flags.iter().filter(|(_, on)| *on).map(|(bit, _)| bit).sum();
        let theme = self.view.theme();
        let colours = [theme.background, theme.text, theme.muted, theme.link, theme.selection]
            .map(|colour| (0xFF00_0000 | colour.to_pixel()).to_string())
            .join(" ");
        // Pages of the part still to read, this one counted: a book of text.
        let left = match fixed {
            Some(_) => String::new(),
            None => info.page_count.saturating_sub(info.page).to_string(),
        };
        let position = place.position;
        let mut fields = vec![String::new(); field::ALL.len()];
        let mut set = |which: i32, value: String| fields[which as usize] = value;
        set(field::LABEL, pages.to_string());
        set(field::SHARE, share.clamp(0.0, 1.0).to_string());
        set(field::SECTION, self.session.section_title().unwrap_or_default().to_owned());
        set(field::FLAGS, flags.to_string());
        set(
            field::PLACE,
            format!("{} {} {} {}", place.chapter, position.block, position.inline, position.byte),
        );
        set(field::NOTICE, self.notice.take().unwrap_or_default());
        set(field::COLOURS, colours);
        set(field::TITLE, self.title());
        set(field::AUTHOR, self.session.metadata().authors.join(", "));
        set(field::PAGES, pages.count.to_string());
        set(field::FIRST_PAGE, pages.first.to_string());
        set(field::LEFT, left);
        set(field::SELECTION, ends);
        let step = match fixed {
            Some(pages) => pages.step_distance().round(),
            None if self.session.is_scrolling() => self.session.scroll_step().round(),
            None => 0.0,
        };
        set(field::STEP, step.to_string());
        // (Pages that are pictures are painted as they move: they have no such window yet.)
        let window = self.session.strip_window().filter(|_| fixed.is_none());
        set(field::WINDOW, window.map(|(top, rows)| format!("{top} {rows}")).unwrap_or_default());
        // (Nothing is not written as a little less than nothing.)
        let travel = if self.travel.abs() < 0.005 { 0.0 } else { self.travel };
        set(field::TRAVEL, format!("{travel:.2}"));
        record(&fields)
    }

    /// Where the selection begins and ends on the screen, for handles to
    /// stand there: "x y x y", the points at the foot of its first and
    /// after its last letter; -1 for an end that is on another page.
    fn selection_ends(&self) -> String {
        let Some((start, end)) = self.session.selection() else { return String::new() };
        let (mut first, mut last) = (None, None);
        for (area, page) in self.session.pages_in_view() {
            let lines = page.range_rects(start, end, self.session.chapter(), &*self.dressed);
            let begins = page.position_at(f32::MIN, f32::MIN, self.session.chapter(), &*self.dressed);
            let Some((top, bottom)) = lines.first().zip(lines.last()) else { continue };
            // The first line in view is the selection's own only if it
            // does not begin before this page.
            if first.is_none() && last.is_none() && begins.is_none_or(|begins| begins <= start) {
                first = Some((area.x + top.x, area.y + top.y + top.h));
            }
            last = Some((area.x + bottom.x + bottom.w, area.y + bottom.y + bottom.h));
        }
        let point = |point: Option<(f32, f32)>| match point {
            Some((x, y)) => format!("{} {}", x.round(), y.round()),
            None => "-1 -1".to_owned(),
        };
        format!("{} {}", point(first), point(last))
    }

    /// The contents, the bookmarks, the highlights or the places found, a
    /// record for each.
    pub fn list(&self, which: i32) -> String {
        match which {
            list::CONTENTS => {
                let current = self.session.current_toc_index();
                let mut rows = Vec::new();
                TocEntry::walk(self.session.toc(), &mut |depth, entry| {
                    let number = rows.len();
                    let page = match self.pages() {
                        Some(pages) => fixed_page_of(pages, &entry.target) + 1,
                        None => self.session.book_page_of_entry(number, &entry.target) + 1,
                    };
                    let here = u8::from(current == Some(number));
                    rows.push(record(&[
                        depth.to_string(),
                        page.to_string(),
                        here.to_string(),
                        entry.title.clone(),
                    ]));
                });
                records(rows)
            }
            list::BOOKMARKS | list::HIGHLIGHTS => {
                let marks = self.session.annotations().iter();
                let wanted = marks.filter(|mark| mark.is_bookmark() == (which == list::BOOKMARKS));
                records(wanted.map(|mark| {
                    let page = self.page_of(&Locator { chapter: mark.chapter, position: mark.start });
                    let words = match mark.quote.trim() {
                        "" => say::page_number(page),
                        quote => quote.to_owned(),
                    };
                    let colour = mark.color.index().to_string();
                    record(&[mark.id.0.to_string(), page.to_string(), colour, words, mark.note.clone()])
                }))
            }
            list::FOUND => {
                let Some(found) = &self.places else { return String::new() };
                let here = found.current(&self.session, self.fixed.as_ref().map(Pages::paged));
                records(found.places().iter().enumerate().map(|(number, place)| {
                    let page = (place.page(&self.session) + 1).to_string();
                    let is_here = u8::from(here == Some(number)).to_string();
                    record(&[page.as_str(), is_here.as_str(), place.context()])
                }))
            }
            _ => String::new(),
        }
    }

    /// A text the app asks for by its number.
    pub fn text(&mut self, which: i32, id: u64) -> String {
        match which {
            text::SELECTED => match &mut self.fixed {
                Some(pages) => pages.selected(&self.session).unwrap_or_default(),
                None => self.session.selected_text().unwrap_or_default(),
            },
            text::ADDRESS => self.address.clone().unwrap_or_default(),
            text::NOTES_FILE => self.notes_file().unwrap_or_default(),
            text::NOTE => {
                self.session.annotations().get(AnnotationId(id)).map_or(String::new(), |m| m.note.clone())
            }
            text::NOTE_SIZE => match &self.note {
                Some((note, _)) => {
                    let (width, height) = note.size();
                    format!("{} {}", width.ceil(), height.ceil().min(NOTE_MOST))
                }
                None => String::new(),
            },
            text::FOUND => match &self.places {
                Some(found) => record(&[u8::from(found.done()).to_string(), found.summary()]),
                None => String::new(),
            },
            _ => String::new(),
        }
    }

    /// The highlights, notes and bookmarks as a document; `None` if the
    /// book has none.
    fn notes_file(&mut self) -> Option<String> {
        /// Keeps what is exported, for the app to put where the reader says.
        struct Kept(RefCell<String>);
        impl Exporter for Kept {
            fn export(&self, text: &str) -> io::Result<PathBuf> {
                self.0.replace(text.to_owned());
                Ok(PathBuf::new())
            }
        }
        let kept = Kept(RefCell::default());
        let title = self.title();
        self.session.export_notes(&title, &kept).ok().flatten()?;
        Some(kept.0.into_inner())
    }
}

/// The fixed page an entry of the contents leads to, from 0.
fn fixed_page_of(pages: &dyn PageSource, target: &Target) -> usize {
    let named = target.anchor.as_deref().and_then(|key| page_of_key(key, pages.page_count()));
    named
        .unwrap_or_else(|| pages.page_at(&Locator { chapter: target.chapter, position: Position::default() }))
}
