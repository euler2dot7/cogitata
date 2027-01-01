//! The fixed pages of a book (a PDF, a scan) in the view.
//!
//! How such pages are arranged, fitted and trimmed, which drawn pages are
//! kept, and how the session follows them is the engine's (`PageView`,
//! `Paged`): the same as in the window. Here is only what a phone adds -
//! the part of the screen the pages have, and what a hand does to them.

use std::io;

use cogitata_annotations::{AnnotationId, HighlightColor};
use cogitata_engine::{Ahead, Finished, Limits, PageView, Paged, Session, Wanted, Zoom};
use cogitata_model::{PageAim, PageSource};
use cogitata_render::{Canvas, Theme};

use crate::view::View;

/// What a phone or tablet gives to drawn pages. The pages in view are
/// kept, the one drawn ahead - after them, or before them when the
/// reader goes back - and the one left behind: a reader who scrolls
/// moves a little each way all the time, and one who turns pages looks
/// back at the page before; drawing a page takes several frames. A page
/// is drawn with at most twelve million pixels (48 MB), half of what a
/// window on a desk spends; the bytes kept are room for two such pages
/// and no less, or the page drawn ahead on a large screen would be let
/// go at the next painting and drawn twice. (Those farthest from use go
/// first, when the pages are made that large.)
const LIMITS: Limits = Limits { page_pixels: 12_000_000.0, kept_bytes: 100 * 1024 * 1024, keep_behind: true };

/// What a tap on the pages was on, in the order a reader would expect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tapped {
    /// Words were selected: they are not any more.
    Selection,
    /// A highlight.
    Mark(AnnotationId),
    /// A link to a page of the book, from 0.
    Page(usize),
    /// A link that leads out of the book.
    Address(String),
    Nothing,
}

/// Pages are made no smaller than this part of a whole page in view:
/// two rows of them are then seen at once, which is enough to look
/// about, and what is on them can still be told apart.
const SMALLEST: f32 = 0.5;

/// A size this near to the fitted one is the fitted one: the reader
/// comes back to it with two fingers without looking for it.
const NEAR_FITTED: f32 = 0.04;

#[derive(Debug)]
pub struct Pages {
    paged: Paged,
    /// The part of the view the pages have: left, top, width, height.
    area: (u32, u32, u32, u32),
    density: f32,
    /// How the reader has the pages fitted: what they return to after
    /// they were made larger or smaller.
    fit: Zoom,
}

impl Pages {
    /// The pages of the session's book, at the place the session is at;
    /// `None` for a book of text.
    pub fn of(session: &Session, view: &View) -> Option<Self> {
        let source = session.book().pages()?;
        let area = view.page_area();
        // First the place, then the margins: they are measured on the
        // page in view.
        let whole = cogitata_engine::Arrangement { trim: false, ..view.arrangement() };
        let mut pages = PageView::new(source, whole, (area.2, area.3), view.density);
        pages.set_limits(LIMITS);
        pages.set_continuous(view.scroll);
        pages.go_to_page(source.page_at(&session.locator()));
        if view.trim {
            let _ = pages.set_trim(true, source);
        }
        let mut paged = Paged::new(pages);
        paged.follow(session);
        Some(Self { paged, area, density: view.density, fit: view.fit() })
    }

    /// The view has another size, or the reader chose another look.
    pub fn set_view(&mut self, session: &Session, view: &View) {
        let Some(source) = session.book().pages() else { return };
        let area = view.page_area();
        let pages = &mut self.paged.view;
        if (area.2, area.3) != (self.area.2, self.area.3) {
            pages.resize(area.2, area.3);
        }
        self.area = area;
        if view.density != self.density {
            self.density = view.density;
            pages.set_scale(view.density);
        }
        let wanted = view.arrangement();
        if wanted.mode != pages.arrangement().mode {
            pages.set_mode(wanted.mode);
        }
        if view.fit() != self.fit {
            self.fit = view.fit();
            pages.set_zoom(self.fit);
        }
        pages.set_continuous(view.scroll);
        if wanted.trim != pages.arrangement().trim {
            let _ = pages.set_trim(wanted.trim, source);
        }
    }

