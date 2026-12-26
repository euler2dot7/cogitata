//! Scrolling: the text moves under the reader's hand instead of being
//! turned page by page.
//!
//! Nothing is laid out anew for it. The chapter's own pages lie end to
//! end as one strip - each beginning where the one before is filled to,
//! with the gap between two paragraphs that a page leaves out at its top
//! put back - and the view shows whatever part of the strip is under it.
//! So a line is where it would be in a chapter set in one piece, and a
//! page is still a page: its number, a bookmark on it and the place kept
//! for the next reading mean what they mean when pages are turned.
//!
//! The chapter at the top of the view is the one being read: taps,
//! selections and marks are of it. Where it ends within the view the
//! chapter after it is laid out too and shown below, so that the strip
//! goes on through the whole book.

use cogitata_layout::{layout_chapter, ChapterLayout, Page, Rect};
use cogitata_model::{Chapter, Position};

use super::Session;

/// Between the end of a chapter and the beginning of the next, in lines
/// of text.
const CHAPTER_GAP_LINES: f32 = 3.0;

/// The chapter after the one being read, laid out as that one is.
#[derive(Debug)]
pub(super) struct After {
    pub(super) index: usize,
    pub(super) chapter: Chapter,
    pub(super) layout: ChapterLayout,
}

/// Which line of a page holds a position: the last that begins at or
/// before it.
fn line_of(page: &Page, at: Position) -> usize {
    page.line_starts.iter().rposition(|start| *start <= at).unwrap_or(0)
}

fn top_of(page: &Page, line: usize) -> f32 {
    page.line_tops.get(line).copied().unwrap_or(0.0)
}

impl Session {
    /// Scroll the text (`true`) or turn its pages. The reader stays at
    /// the same line. While scrolling there is one column of text, of a
    /// comfortable width, however wide the view is.
    pub fn set_scrolling(&mut self, on: bool) {
        if on == self.scrolled.is_some() {
            return;
        }
        self.scrolled = on.then_some(0.0);
        self.after = None;
        // The pages are the chapter's own again, as wide as the one column is.
        self.reflow();
        if on {
            self.keep_the_end_in_view();
        }
    }

    pub fn is_scrolling(&self) -> bool {
        self.scrolled.is_some()
    }

    /// How far one step (a tap at the side, a key) moves the text while
    /// it is scrolled: the height of the view less a line, which stays in
    /// sight to read on from.
    pub fn scroll_step(&self) -> f32 {
        let line = self.settings.font_px * self.settings.line_height;
        (self.spread().first.h - line).max(line)
    }

    /// Move the text by pixels: positive towards the end of the book.
    /// It goes on into the chapter after this one, and back into the one
    /// before. `false` if nothing moved: the pages are turned, not
    /// scrolled, or the book begins or ends here.
    pub fn scroll_by(&mut self, dy: f32) -> bool {
        if self.scrolled.is_none() || !dy.is_finite() || dy == 0.0 {
            return false;
        }
        let before = (self.chapter_index, self.page, self.offset());
        self.scroll_distance(dy);
        before != (self.chapter_index, self.page, self.offset())
    }

    /// Move the strip as [`Session::scroll_by`] does, and say how far it
    /// went: less than asked where the book begins or ends. Whoever
    /// keeps pictures of the strip to move them itself needs the true
    /// distance, to know where each picture belongs.
    pub fn scroll_distance(&mut self, dy: f32) -> f32 {
        if self.scrolled.is_none() || !dy.is_finite() || dy == 0.0 {
            return 0.0;
        }
        let went = self.move_strip(dy) + self.keep_the_end_in_view();
        self.tend_what_follows();
        went
    }

    /// The rows of the view through which the strip shows, whole: the
    /// first of them and how many. What is painted above and below them
    /// is margin. `None` where pages are turned.
    pub fn strip_window(&self) -> Option<(u32, u32)> {
        self.scrolled?;
        let area = self.spread().first;
        let top = area.y.max(0.0).ceil();
        let rows = (area.y + area.h).floor() - top;
        (rows >= 1.0).then_some((top as u32, rows as u32))
    }

    /// The reader has put the book aside for now: what is kept at hand
    /// beside the chapter being read - the chapter after it, laid out;
    /// the pictures decoded - is let go, and made again when it is wanted.
    pub fn rest(&mut self) {
        self.after = None;
        self.images.release_bitmaps();
    }