    /// Paint the pages into their part of the view, with what marks
    /// their text; the rest of the view is the theme's paper. `draw`: a
    /// page in view that is not drawn yet is drawn now; without it such
    /// a page is left as paper, to be painted when it has been drawn
    /// beside the reading - the pages are being moved, and are not held
    /// up for it.
    pub fn paint(&mut self, canvas: &mut Canvas<'_>, session: &Session, theme: &Theme, draw: bool) {
        let Some(source) = session.book().pages() else { return };
        let paint = |pages: &mut PageView, canvas: &mut Canvas<'_>| {
            if draw {
                pages.paint(canvas, source, theme);
            } else {
                pages.paint_drawn(canvas, source, theme);
            }
        };
        let (left, top, width, height) = self.area;
        let marks = self.paged.highlights(session.annotations(), source, theme);
        let marks: Vec<_> = marks.into_iter().map(|(_, stretch, colour)| (stretch, colour)).collect();
        if left == 0 && width == canvas.width() {
            // The usual case: the pages have whole rows of the view, and
            // are painted straight into them.
            let (across, down) = (canvas.width(), canvas.height());
            canvas.fill_rect(0, 0, across, top, theme.background);
            let below = top + height;
            canvas.fill_rect(0, below as i32, across, down.saturating_sub(below), theme.background);
            let mut rows = canvas.rows(top, height);
            paint(&mut self.paged.view, &mut rows);
            self.paged.paint_marks(&mut rows, source, theme, &marks);
        } else {
            // The screen keeps something at a side (a camera, on a phone
            // on its side): painted apart, and put in its place.
            canvas.clear(theme.background);
            let mut part = vec![0u32; width as usize * height as usize];
            if let Some(mut inner) = Canvas::new_as(&mut part, width, height, canvas.order()) {
                paint(&mut self.paged.view, &mut inner);
                self.paged.paint_marks(&mut inner, source, theme, &marks);
            }
            canvas.blit(&part, width, left as i32, top as i32);
        }
    }

    /// The pages go to where the session has gone.
    pub fn follow(&mut self, session: &Session) {
        self.paged.follow(session);
    }

    /// On by what the view shows - a page, or most of a screen of a
    /// strip of pages - or back. `false` at an end of the book.
    pub fn step(&mut self, session: &mut Session, forward: bool) -> bool {
        let moved = self.paged.view.step(forward, true);
        self.paged.lead(session);
        moved
    }

    /// Move the pages with the finger, by pixels. Pages shown one whole
    /// page at a time do not move up and down: they are turned.
    pub fn move_by(&mut self, session: &mut Session, x: f32, y: f32) -> bool {
        if !(x.is_finite() && y.is_finite()) {
            return false;
        }
        let moved = self.paged.view.scroll_by(-x, -y);
        self.paged.lead(session);
        moved
    }

    /// Make the pages larger or smaller by a factor, around a point of
    /// the view, which stays under the finger. They are never smaller
    /// than [`SMALLEST`] of a whole page in view, and as fitted when
    /// they come near to that.
    pub fn larger(&mut self, session: &mut Session, factor: f32, x: f32, y: f32) -> bool {
        if !(factor.is_finite() && factor > 0.0 && x.is_finite() && y.is_finite()) {
            return false;
        }
        let (x, y) = (x - self.area.0 as f32, y - self.area.1 as f32);
        let pages = &mut self.paged.view;
        let before = (pages.arrangement().zoom, pages.zoom_factor());
        let held = pages.frame_at(x, y).map(|frame| (frame.page, frame.to_page(x, y)));
        let whole = (self.fit != Zoom::FitPage).then(|| {
            pages.set_zoom(Zoom::FitPage);
            pages.zoom_factor()
        });
        pages.set_zoom(self.fit);
        let fitted = pages.zoom_factor();
        let least = whole.map_or(fitted, |whole| whole.min(fitted)) * SMALLEST;
        let wanted = (before.1 * factor).max(least);
        if (wanted / fitted - 1.0).abs() > NEAR_FITTED {
            pages.zoom_by(wanted / fitted);
        }
        // The point of the page that was under the finger is put there again.
        let frame =
            held.and_then(|(page, at)| Some((pages.visible().into_iter().find(|f| f.page == page)?, at)));
        if let Some((frame, (across, down))) = frame {
            let now = (frame.origin.0 + across * frame.scale, frame.origin.1 + down * frame.scale);
            pages.scroll_by(now.0 - x, now.1 - y);
        }
        let changed = (pages.arrangement().zoom, pages.zoom_factor()) != before;
        self.paged.lead(session);
        changed
    }

    /// The pages as the reader has them fitted, after they were made
    /// larger or smaller. `false` if they were so already.
    pub fn fit(&mut self, session: &mut Session) -> bool {
        if self.paged.view.arrangement().zoom == self.fit {
            return false;
        }
        self.paged.view.set_zoom(self.fit);
        self.paged.lead(session);
        true
    }

    /// Whether the pages are larger or smaller than the reader has them
    /// fitted.
    pub fn enlarged(&self) -> bool {
        self.paged.view.arrangement().zoom != self.fit
    }

    /// Whether the pages lie on a strip that moves under the finger. One
    /// whole page at a time does not, unless the reader has pages
    /// scrolled: it is turned.
    pub fn moves(&self) -> bool {
        !self.paged.view.turns_pages()
    }

    /// How far a tap at a side moves the strip, in pixels: a page where
    /// whole pages lie on it, most of a screen where they are larger.
    /// Nothing where pages are turned, or were made larger or smaller by
    /// the reader (a tap then calls the bars).
    pub fn step_distance(&self) -> f32 {
        if self.enlarged() {
            0.0
        } else {
            self.paged.view.step_distance()
        }
    }

    /// The first and the last page with any part in view, from 0.
    pub fn in_view(&self) -> (usize, usize) {
        self.paged.view.pages_in_view()
    }

    pub fn count(&self) -> usize {
        self.paged.view.page_count()
    }

    /// Look for words on the pages, on from where the reader is or back:
    /// the same words again go to the next place they stand. What to tell
    /// the reader if they are nowhere; `None` if they were found.
    pub fn find(&mut self, session: &mut Session, words: &str, forward: bool) -> Option<String> {
        let said = {
            let source = session.book().pages()?;
            if self.paged.query() == Some(words.trim()) {
                self.paged.search_next(source, forward)
            } else {
                self.paged.search(source, words)
            }
        };
        let found = self.paged.current_hit().is_some();
        self.paged.lead(session);
        (!found).then_some(said)
    }

    /// The pages with their text, for the list of places a search found.
    pub fn paged(&self) -> &Paged {
        &self.paged
    }

    pub fn paged_mut(&mut self) -> &mut Paged {
        &mut self.paged
    }

    /// The search is over. `true` if something was marked for it.
    pub fn end_search(&mut self) -> bool {
        let searching = self.paged.searching();
        self.paged.end_search();
        searching
    }

    // ----- The text on the pages ---------------------------------------------

    /// A point of the view as the pages have it: they have a part of it.
    fn inside(&self, x: f32, y: f32) -> (f32, f32) {
        (x - self.area.0 as f32, y - self.area.1 as f32)
    }

    /// Select the word at a point of the view (a finger held there).
    pub fn select_word(&mut self, session: &Session, x: f32, y: f32) -> bool {
        let (x, y) = self.inside(x, y);
        session.book().pages().is_some_and(|source| self.paged.select_word(source, x, y))
    }

    /// A handle of the selection is taken: it is drawn out anew from its
    /// other end, which stays - its start (`stays` is 1) or its end (2).
    /// Else, and with nothing selected, a selection begins at the point.
    pub fn select_from(&mut self, session: &Session, x: f32, y: f32, stays: i64) {
        let (x, y) = self.inside(x, y);
        let held = matches!(stays, 1 | 2) && self.paged.draw_from(stays == 1);
        if let (false, Some(source)) = (held, session.book().pages()) {
            self.paged.begin_selection(source, x, y);
        }
    }

    /// Draw the selection out to a point. `true` if it is another now.
    pub fn select_to(&mut self, session: &Session, x: f32, y: f32) -> bool {
        let (x, y) = self.inside(x, y);
        session.book().pages().is_some_and(|source| self.paged.extend_selection(source, x, y))
    }

    /// Select nothing. `true` if something was selected.
    pub fn deselect(&mut self) -> bool {
        self.paged.clear_selection()
    }

    pub fn selecting(&self) -> bool {
        self.paged.has_selection()
    }

    /// The selected words.
    pub fn selected(&mut self, session: &Session) -> Option<String> {
        self.paged.selected_text(session.book().pages()?)
    }

    /// Where the selection begins and ends in the view, for handles to
    /// stand there (`field::SELECTION`).
    pub fn selection_ends(&mut self, session: &Session) -> String {
        let ends = session.book().pages().and_then(|source| self.paged.selection_ends(source));
        let Some(ends) = ends else { return String::new() };
        let (left, top) = (self.area.0 as f32, self.area.1 as f32);
        let point = |end: Option<(f32, f32)>| match end {
            Some((x, y)) => format!("{} {}", (x + left).round(), (y + top).round()),
            None => "-1 -1".to_owned(),
        };
        format!("{} {}", point(ends[0]), point(ends[1]))
    }

    /// Highlight what is selected; the first highlight made is told.
    pub fn highlight(
        &mut self,
        session: &mut Session,
        colour: HighlightColor,
    ) -> io::Result<Option<AnnotationId>> {
        self.paged.highlight_selection(session, colour)
    }

    /// What a tap at a point of the view is on.
    pub fn tapped(&mut self, session: &Session, x: f32, y: f32) -> Tapped {
        let (x, y) = self.inside(x, y);
        let Some(source) = session.book().pages() else { return Tapped::Nothing };
        if self.paged.clear_selection() {
            return Tapped::Selection;
        }
        // A highlight before a link, as in a book of text: words that
        // are both could else never be unmarked where they stand.
        if let Some(mark) = self.paged.highlight_at(session.annotations(), source, x, y) {
            return Tapped::Mark(mark);
        }
        match self.paged.link_at(source, x, y) {
            Some(PageAim::Page(page)) => Tapped::Page(page),
            Some(PageAim::Url(address)) => Tapped::Address(address),
            None => Tapped::Nothing,
        }
    }

    /// Let go of the drawn pages: the book is put aside for now.
    pub fn rest(&mut self) {
        self.paged.view.forget_drawn();
    }

    /// Whether it is still being found out how the pages are trimmed.
    pub fn measuring(&self) -> bool {
        self.paged.view.measuring()
    }

    /// The page to be drawn next beside the reading: one in view that
    /// is not drawn, or the one that will be wanted next.
    pub fn wanted(&self, theme: &Theme) -> Option<Wanted> {
        self.paged.view.wanted(theme)
    }

    /// Whether a page that is being drawn is in view as it is drawn.
    pub fn shows(&self, wanted: &Wanted) -> bool {
        self.paged.view.shows(wanted)
    }

    /// Take a page drawn beside the reading. `true` if it is in view.
    pub fn keep(&mut self, page: Finished) -> bool {
        self.paged.view.keep(page)
    }

    /// Use a quiet moment: settle how the pages are trimmed, or draw the
    /// page that will be wanted next.
    pub fn work_ahead(&mut self, source: &dyn PageSource, theme: &Theme) -> Ahead {
        self.paged.work_ahead(source, theme)
    }
}