    /// The line at the top is wholly in view: where the reader was taken
    /// to (a page, a place found) begins at the top of the view.
    pub(super) fn settle_at_the_line(&mut self) {
        if let Some(below) = &mut self.scrolled {
            *below = 0.0;
        }
    }

    /// What was looked for and found is shown a third of the way down
    /// the view, with what leads up to it above it - not on the very first
    /// line, where a bar of the app may lie over it. (Turned pages show it
    /// wherever on its page it stands.)
    pub(super) fn show_what_was_found(&mut self) {
        if self.scrolled.is_some() {
            self.scroll_by(-self.spread().first.h / 3.0);
        }
    }

    fn chapter_gap(&self) -> f32 {
        CHAPTER_GAP_LINES * self.settings.font_px * self.settings.line_height
    }

    /// How much of the strip a page takes: what is on it, and the gap to
    /// what follows it.
    fn extent(&self, page: usize) -> f32 {
        let pages = &self.layout.pages;
        let filled = pages.get(page).map_or(0.0, |page| page.height);
        filled + pages.get(page + 1).map_or_else(|| self.chapter_gap(), |next| next.gap_above)
    }

    /// How far the top of the view is below the top of the page that is
    /// at it.
    fn offset(&self) -> f32 {
        let Some(page) = self.layout.pages.get(self.page) else { return 0.0 };
        top_of(page, line_of(page, self.anchor)) + self.scrolled.unwrap_or(0.0)
    }

    /// Put the top of the view so far below the top of the page at it:
    /// the line there is the reader's place from now on.
    fn rest_at(&mut self, offset: f32) {
        let Some(page) = self.layout.pages.get(self.page) else { return };
        let line = page.line_tops.iter().rposition(|top| *top <= offset).unwrap_or(0);
        self.anchor = page.line_starts.get(line).copied().unwrap_or(page.start);
        // (Counted from the line the place is found at again, should two begin alike.)
        self.scrolled = Some(offset - top_of(page, line_of(page, self.anchor)));
    }

    /// Move along the strip, from page to page and chapter to chapter,
    /// as far as the book goes. Returns how far that was.
    fn move_strip(&mut self, dy: f32) -> f32 {
        let mut offset = self.offset() + dy;
        // What of the way the book did not have.
        let mut beyond = 0.0;
        loop {
            let extent = self.extent(self.page);
            if offset < extent {
                break;
            }
            if self.page + 1 < self.layout.pages.len() {
                self.page += 1;
            } else if self.chapter_index + 1 < self.book.chapter_count() {
                self.enter_the_next_chapter();
            } else {
                // The end of the book: its last line may go as far as the top.
                beyond = offset - extent;
                offset = extent;
                break;
            }
            offset -= extent;
        }
        while offset < 0.0 {
            if self.page > 0 {
                self.page -= 1;
            } else if self.chapter_index > 0 {
                self.enter_the_chapter_before();
            } else {
                beyond = offset;
                offset = 0.0;
                break;
            }
            offset += self.extent(self.page);
        }
        self.rest_at(offset);
        dy - beyond
    }

    fn enter_the_next_chapter(&mut self) {
        let next = self.chapter_index + 1;
        match self.after.take() {
            // It is laid out already: it was in view below this one.
            Some(after) if after.index == next => {
                let After { chapter, layout, .. } = *after;
                self.chapter = chapter;
                self.layout = layout;
                self.chapter_index = next;
                self.images.release_bitmaps();
                self.return_links.clear();
                self.page_map.record(next, &self.layout, self.book.toc());
            }
            _ => {
                self.fetch_chapter(next);
                self.layout();
            }
        }
        self.page = 0;
    }

    fn enter_the_chapter_before(&mut self) {
        // The one left is what follows now, and is at hand for that.
        let left = After {
            index: self.chapter_index,
            chapter: std::mem::take(&mut self.chapter),
            layout: std::mem::take(&mut self.layout),
        };
        self.fetch_chapter(left.index - 1);
        self.layout();
        self.after = Some(Box::new(left));
        self.page = self.layout.pages.len().saturating_sub(1);
    }

    /// The pages from the one at the top of the view on, each with where
    /// its top is in the view, down to `limit`; and where the chapter
    /// ends, if it does so above `limit` (the gap after it counted in).
    fn strip(&self, limit: f32) -> (Vec<(usize, f32)>, Option<f32>) {
        let mut y = self.spread().first.y - self.offset();
        let mut pages = Vec::new();
        for page in self.page..self.layout.pages.len() {
            if y >= limit {
                return (pages, None);
            }
            pages.push((page, y));
            y += self.extent(page);
        }
        (pages, (y < limit).then_some(y))
    }

    /// The pages of the chapter being read that are in view, each with
    /// the rectangle of the view its text has.
    pub(super) fn placed_strip(&self) -> Vec<(usize, Rect)> {
        let area = self.spread().first;
        let (pages, _) = self.strip(area.y + area.h);
        let height = |page: usize| self.layout.pages.get(page).map_or(0.0, |page| page.height);
        pages.into_iter().map(|(page, y)| (page, Rect { y, h: height(page), ..area })).collect()
    }

    /// The page of the strip under a height of the view: the one whose
    /// text, or the gap below it, is there.
    pub(super) fn strip_page_at(&self, y: f32) -> Option<(usize, Rect)> {
        let placed = self.placed_strip();
        let under = placed.iter().rposition(|(_, rect)| rect.y <= y)?;
        placed.get(under).copied()
    }

    /// The pages of the chapter after this one that are in view, where
    /// this one ends there: which of its pages, and where each is.
    pub(super) fn placed_after(&self) -> Vec<(usize, Rect)> {
        let area = self.spread().first;
        let bottom = area.y + area.h;
        let (Some(after), (_, Some(mut y))) = (&self.after, self.strip(bottom)) else {
            return Vec::new();
        };
        if after.index != self.chapter_index + 1 {
            return Vec::new();
        }
        let mut placed = Vec::new();
        let pages = &after.layout.pages;
        for (number, page) in pages.iter().enumerate() {
            if y >= bottom {
                break;
            }
            placed.push((number, Rect { y, h: page.height, ..area }));
            y += page.height + pages.get(number + 1).map_or(0.0, |next| next.gap_above);
        }
        placed
    }

    /// At the end of the book the text stops with its last line at the
    /// foot of the view, not with an empty view under it. The end may be
    /// that of the chapter after this one, if that is a short one.
    /// Returns how far the strip was moved back for it.
    fn keep_the_end_in_view(&mut self) -> f32 {
        if self.scrolled.is_none() {
            return 0.0;
        }
        // What of the strip lies below the top of the view, to the end of the book.
        let whole = |layout: &ChapterLayout, from: usize| -> f32 {
            let pages = &layout.pages;
            let gap_after = |page: usize| pages.get(page + 1).map_or(0.0, |next| next.gap_above);
            (from..pages.len()).map(|page| pages[page].height + gap_after(page)).sum()
        };
        let mut rest = whole(&self.layout, self.page) - self.offset();
        let last = self.book.chapter_count().saturating_sub(1);
        if self.chapter_index < last {
            self.tend_what_follows();
            match &self.after {
                Some(after) if after.index == last && after.index == self.chapter_index + 1 => {
                    rest += self.chapter_gap() + whole(&after.layout, 0);
                }
                // More of the book follows than is laid out: its end is not near.
                _ => return 0.0,
            }
        }
        let short = self.spread().first.h - rest;
        if short > 0.0 {
            self.move_strip(-short)
        } else {
            0.0
        }
    }

    /// Have the chapter after this one laid out when its beginning is in
    /// view or about to be, and let it go when it is far.
    pub(super) fn tend_what_follows(&mut self) {
        if self.scrolled.is_none() {
            self.after = None;
            return;
        }
        let next = self.chapter_index + 1;
        let area = self.spread().first;
        // A view's height ahead: it is at hand before it is seen.
        let (_, ends) = self.strip(area.y + 2.0 * area.h);
        if ends.is_none() || next >= self.book.chapter_count() {
            // (Kept while it is no further than that again: a reader moving up and down
            // across the end of a chapter does not have it laid out each time.)
            if self.strip(area.y + 4.0 * area.h).1.is_none() {
                self.after = None;
            }
            return;
        }
        if self.after.as_ref().is_some_and(|after| after.index == next) {
            return;
        }
        let chapter = self.read_chapter(next);
        let config = self.layout_config(None);
        let sizes = self.images.sizes(&*self.book);
        let layout = layout_chapter(&chapter, &config, &*self.fonts, &sizes, &*self.hyphenator);
        self.after = Some(Box::new(After { index: next, chapter, layout }));
    }
}
