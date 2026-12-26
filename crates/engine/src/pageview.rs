//! The view of a book of fixed pages (a PDF shown as printed).
//!
//! The pages lie one under another - or in pairs, side by side - on a
//! strip that is scrolled, and the view decides how large they are: as
//! large as fits whole, as wide as the window, or at a zoom the reader
//! chose. With trimming on, what is fitted is not the sheet but what is
//! printed on it: the empty margins on all four sides are left out, so
//! that the text itself fills the window. The reader adds no margins of
//! its own.
//!
//! Only the geometry lives here, and a small store of drawn pages. What
//! a page looks like is the book's business ([`PageSource`]); the
//! colours follow the reader's theme (a night mode, or paper tinted).

use std::rc::Rc;

use crate::PageMode;
use cogitata_locale::{say, Text};
use cogitata_model::PageSource;
use cogitata_render::{empty_margins, Canvas, Color, PixelOrder, Theme};

/// How large the pages are shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zoom {
    /// A whole page (or pair) in view; moving goes page by page.
    FitPage,
    /// As wide as the window.
    FitWidth,
    /// A fixed size: 1.0 is the size the page has on paper.
    Custom(f32),
}

impl Zoom {
    /// The name the mode is saved and given on the command line by.
    pub fn name(self) -> String {
        match self {
            Zoom::FitPage => "fit-page".into(),
            Zoom::FitWidth => "fit-width".into(),
            Zoom::Custom(zoom) => format!("{:.0}", zoom * 100.0),
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "fit-page" | "page" => Some(Zoom::FitPage),
            "fit-width" | "width" => Some(Zoom::FitWidth),
            percent => {
                let percent: f32 = percent.trim_end_matches('%').parse().ok()?;
                (MIN_ZOOM * 100.0..=MAX_ZOOM * 100.0)
                    .contains(&percent)
                    .then_some(Zoom::Custom(percent / 100.0))
            }
        }
    }
}

/// How the pages are arranged and sized: what the reader chooses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrangement {
    pub zoom: Zoom,
    pub mode: PageMode,
    /// Leave out the pages' empty margins.
    pub trim: bool,
    /// In pairs, the first page stands alone (a book's cover), so that
    /// left and right pages are as in print.
    pub cover: bool,
}

/// How the pages are trimmed, to be kept from one reading of a book to
/// the next: finding it out means drawing pages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trimming {
    /// The page around which the margins were measured.
    pub at: usize,
    pub margins: Margins,
}

/// The shares of a page that are left out - left, top, right, bottom -
/// for pages on the left and on the right of a book (even and odd
/// counted from 0).
pub type Margins = [[f32; 4]; 2];

const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 6.0;
/// A page is never drawn with more pixels than this (a memory guard).
const MAX_PAGE_PIXELS: f32 = 24_000_000.0;
/// No side of a page is drawn longer than this many pixels: the
/// backends draw none longer than 16384, and a page asked for longer
/// would not be drawn at all.
const MAX_PAGE_SIDE: f32 = 16_000.0;
/// How many pages that could not be drawn are remembered as such.
const FAILED_KEPT: usize = 64;
/// Space between the two pages of a pair, and between rows, in logical
/// pixels: enough to tell pages apart, no more. Trimmed pages have lost
/// their own margins and get a gutter instead.
const PAIR_GAP: f32 = 2.0;
const ROW_GAP: f32 = 6.0;
const TRIMMED_GAP: f32 = 18.0;
/// What a step (a wheel notch, an arrow key) scrolls, in logical pixels.
const STEP: f32 = 48.0;
/// Drawn pages kept besides those in view: the rows just before and
/// just after them (turning back a page, or on, takes no drawing), and
/// at most this many bytes of them.
const CACHE_BYTES: usize = 48 * 1024 * 1024;
/// Looking for the pages' margins: how many left and how many right
/// pages are looked at, and how wide they are drawn for it.
const MARGIN_SAMPLES: usize = 3;
const MARGIN_SAMPLE_WIDTH: u32 = 220;
/// Margins measured before are good this many pages from where that was:
/// other parts of a book may be printed otherwise.
const MARGINS_REACH: usize = 60;
/// The margin kept around trimmed pages, as a share of the page.
const KEPT_MARGIN: f32 = 0.012;

/// What a view may spend on drawn pages. A window on a desk and a phone
/// have different amounts of memory to give.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// A page is never drawn with more pixels than this.
    pub page_pixels: f32,
    /// At most this many bytes of drawn pages are kept; those in view
    /// always are.
    pub kept_bytes: usize,
    /// The pages of the row the reader has left behind are kept too, so
    /// that turning round takes no drawing. (Those of the row they are
    /// going towards always are: they are what is drawn ahead.)
    pub keep_behind: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self { page_pixels: MAX_PAGE_PIXELS, kept_bytes: CACHE_BYTES, keep_behind: true }
    }
}

/// One row of the strip: a page, or a pair.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Row {
    first: usize,
    count: usize,
    /// Where the row begins on the strip, and how much of the strip it
    /// takes (with the space after it).
    top: f32,
    height: f32,
    /// Where its pages are drawn: left edge, top, and pixels per point.
    x: f32,
    y: f32,
    scale: f32,
    width: f32,
    /// Height of its tallest page, in pixels.
    page_height: f32,
}

/// Where a page is on the screen: of its shown part the corner and
/// size in pixels, and how to get from the page's points to pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Pixels per point.
    pub scale: f32,
    /// The screen position of the page's own top-left corner (which a
    /// trimmed page keeps out of sight).
    pub origin: (f32, f32),
}

impl Frame {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    /// A point of the screen in the page's points.
    pub fn to_page(self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.origin.0) / self.scale, (y - self.origin.1) / self.scale)
    }

    /// A rectangle of the page (x, y, width, height in points) on the
    /// screen, clipped to the page's shown part.
    pub fn to_screen(self, rect: [f32; 4]) -> Option<(i32, i32, u32, u32)> {
        let left = (self.origin.0 + rect[0] * self.scale).max(self.x);
        let top = (self.origin.1 + rect[1] * self.scale).max(self.y);
        let right = (self.origin.0 + (rect[0] + rect[2]) * self.scale).min(self.x + self.width);
        let bottom = (self.origin.1 + (rect[1] + rect[3]) * self.scale).min(self.y + self.height);
        (right > left && bottom > top).then(|| {
            (
                left.round() as i32,
                top.round() as i32,
                (right - left).ceil() as u32,
                (bottom - top).ceil() as u32,
            )
        })
    }
}

/// A page drawn for the screen.
struct Drawn {
    page: usize,
    width: u32,
    height: u32,
    /// The colours it was drawn in.
    colours: (u32, u32),
    pixels: Rc<Vec<u32>>,
    /// When it was last shown (a counter of paints).
    used: u64,
}

/// A page that is to be drawn for the view, with all that drawing it
/// takes. It can be handed to whoever draws pages beside the reading -
/// another thread, with the book open a second time - so that moving the
/// pages never waits for one to be drawn; the page comes back as
/// [`Finished`] ([`PageView::keep`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wanted {
    pub page: usize,
    pub width: u32,
    pub height: u32,
    theme: Theme,
    order: PixelOrder,
    /// The margins the page is trimmed by, where it is still to be seen
    /// that they cut off nothing printed on it.
    margins: Option<[f32; 4]>,
}

/// A page drawn as it was [`Wanted`], or the word that it cannot be.
pub struct Finished {
    wanted: Wanted,
    pixels: Option<Vec<u32>>,
    /// Its margins would cut off something printed on it.
    cut: bool,
}

impl std::fmt::Debug for Finished {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Finished")
            .field("wanted", &self.wanted)
            .field("drawn", &self.pixels.is_some())
            .finish_non_exhaustive()
    }
}

impl Wanted {
    /// Draw the page. This is what takes time, and it needs nothing of
    /// the view: only the book.
    pub fn draw(self, source: &dyn PageSource) -> Finished {
        let (width, height) = (self.width, self.height);
        // Not drawn, or not at the size asked for (which would be shown
        // askew): left as paper, and remembered so.
        let drawn = source.draw_page(self.page, width, height);
        let Some(rgb) = drawn.filter(|rgb| rgb.len() == width as usize * height as usize * 3) else {
            return Finished { wanted: self, pixels: None, cut: false };
        };
        let cut = self.margins.is_some_and(|margins| cuts(&rgb, width as usize, &margins));
        let (theme, order) = (self.theme, self.order);
        let themed = |pixel: &[u8; 3]| {
            let [r, g, b] = theme.printed(*pixel);
            order.of(Color(r, g, b))
        };
        let pixels = rgb.as_chunks::<3>().0.iter().map(themed).collect();
        Finished { wanted: self, pixels: Some(pixels), cut }
    }

    /// The colours it is drawn in, as they are kept with a drawn page.
    fn colours(&self) -> (u32, u32) {
        (self.order.of(self.theme.background), self.order.of(self.theme.text))
    }

    fn size(&self) -> (usize, u32, u32) {
        (self.page, self.width, self.height)
    }
}

pub struct PageView {
    /// Page sizes in points.
    sizes: Vec<(f32, f32)>,
    arrangement: Arrangement,
    /// The pages lie on one strip that is scrolled, also where they are
    /// shown a whole page at a time: they are not turned.
    continuous: bool,
    /// The reader last moved towards the beginning of the book: the
    /// page wanted next is the one before those in view.
    back: bool,
    limits: Limits,
    /// Display scale: physical pixels per logical pixel.
    scale: f32,
    view: (f32, f32),
    /// The margins as measured for trimming, and the page in view then.
    margins: Margins,
    measured_at: usize,
    /// With margins that were measured in an earlier reading: the pages
    /// around here that have not been looked at yet. Each is, as it is
    /// drawn to be shown; if one of those with something printed where it
    /// is trimmed (`cut`) comes into view, the margins are measured anew.
    unchecked: Vec<usize>,
    cut: Vec<usize>,
    /// The emptiest each kind of page was found to be so far, and the
    /// pages still to look at. Looking at a page means drawing it, so
    /// only the page in view is looked at before it is shown; the rest
    /// are looked at in quiet moments ([`PageView::measure_more`]).
    found: Margins,
    to_measure: Vec<usize>,
    /// Margins decided after the pages were shown, and the page that
    /// was in view then. They are taken up once another page is in
    /// view: the page being read does not jump under the reader's eyes.
    pending: Option<(Margins, usize)>,
    rows: Vec<Row>,
    /// The strip's whole height and greatest width.
    extent: (f32, f32),
    /// How far the view is scrolled.
    top: f32,
    left: f32,
    drawn: Vec<Drawn>,
    /// The order of the pixels of the canvas the pages were last painted
    /// on: the drawn pages are kept in it, to be copied there as they are.
    order: PixelOrder,
    /// Pages that could not be drawn, with the size they were asked at:
    /// they are not asked for again.
    failed: Vec<(usize, u32, u32)>,
    paints: u64,
}

impl std::fmt::Debug for PageView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageView")
            .field("pages", &self.sizes.len())
            .field("arrangement", &self.arrangement)
            .field("top", &self.top)
            .finish_non_exhaustive()
    }
}

impl PageView {
    pub fn new(source: &dyn PageSource, arrangement: Arrangement, view: (u32, u32), scale: f32) -> Self {
        let sizes = (0..source.page_count())
            .map(|page| source.page_size(page).unwrap_or((612.0, 792.0)))
            .map(|(width, height)| (width.max(1.0), height.max(1.0)))
            .collect();
        let mut pages = Self {
            sizes,
            arrangement,
            continuous: false,
            back: false,
            limits: Limits::default(),
            scale,
            view: (view.0 as f32, view.1 as f32),
            margins: [[0.0; 4]; 2],
            measured_at: 0,
            unchecked: Vec::new(),
            cut: Vec::new(),
            found: [[1.0; 4]; 2],
            to_measure: Vec::new(),
            pending: None,
            rows: Vec::new(),
            extent: (0.0, 0.0),
            top: 0.0,
            left: 0.0,
            drawn: Vec::new(),
            order: PixelOrder::Rgb,
            failed: Vec::new(),
            paints: 0,
        };
        pages.lay_out();
        pages
    }

    // ----- Layout ----------------------------------------------------------

    /// Pixels per point at a zoom of 1: paper size on a 96 dpi screen,
    /// times the display's scale.
    fn unit(&self) -> f32 {
        self.scale * 96.0 / 72.0
    }

    fn pairs(&self) -> bool {
        match self.arrangement.mode {
            PageMode::One => false,
            PageMode::Two => self.sizes.len() > 1,
            // Side by side when the window is wider than it is tall.
            PageMode::Auto => self.sizes.len() > 1 && self.view.0 > self.view.1 * 1.15,
        }
    }

    pub fn pages_per_row(&self) -> usize {
        if self.pairs() {
            2
        } else {
            1
        }
    }

    /// The part of a page that is shown: left, top, width and height in
    /// points - all of it, or what is inside its margins.
    fn shown(&self, page: usize) -> [f32; 4] {
        let (width, height) = self.sizes[page];
        if !self.arrangement.trim {
            return [0.0, 0.0, width, height];
        }
        let [left, top, right, bottom] = self.margins[page % 2];
        [left * width, top * height, (1.0 - left - right) * width, (1.0 - top - bottom) * height]
    }

    fn gaps(&self) -> (f32, f32) {
        let trimmed = self.arrangement.trim && self.margins != [[0.0; 4]; 2];
        let pair = if trimmed { TRIMMED_GAP } else { PAIR_GAP };
        let row = if trimmed { TRIMMED_GAP } else { ROW_GAP };
        ((pair * self.scale).round(), (row * self.scale).round())
    }

    /// Work out where every page is, keeping in view what was in view.
    fn lay_out(&mut self) {
        let held = self.held();
        let per_row = self.pages_per_row();
        let (view_width, view_height) = self.view;
        let (pair_gap, row_gap) = self.gaps();
        let zoom = self.arrangement.zoom;
        self.rows.clear();
        let (mut top, mut widest) = (0.0f32, 0.0f32);
        let mut first = 0;
        while first < self.sizes.len() {
            // A cover stands alone at the head of the pairs.
            let count = if per_row == 2 && self.arrangement.cover && first == 0 { 1 } else { per_row };
            let count = count.min(self.sizes.len() - first);
            let parts: Vec<[f32; 4]> = (first..first + count).map(|page| self.shown(page)).collect();
            let points: f32 = parts.iter().map(|part| part[2]).sum();
            let tallest = parts.iter().map(|part| part[3]).fold(0.0, f32::max);
            let gaps = pair_gap * (count - 1) as f32;
            let room = (view_width - gaps).max(1.0);
            let scale = match zoom {
                Zoom::FitPage => (room / points).min(view_height / tallest),
                Zoom::FitWidth => room / points,
                Zoom::Custom(zoom) => zoom * self.unit(),
            };
            // No page of the row larger than memory allows, or longer
            // on a side than can be drawn: a strip many times as long as
            // it is wide is then shown narrower than it was asked for.
            let sizes = &self.sizes[first..first + count];
            let area = sizes.iter().map(|(width, height)| width * height).fold(1.0, f32::max);
            let side = sizes.iter().map(|(width, height)| width.max(*height)).fold(1.0, f32::max);
            let most = self.limits.page_pixels.max(1.0);
            let scale = scale.min((most / area).sqrt()).min(MAX_PAGE_SIDE / side).max(0.01);
            let width = points * scale + gaps;
            let page_height = tallest * scale;
            let x = if width < view_width { ((view_width - width) / 2.0).round() } else { 0.0 };
            let row = match self.turns_pages() {
                // Each row has the view to itself, its pages centred.
                true => Row {
                    first,
                    count,
                    top,
                    height: view_height,
                    x,
                    y: top + ((view_height - page_height) / 2.0).round(),
                    scale,
                    width,
                    page_height,
                },
                false => Row {
                    first,
                    count,
                    top,
                    height: page_height.round() + row_gap,
                    x,
                    y: top,
                    scale,
                    width,
                    page_height,
                },
            };
            top += row.height;
            widest = widest.max(width);
            self.rows.push(row);
            first += count;
        }
        // No gap after the last row.
        if !self.turns_pages() && !self.rows.is_empty() {
            top -= row_gap;
        }
        self.extent = (top, widest);
        self.hold(held);
    }

    /// The row at a height of the strip.
    fn row_at(&self, y: f32) -> usize {
        let after = self.rows.partition_point(|row| row.top + row.height <= y);
        after.min(self.rows.len().saturating_sub(1))
    }

    fn row_of(&self, page: usize) -> Option<Row> {
        let index = self.rows.partition_point(|row| row.first + row.count <= page);
        self.rows.get(index).copied()
    }

    /// What is at the top of the view: a page, and how far into its row
    /// the view has scrolled (as a share of the row).
    fn held(&self) -> (usize, f32) {
        match self.rows.get(self.row_at(self.top)) {
            Some(row) => (row.first, ((self.top - row.top) / row.height.max(1.0)).clamp(0.0, 1.0)),
            None => (0, 0.0),
        }
    }

    fn hold(&mut self, (page, share): (usize, f32)) {
        if let Some(row) = self.row_of(page) {
            // Page by page, a row is shown whole.
            let share = if self.turns_pages() { 0.0 } else { share };
            self.top = row.top + share * row.height;
        }
        self.clamp();
    }

    fn clamp(&mut self) {
        self.top = self.top.clamp(0.0, (self.extent.0 - self.view.1).max(0.0)).round();
        self.left = self.left.clamp(0.0, (self.extent.1 - self.view.0).max(0.0)).round();
        if self.turns_pages() {
            // Never between two pages.
            self.top = self.rows.get(self.row_at(self.top + self.view.1 / 2.0)).map_or(0.0, |row| row.top);
        }
    }

    /// Where the pages of a row are on the screen.
    fn frames(&self, row: &Row) -> Vec<Frame> {
        let (pair_gap, _) = self.gaps();
        let mut x = row.x - self.left;
        let mut frames = Vec::with_capacity(row.count);
        for page in row.first..row.first + row.count {
            let [left, top, width, height] = self.shown(page);
            let (width, height) =
                ((width * row.scale).round().max(1.0), (height * row.scale).round().max(1.0));
            // Pages of unequal height are centred on their row.
            let y = row.y - self.top + ((row.page_height - height) / 2.0).round();
            let origin = (x - (left * row.scale).round(), y - (top * row.scale).round());
            frames.push(Frame { page, x, y, width, height, scale: row.scale, origin });
            x += width + pair_gap;
        }
        frames
    }

    /// The pages with any part in view, and where they are.
    pub fn visible(&self) -> Vec<Frame> {
        let (first, last) = (self.row_at(self.top), self.row_at(self.top + self.view.1 - 1.0));
        let rows = self.rows.get(first..=last).unwrap_or(&[]);
        let seen = |frame: &Frame| frame.x < self.view.0 && frame.x + frame.width > 0.0;
        rows.iter().flat_map(|row| self.frames(row)).filter(seen).collect()
    }

    /// The page under a point of the screen.
    pub fn frame_at(&self, x: f32, y: f32) -> Option<Frame> {
        self.visible().into_iter().find(|frame| frame.contains(x, y))
    }

    // ----- Settings --------------------------------------------------------

    pub fn resize(&mut self, width: u32, height: u32) {
        self.view = (width.max(1) as f32, height.max(1) as f32);
        self.lay_out();
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.lay_out();
    }

    pub fn set_mode(&mut self, mode: PageMode) {
        self.arrangement.mode = mode;
        self.lay_out();
    }

    pub fn arrangement(&self) -> Arrangement {
        self.arrangement
    }

    /// Whether the pages are turned - one row of them has the view to
    /// itself, and a step shows the next - or lie on a strip that moves.
    /// They are turned where a whole page is fitted into the view,
    /// unless they are to be scrolled all the same
    /// ([`PageView::set_continuous`]).
    pub fn turns_pages(&self) -> bool {
        self.arrangement.zoom == Zoom::FitPage && !self.continuous
    }

    /// Lay the pages on one strip that is scrolled, one after another,
    /// also where each is shown whole (`true`); or turn those (`false`,
    /// as at first). The page in view stays in view.
    pub fn set_continuous(&mut self, continuous: bool) {
        if continuous != self.continuous {
            // The page being read, not the one whose foot is still at the top of the view.
            let reading = self.current_page();
            self.continuous = continuous;
            self.lay_out();
            if self.turns_pages() {
                self.go_to_page(reading);
            }
        }
    }

    /// How far a large step (a page key, a tap at the side) moves a
    /// strip of pages, in pixels. Whole pages go on by one of them, so
    /// that they stay where they were in the view; pages larger than the
    /// view by most of the view, a little of what was read staying in
    /// sight. Nothing where pages are turned.
    pub fn step_distance(&self) -> f32 {
        if self.turns_pages() {
            0.0
        } else if self.arrangement.zoom == Zoom::FitPage {
            self.rows.get(self.row_at(self.top + self.view.1 / 3.0)).map_or(self.view.1, |row| row.height)
        } else {
            self.view.1 * 0.9
        }
    }

    /// Let go of every drawn page: the reader has put the book aside,
    /// and the memory is wanted elsewhere. They are drawn again when
    /// they are painted again.
    pub fn forget_drawn(&mut self) {
        self.drawn.clear();
        self.failed.clear();
    }

    /// Spend no more than this on drawn pages, from now on.
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
        self.lay_out();
    }

    pub fn set_zoom(&mut self, zoom: Zoom) {
        self.arrangement.zoom = zoom;
        self.lay_out();
    }

    /// Switch between fitting the page and fitting the width; the
    /// name of what is fitted now, for the status line.
    pub fn next_fit(&mut self) -> Text {
        self.set_zoom(if self.arrangement.zoom == Zoom::FitPage { Zoom::FitWidth } else { Zoom::FitPage });
        match (self.arrangement.zoom, self.arrangement.trim) {
            (Zoom::FitPage, false) => say::FITTED_PAGE,
            (Zoom::FitPage, true) => say::FITTED_PAGE_TRIMMED,
            (_, false) => say::FITTED_WIDTH,
            (_, true) => say::FITTED_WIDTH_TRIMMED,
        }
    }

    /// Leave the pages' margins out, or show them again. With `on`
    /// the margins are measured on the pages around here.
    pub fn set_trim(&mut self, on: bool, source: &dyn PageSource) -> Text {
        self.arrangement.trim = on;
        if on {
            self.measure_margins(source);
        }
        self.lay_out();
        match (on, self.margins == [[0.0; 4]; 2]) {
            (false, _) => say::MARGINS_SHOWN,
            (true, true) => say::MARGINS_NONE,
            (true, false) => say::MARGINS_ARE_TRIMMED,
        }
    }

    /// Trim the pages as they were trimmed before, without drawing any
    /// to find out - or, where that does not hold here, as
    /// [`PageView::set_trim`] does.
    pub fn trim_as_before(&mut self, known: Trimming, source: &dyn PageSource) {
        let from = self.current_page();
        if !known.is_sound() || known.at.abs_diff(from) > MARGINS_REACH {
            self.set_trim(true, source);
            return;
        }
        self.arrangement.trim = true;
        (self.margins, self.measured_at) = (known.margins, known.at);
        self.pending = None;
        self.to_measure.clear();
        let reach = MARGIN_SAMPLES * 2;
        self.unchecked = (from.saturating_sub(reach)..(from + reach).min(self.sizes.len())).collect();
        self.lay_out();
    }

    /// How the pages are trimmed, once that is settled; `None` while
    /// pages are still to be measured, and if there is nothing to keep.
    pub fn trimming(&self) -> Option<Trimming> {
        let margins = self.pending.map_or(self.margins, |(margins, _)| margins);
        let known = Trimming { at: self.measured_at, margins };
        (self.arrangement.trim && !self.measuring() && known.is_sound()).then_some(known)
    }

    /// In pairs, let the first page stand alone or not.
    pub fn set_cover(&mut self, cover: bool) -> Text {
        self.arrangement.cover = cover;
        self.lay_out();
        if cover {
            say::PAIRS_AS_IN_A_BOOK
        } else {
            say::PAIRS_FROM_FIRST
        }
    }

    /// The size pages are shown at, 1.0 being their size on paper.
    pub fn zoom_factor(&self) -> f32 {
        self.rows.get(self.row_at(self.top)).map_or(1.0, |row| row.scale / self.unit())
    }

    /// Make the pages larger or smaller by a factor, from whatever size
    /// they are shown at now.
    pub fn zoom_by(&mut self, factor: f32) {
        // In steps of a whole per cent, so that stepping back and forth
        // returns to the same sizes.
        let zoom = ((self.zoom_factor() * factor * 100.0).round() / 100.0).clamp(MIN_ZOOM, MAX_ZOOM);
        self.set_zoom(Zoom::Custom(zoom));
    }

    /// Find how much of the pages around here is empty at each side.
    /// Left and right pages are measured apart (their margins mirror
    /// each other), a few of each, and all pages of a kind are then
    /// trimmed alike: the text stays put from page to page.
    ///
    /// Only the page in view is measured now; the others wait for
    /// [`PageView::measure_more`], so that a book opens without first
    /// drawing half a dozen pages nobody is looking at.
    fn measure_margins(&mut self, source: &dyn PageSource) {
        self.plan_measuring();
        if let Some(page) = self.to_measure.pop() {
            self.measure_page(source, page);
        }
        self.settle_margins();
    }

    /// Begin to measure anew, on the pages around here.
    fn plan_measuring(&mut self) {
        let from = self.current_page();
        self.found = [[1.0; 4]; 2];
        self.pending = None;
        self.measured_at = from;
        self.to_measure = (from..self.sizes.len()).take(MARGIN_SAMPLES * 2).rev().collect();
        self.unchecked.clear();
        self.cut.clear();
    }

    /// Measure one more of the pages that trimming is decided on.
    /// Returns whether the pages are to be trimmed otherwise. That is
    /// done when another page comes into view ([`PageView::paint`]);
    /// the place in the book is kept.
    pub fn measure_more(&mut self, source: &dyn PageSource) -> bool {
        if !self.arrangement.trim {
            self.to_measure.clear();
            self.pending = None;
            self.unchecked.clear();
            self.cut.clear();
        }
        let Some(page) = self.to_measure.pop() else { return false };
        self.measure_page(source, page);
        let shown = self.pending.map_or(self.margins, |(margins, _)| margins);
        let margins = self.settled(self.found);
        let changed = margins != shown;
        if changed {
            let at = self.pending.map_or_else(|| self.current_page(), |(_, at)| at);
            self.pending = Some((margins, at));
        }
        changed
    }

    /// Take up margins decided in the meantime, once the page they were
    /// decided on is no longer the one in view.
    fn take_up_margins(&mut self) {
        if let Some((margins, at)) = self.pending {
            if self.current_page() != at {
                self.pending = None;
                self.margins = margins;
                self.lay_out();
            }
        }
    }

    /// With margins of an earlier reading: before anything is shown, see
    /// that nothing printed on the pages in view is cut off by them. The
    /// pages are drawn for it as they are then shown, so it takes no
    /// drawing of its own unless the margins do not hold.
    fn check_margins(&mut self, source: &dyn PageSource, theme: &Theme, draw: bool) {
        if !self.arrangement.trim || (self.unchecked.is_empty() && self.cut.is_empty()) {
            return;
        }
        let frames = self.visible();
        // (A page that is drawn elsewhere is looked at as it comes back.)
        for frame in frames.iter().filter(|_| draw) {
            let wanted = self.want(frame.page, self.drawn_size(frame), theme);
            self.drawn(source, wanted);
        }
        if frames.iter().any(|frame| self.cut.contains(&frame.page)) {
            self.plan_measuring();
            for frame in &frames {
                self.measure_page(source, frame.page);
            }
            self.to_measure.retain(|&page| frames.iter().all(|frame| frame.page != page));
            self.settle_margins();
            self.lay_out();
        }
    }

    /// Whether some pages are still to be measured for trimming.
    pub fn measuring(&self) -> bool {
        !self.to_measure.is_empty()
    }

    fn measure_page(&mut self, source: &dyn PageSource, page: usize) {
        let (width, height) = self.sizes[page];
        let sample =
            (MARGIN_SAMPLE_WIDTH, (MARGIN_SAMPLE_WIDTH as f32 * height / width).round().max(1.0) as u32);
        let Some(pixels) = source.draw_page(page, sample.0, sample.1) else { return };
        if let Some(empty) = empty_margins(&pixels, sample.0 as usize) {
            let kind = &mut self.found[page % 2];
            *kind = std::array::from_fn(|side| kind[side].min(empty[side]));
        }
    }

    /// The margins to trim, from what was found so far.
    fn settle_margins(&mut self) {
        self.margins = self.settled(self.found);
    }

    fn settled(&self, margins: [[f32; 4]; 2]) -> [[f32; 4]; 2] {
        // A kind of page with nothing found on it borrows the other's
        // (mirrored); with nothing found at all there is nothing to trim.
        let found = |kind: &[f32; 4]| kind[0] < 1.0;
        let mirrored = |kind: [f32; 4]| [kind[2], kind[1], kind[0], kind[3]];
        let margins = match (found(&margins[0]), found(&margins[1])) {
            (true, true) => margins,
            (true, false) => [margins[0], mirrored(margins[0])],
            (false, true) => [mirrored(margins[1]), margins[1]],
            (false, false) => return [[0.0; 4]; 2],
        };
        // Keep a sliver, so that text does not touch the edge.
        margins.map(|kind| kind.map(|share| (share - KEPT_MARGIN).max(0.0)))
    }

    // ----- Moving ----------------------------------------------------------

    /// Scroll by pixels; `false` if the view did not move.
    pub fn scroll_by(&mut self, dx: f32, dy: f32) -> bool {
        let before = (self.top, self.left);
        self.left += dx;
        // Page by page, there is no half-way between pages.
        if !self.turns_pages() {
            self.top += dy;
        }
        self.clamp();
        self.heading(before.0);
        (self.top, self.left) != before
    }

    /// A small step (`whole` false: an arrow key, a wheel notch) or a
    /// large one (a page key), forward or back.
    pub fn step(&mut self, forward: bool, whole: bool) -> bool {
        let before = self.top;
        let direction = if forward { 1.0 } else { -1.0 };
        // Whole pages go on by a page, turned or on a strip: the next one begins at the top.
        if self.turns_pages() || (self.arrangement.zoom == Zoom::FitPage && whole) {
            let row = self.row_at(self.top) as i64 + direction as i64;
            if let Some(row) = usize::try_from(row).ok().and_then(|row| self.rows.get(row)) {
                self.top = row.top;
            }
        } else {
            // A page key keeps a little of what was read in view.
            let distance = if whole { self.view.1 * 0.9 } else { STEP * self.scale };
            self.top += direction * distance;
        }
        self.clamp();
        self.heading(before);
        self.top != before
    }

    /// The strip was moved from where its top was: which way the
    /// reader is going.
    fn heading(&mut self, before: f32) {
        if self.top != before {
            self.back = self.top < before;
        }
    }

    pub fn go_to_page(&mut self, page: usize) {
        self.hold((page.min(self.sizes.len().saturating_sub(1)), 0.0));
        // From a place gone to, a book is read onwards.
        self.back = false;
    }

    pub fn go_to_end(&mut self) {
        self.top = f32::MAX;
        self.clamp();
    }

    /// Bring a place on a page (a height in points) into view, if it
    /// is not: a third of the way down the window.
    pub fn show_spot(&mut self, page: usize, y: f32) {
        let Some(row) = self.row_of(page) else { return };
        if self.arrangement.zoom == Zoom::FitPage {
            self.top = row.top;
        } else {
            let spot = row.y + (y - self.shown(page)[1]) * row.scale;
            if spot < self.top + STEP * self.scale || spot > self.top + self.view.1 - 2.0 * STEP * self.scale
            {
                self.top = spot - self.view.1 / 3.0;
            }
        }
        self.clamp();
    }

    /// The page being read: the one a third of the way down the view.
    pub fn current_page(&self) -> usize {
        self.rows.get(self.row_at(self.top + self.view.1 / 3.0)).map_or(0, |row| row.first)
    }

    /// The first and last page with any part in view.
    pub fn pages_in_view(&self) -> (usize, usize) {
        let (first, last) = (self.row_at(self.top), self.row_at(self.top + self.view.1 - 1.0));
        match (self.rows.get(first), self.rows.get(last)) {
            (Some(first), Some(last)) => (first.first, last.first + last.count - 1),
            _ => (0, 0),
        }
    }

    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }

    // ----- Painting --------------------------------------------------------

    /// The size a page is drawn at for a frame: all of it, though only
    /// the frame's part may be shown.
    fn drawn_size(&self, frame: &Frame) -> (u32, u32) {
        let (width, height) = self.sizes[frame.page];
        ((width * frame.scale).round().max(1.0) as u32, (height * frame.scale).round().max(1.0) as u32)
    }

    pub fn paint(&mut self, canvas: &mut Canvas<'_>, source: &dyn PageSource, theme: &Theme) {
        self.paint_pages(canvas, source, theme, true);
    }

    /// Paint as [`PageView::paint`] does, but draw no page for it: one
    /// in view that is not drawn yet is left as paper, to be painted
    /// when it has been drawn elsewhere ([`PageView::wanted`]). So a
    /// strip that is being moved is never held up by a page. `false`
    /// if a page was left out so.
    pub fn paint_drawn(&mut self, canvas: &mut Canvas<'_>, source: &dyn PageSource, theme: &Theme) -> bool {
        self.paint_pages(canvas, source, theme, false)
    }

    fn paint_pages(
        &mut self,
        canvas: &mut Canvas<'_>,
        source: &dyn PageSource,
        theme: &Theme,
        draw: bool,
    ) -> bool {
        self.take_up_margins();
        self.paints += 1;
        self.order = canvas.order();
        self.check_margins(source, theme, draw);
        let frames = self.visible();
        self.paint_around(canvas, &frames, theme);
        let mut whole = true;
        for frame in frames {
            let size = self.drawn_size(&frame);
            let (x, y, width, height) =
                (frame.x as i32, frame.y as i32, frame.width as u32, frame.height as u32);
            let wanted = self.want(frame.page, size, theme);
            let pixels = if draw { self.drawn(source, wanted) } else { self.kept(&wanted) };
            match pixels {
                Some(pixels) => {
                    let part =
                        ((frame.x - frame.origin.0) as u32, (frame.y - frame.origin.1) as u32, width, height);
                    canvas.blit_part(&pixels, size.0, part, x, y);
                }
                // A page that is not drawn, or cannot be, is left as paper.
                None => {
                    canvas.fill_rect(x, y, width, height, paper(theme));
                    whole &= self.failed.contains(&wanted.size());
                }
            }
        }
        self.forget_old();
        whole
    }

    /// Paint the background where no page is. Pages one under another
    /// cover most of the view, and a view is millions of pixels: painting
    /// all of it first and the pages over it would write every pixel
    /// twice, for every picture of a strip that is being moved. Pages
    /// side by side are few to a view; there all of it is painted.
    fn paint_around(&self, canvas: &mut Canvas<'_>, frames: &[Frame], theme: &Theme) {
        let (width, height) = (canvas.width(), canvas.height() as i32);
        let rows = |frame: &Frame| (frame.y as i32, frame.y as i32 + frame.height as i32);
        let stacked = frames.windows(2).all(|pair| rows(&pair[0]).1 <= rows(&pair[1]).0);
        if frames.is_empty() || !stacked {
            canvas.clear(theme.background);
            return;
        }
        let paper = theme.background;
        let band = |canvas: &mut Canvas<'_>, from: i32, to: i32| {
            canvas.fill_rect(0, from, width, (to - from).max(0) as u32, paper);
        };
        let mut done = 0;
        for frame in frames {
            let (top, bottom) = rows(frame);
            let (top, bottom) = (top.clamp(done, height), bottom.clamp(done, height));
            band(canvas, done, top);
            let (left, right) = (frame.x as i32, frame.x as i32 + frame.width as i32);
            let tall = (bottom - top).max(0) as u32;
            canvas.fill_rect(0, top, left.max(0) as u32, tall, paper);
            canvas.fill_rect(right, top, (width as i32 - right).max(0) as u32, tall, paper);
            // (The last pixels of the page's own edges too: a page drawn a pixel smaller than
            // its place, by rounding, would leave there what the picture before had.)
            canvas.fill_rect(right - 2, top, 2, tall, paper);
            canvas.fill_rect(left, bottom - 2, (right - left).max(0) as u32, 2, paper);
            done = bottom;
        }
        band(canvas, done, height);
    }

    /// Draw one page that will be wanted next and is not drawn yet - a
    /// page of the row after those in view, or of the row before them
    /// if the reader is going back - so that turning or moving to it
    /// takes no time. `false`: there was nothing to do.
    pub fn draw_ahead(&mut self, source: &dyn PageSource, theme: &Theme) -> bool {
        match self.ahead(theme) {
            Some(wanted) => {
                self.keep(wanted.draw(source));
                true
            }
            None => false,
        }
    }

    /// The page to draw next, for whoever draws pages beside the
    /// reading: one in view that is not drawn yet - first the one the
    /// reader is going towards, which stays in view longest - or else,
    /// once the trimming is settled (a page drawn ahead before that
    /// might have to be drawn again), the one that will be wanted next.
    /// `None`: all are drawn.
    pub fn wanted(&self, theme: &Theme) -> Option<Wanted> {
        let mut in_view = self.visible();
        if !self.back {
            in_view.reverse();
        }
        let missing = in_view.iter().find_map(|frame| self.missing(frame, theme));
        missing.or_else(|| if self.measuring() { None } else { self.ahead(theme) })
    }

    /// Whether a page is in view now, at the size it is wanted at: it
    /// is not one drawn ahead.
    pub fn shows(&self, wanted: &Wanted) -> bool {
        let shown = |frame: &Frame| {
            (frame.page, self.drawn_size(frame)) == (wanted.page, (wanted.width, wanted.height))
        };
        self.visible().iter().any(shown)
    }

    /// Take a page that was drawn. Returns whether it is in view, and
    /// so worth painting.
    pub fn keep(&mut self, finished: Finished) -> bool {
        let Finished { wanted, pixels, cut } = finished;
        let Some(pixels) = pixels else {
            if !self.failed.contains(&wanted.size()) {
                if self.failed.len() >= FAILED_KEPT {
                    self.failed.remove(0);
                }
                self.failed.push(wanted.size());
            }
            return false;
        };
        // (Looked at for its margins only if those it was drawn with still hold.)
        let held = wanted.margins.is_none_or(|margins| margins == self.margins[wanted.page % 2]);
        if let Some(at) =
            self.unchecked.iter().position(|&unchecked| unchecked == wanted.page).filter(|_| held)
        {
            self.unchecked.swap_remove(at);
            if cut && self.arrangement.trim {
                self.cut.push(wanted.page);
            }
        }
        if self.kept(&wanted).is_none() {
            let Wanted { page, width, height, .. } = wanted;
            let (colours, pixels, used) = (wanted.colours(), Rc::new(pixels), self.paints);
            self.drawn.push(Drawn { page, width, height, colours, pixels, used });
        }
        self.shows(&wanted)
    }

    /// A page of the row the reader is going towards that is not drawn
    /// yet.
    fn ahead(&self, theme: &Theme) -> Option<Wanted> {
        let (first, last) = (self.row_at(self.top), self.row_at(self.top + self.view.1 - 1.0));
        let wanted = if self.back { first.checked_sub(1) } else { Some(last + 1) };
        let next = wanted.and_then(|row| self.rows.get(row))?;
        self.frames(next).iter().find_map(|frame| self.missing(frame, theme))
    }

    /// The page of a frame, if it is not drawn as the frame shows it.
    /// (One that could not be drawn is not tried in every quiet moment
    /// for ever.)
    fn missing(&self, frame: &Frame, theme: &Theme) -> Option<Wanted> {
        let wanted = self.want(frame.page, self.drawn_size(frame), theme);
        let drawn = |drawn: &Drawn| (drawn.page, drawn.width, drawn.height, drawn.colours);
        let there = self
            .drawn
            .iter()
            .any(|kept| drawn(kept) == (wanted.page, wanted.width, wanted.height, wanted.colours()));
        (!there && !self.failed.contains(&wanted.size())).then_some(wanted)
    }

    /// A page at a size, in the theme's colours, as it is asked of
    /// whoever draws it.
    fn want(&self, page: usize, (width, height): (u32, u32), theme: &Theme) -> Wanted {
        let unchecked = self.arrangement.trim && self.unchecked.contains(&page);
        let margins = unchecked.then(|| self.margins[page % 2]);
        Wanted { page, width, height, theme: *theme, order: self.order, margins }
    }

    /// A page from the store, as shown now.
    fn kept(&mut self, wanted: &Wanted) -> Option<Rc<Vec<u32>>> {
        let (paints, colours) = (self.paints, wanted.colours());
        let kept = self.drawn.iter_mut().find(|drawn| {
            (drawn.page, drawn.width, drawn.height, drawn.colours)
                == (wanted.page, wanted.width, wanted.height, colours)
        })?;
        kept.used = paints;
        Some(Rc::clone(&kept.pixels))
    }

    /// A page from the store, or drawn now.
    fn drawn(&mut self, source: &dyn PageSource, wanted: Wanted) -> Option<Rc<Vec<u32>>> {
        if let Some(kept) = self.kept(&wanted) {
            return Some(kept);
        }
        if self.failed.contains(&wanted.size()) {
            return None;
        }
        self.keep(wanted.draw(source));
        self.kept(&wanted)
    }

    /// Drop the pages shown longest ago, down to what memory is given.
    fn forget_old(&mut self) {
        // The pages of the rows in view; of the row the reader is going towards, which is what
        // is drawn ahead; and of the row left behind, if there is memory for that.
        let (first, last) = (self.row_at(self.top), self.row_at(self.top + self.view.1 - 1.0));
        let near = |row: usize| self.rows.get(row).map(|row| row.first..row.first + row.count);
        let (before, after) = (self.back || self.limits.keep_behind, !self.back || self.limits.keep_behind);
        let from = near(if before { first.saturating_sub(1) } else { first }).map_or(0, |pages| pages.start);
        let to =
            near(if after { last + 1 } else { last }).or_else(|| near(last)).map_or(0, |pages| pages.end);
        let paints = self.paints;
        // What is in view stays, whatever its size; what is far goes, and
        // so does a page drawn before at another size or in other
        // colours than it is shown in now.
        let shown: Vec<usize> = self.drawn.iter().filter(|d| d.used == paints).map(|d| d.page).collect();
        self.drawn.retain(|drawn| {
            drawn.used == paints || ((from..to).contains(&drawn.page) && !shown.contains(&drawn.page))
        });
        let bytes = |drawn: &[Drawn]| drawn.iter().map(|d| d.pixels.len() * 4).sum::<usize>();
        while bytes(&self.drawn) > self.limits.kept_bytes {
            let oldest =
                self.drawn.iter().enumerate().filter(|(_, d)| d.used != paints).min_by_key(|(_, d)| d.used);
            match oldest {
                Some((index, _)) => drop(self.drawn.swap_remove(index)),
                None => break,
            }
        }
    }
}

impl Trimming {
    /// Whether these are margins that can have been measured, and leave
    /// out something of either kind of page. (They come from a file that
    /// anything can be written in; and a page printed to its edges says
    /// little about the rest of a book, so that is not kept.)
    fn is_sound(&self) -> bool {
        self.margins.iter().all(|&[left, top, right, bottom]| {
            let shares = [left, top, right, bottom];
            shares.iter().all(|share| (0.0..1.0).contains(share))
                && shares != [0.0; 4]
                && left + right < 0.95
                && top + bottom < 0.95
        })
    }
}

/// Whether trimming a drawn page by these margins would cut off
/// something printed on it. The page is looked at as pages are when they
/// are measured: at about the same small size.
fn cuts(rgb: &[u8], width: usize, margins: &[f32; 4]) -> bool {
    let (small, across) = reduced(rgb, width, (width / MARGIN_SAMPLE_WIDTH as usize).max(1));
    empty_margins(&small, across)
        .is_some_and(|empty| empty.iter().zip(margins).any(|(empty, trimmed)| empty < trimmed))
}

/// A drawn page (RGB) made `by` times smaller, and its width then: the
/// mean of each block of pixels. What is left over at the right and at
/// the bottom, less than a block, is not looked at.
fn reduced(rgb: &[u8], width: usize, by: usize) -> (Vec<u8>, usize) {
    let across = width / by;
    let mut small = Vec::with_capacity(rgb.len() / (by * by));
    let mut sums = vec![0u32; across * 3];
    for block in rgb.chunks_exact(width * 3 * by) {
        sums.fill(0);
        for row in block.chunks_exact(width * 3) {
            for (sum, pixels) in sums.as_chunks_mut::<3>().0.iter_mut().zip(row.chunks_exact(by * 3)) {
                for pixel in pixels.as_chunks::<3>().0 {
                    (0..3).for_each(|c| sum[c] += u32::from(pixel[c]));
                }
            }
        }
        small.extend(sums.iter().map(|sum| (sum / (by * by) as u32) as u8));
    }
    (small, across)
}

/// The colour of an empty page in a theme.
fn paper(theme: &Theme) -> Color {
    let [r, g, b] = theme.printed([255, 255, 255]);
    Color(r, g, b)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use cogitata_model::Locator;

    use super::*;

    /// Pages of 600 x 800 points, white with a black block in the
    /// middle half of their width and height; counts what it is asked
    /// to draw.
    struct Book {
        pages: usize,
        draws: Cell<usize>,
    }

    impl PageSource for Book {
        fn page_count(&self) -> usize {
            self.pages
        }
        fn page_size(&self, _: usize) -> Option<(f32, f32)> {
            Some((600.0, 800.0))
        }
        fn draw_page(&self, _: usize, width: u32, height: u32) -> Option<Vec<u8>> {
            self.draws.set(self.draws.get() + 1);
            let (width, height) = (width as usize, height as usize);
            let mut pixels = vec![255u8; width * height * 3];
            for row in height / 4..height * 3 / 4 {
                for column in width / 4..width * 3 / 4 {
                    pixels[(row * width + column) * 3..][..3].fill(0);
                }
            }
            Some(pixels)
        }
        fn locator(&self, page: usize) -> Locator {
            Locator::chapter_start(page)
        }
        fn page_at(&self, locator: &Locator) -> usize {
            locator.chapter
        }
    }

    fn view(zoom: Zoom, mode: PageMode, size: (u32, u32)) -> (Book, PageView) {
        let book = Book { pages: 10, draws: Cell::new(0) };
        let arrangement = Arrangement { zoom, mode, trim: false, cover: false };
        let pages = PageView::new(&book, arrangement, size, 1.0);
        (book, pages)
    }

    #[test]
    fn fitting_modes_size_the_pages() {
        // A whole page in a view of 600 x 400: half size, centred.
        let (_, mut pages) = view(Zoom::FitPage, PageMode::One, (600, 400));
        assert_eq!((pages.rows[0].scale, pages.rows[0].x, pages.rows[0].height), (0.5, 150.0, 400.0));
        assert!((pages.zoom_factor() - 0.375).abs() < 1e-3, "half of 96/72");
        // As wide as the view.
        assert_eq!(pages.next_fit(), say::FITTED_WIDTH);
        assert_eq!((pages.rows[0].scale, pages.rows[0].x, pages.rows[0].height), (1.0, 0.0, 806.0));
        assert_eq!((pages.next_fit(), pages.arrangement().zoom), (say::FITTED_PAGE, Zoom::FitPage));
        // A chosen zoom: 100% is 96 pixels to the inch.
        pages.set_zoom(Zoom::Custom(1.5));
        assert_eq!((pages.rows[0].scale, pages.zoom_factor()), (2.0, 1.5));
        pages.zoom_by(2.0);
        assert_eq!(pages.arrangement().zoom, Zoom::Custom(3.0));
    }

    #[test]
    fn trimming_fits_the_text_not_the_sheet() {
        // The print is the middle half of each page, both ways.
        let (book, mut pages) = view(Zoom::FitPage, PageMode::One, (600, 400));
        assert_eq!(pages.set_trim(true, &book), say::MARGINS_ARE_TRIMMED);
        let frame = pages.visible()[0];
        // Nearly twice the size: the block (and a sliver of margin)
        // fills the height of the view.
        assert!((0.93..1.0).contains(&frame.scale), "{frame:?}");
        assert!(
            frame.height > 390.0 && frame.origin.1 < -180.0 && frame.origin.0 < frame.x - 130.0,
            "{frame:?}"
        );
        // Points of the page and of the screen answer each other.
        let (x, y) = frame.to_page(frame.x, frame.y);
        assert!((x - 143.0).abs() < 4.0 && (y - 190.0).abs() < 4.0, "{x} {y}");
        assert!(frame.to_screen([0.0, 0.0, 100.0, 100.0]).is_none(), "the margin is out of sight");
        assert!(frame.to_screen([300.0, 400.0, 10.0, 10.0]).is_some());
        // Width fitted: the text as wide as the window.
        pages.next_fit();
        let frame = pages.visible()[0];
        assert!((1.9..2.0).contains(&frame.scale) && frame.x == 0.0 && frame.width == 600.0, "{frame:?}");
        // In pairs the two blocks of text come together, a gutter between.
        pages.set_mode(PageMode::Two);
        let frames = pages.visible();
        assert_eq!(frames[1].x - (frames[0].x + frames[0].width), 18.0);
        assert_eq!(pages.set_trim(false, &book), say::MARGINS_SHOWN);
        assert_eq!(pages.visible()[0].origin, (pages.visible()[0].x, pages.visible()[0].y));
        // Nothing printed: nothing to trim.
        assert_eq!(empty_margins(&[255; 8 * 4 * 3], 8), None);
    }

    /// Pages whose print is narrower on every other page.
    struct Uneven;

    impl PageSource for Uneven {
        fn page_count(&self) -> usize {
            10
        }
        fn page_size(&self, _: usize) -> Option<(f32, f32)> {
            Some((600.0, 800.0))
        }
        fn draw_page(&self, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
            let (width, height) = (width as usize, height as usize);
            let inset = if page == 2 { 8 } else { 4 };
            let mut pixels = vec![255u8; width * height * 3];
            for row in height / 4..height * 3 / 4 {
                for column in width / inset..width - width / inset {
                    pixels[(row * width + column) * 3..][..3].fill(0);
                }
            }
            Some(pixels)
        }
        fn locator(&self, page: usize) -> Locator {
            Locator::chapter_start(page)
        }
        fn page_at(&self, locator: &Locator) -> usize {
            locator.chapter
        }
    }

    /// The view of a book opened with the margins of an earlier reading.
    fn opened_again(source: &dyn PageSource, page: usize, mode: PageMode, known: Trimming) -> PageView {
        let arrangement = Arrangement { zoom: Zoom::FitPage, mode, trim: false, cover: false };
        let mut pages = PageView::new(source, arrangement, (600, 400), 1.0);
        pages.go_to_page(page);
        pages.trim_as_before(known, source);
        pages
    }

    fn paint(pages: &mut PageView, source: &dyn PageSource) -> Vec<u32> {
        let mut pixels = vec![0u32; 600 * 400];
        pages.paint(&mut Canvas::new(&mut pixels, 600, 400).unwrap(), source, &Theme::LIGHT);
        pixels
    }

    #[test]
    fn margins_known_from_an_earlier_reading_take_no_drawing() {
        let (book, mut pages) = view(Zoom::FitPage, PageMode::One, (600, 400));
        assert_eq!(pages.trimming(), None, "not trimmed");
        pages.set_trim(true, &book);
        assert_eq!(pages.trimming(), None, "not settled yet");
        let first = paint(&mut pages, &book);
        while pages.measuring() {
            pages.measure_more(&book);
        }
        let known = pages.trimming().unwrap();
        assert_eq!((known.at, book.draws.get()), (0, 1 + MARGIN_SAMPLES * 2));
        // Opened again: the page is drawn once, to be shown, and looks
        // the same; nothing is left to measure, and as much is known.
        book.draws.set(0);
        let mut again = opened_again(&book, 0, PageMode::One, known);
        assert_eq!(book.draws.get(), 0);
        assert!(paint(&mut again, &book) == first);
        assert_eq!((book.draws.get(), again.measuring(), again.trimming()), (1, false, Some(known)));
        assert!(again.draw_ahead(&book, &Theme::LIGHT) && again.step(true, true));
        paint(&mut again, &book);
        assert_eq!(book.draws.get(), 2);
        // What cannot be, says nothing of one kind of page, or is of
        // another part of the book: measured as if nothing were known.
        let with = |change: &dyn Fn(&mut Trimming)| {
            let mut other = known;
            change(&mut other);
            other
        };
        for odd in [
            with(&|known| known.margins[1][2] = f32::NAN),
            with(&|known| known.margins[0][0] = f32::INFINITY),
            with(&|known| known.margins[0][3] = -0.1),
            with(&|known| (known.margins[0][0], known.margins[0][2]) = (0.5, 0.5)),
            with(&|known| known.margins[1] = [0.0; 4]),
            with(&|known| known.at = 500),
        ] {
            book.draws.set(0);
            let mut again = opened_again(&book, 0, PageMode::One, odd);
            assert_eq!((book.draws.get(), again.measuring()), (1, true));
            assert!(paint(&mut again, &book) == first);
        }
    }

    #[test]
    fn known_margins_that_would_cut_off_print_are_not_used() {
        // The print of page 3 is wider than that of the others.
        let known = {
            let mut pages =
                opened_again(&Uneven, 3, PageMode::One, Trimming { at: 0, margins: [[0.0; 4]; 2] });
            while pages.measuring() {
                pages.measure_more(&Uneven);
            }
            pages.trimming().unwrap()
        };
        let (tight, before, other) = (known.margins, 1, 2);
        // The page in view, one page or a pair: measured before it is shown.
        for mode in [PageMode::One, PageMode::Two] {
            let mut pages = opened_again(&Uneven, other, mode, known);
            paint(&mut pages, &Uneven);
            assert!(pages.measuring() && pages.margins != tight);
        }
        // A page drawn ahead: the one being read stays as it is, and
        // the next is measured as it comes into view.
        let mut pages = opened_again(&Uneven, before, PageMode::One, known);
        paint(&mut pages, &Uneven);
        assert_eq!(pages.margins, tight);
        while pages.draw_ahead(&Uneven, &Theme::LIGHT) {}
        assert_eq!(pages.margins, tight);
        pages.go_to_page(other);
        paint(&mut pages, &Uneven);
        assert!(pages.margins != tight && pages.measuring());
        // Turning back to it from the page after: the same.
        let mut pages = opened_again(&Uneven, 3, PageMode::One, known);
        paint(&mut pages, &Uneven);
        assert_eq!(pages.margins, tight);
        pages.step(false, true);
        paint(&mut pages, &Uneven);
        assert!(pages.margins != tight);
    }

    #[test]
    fn a_drawn_page_is_made_smaller_by_the_mean() {
        // Four by two pixels and one left over: black and white halves.
        let row = [0, 0, 0, 100, 100, 100, 255, 255, 255, 255, 255, 255, 9, 9, 9];
        let (small, across) = reduced(&row.repeat(3), 5, 2);
        assert_eq!((small, across), (vec![50, 50, 50, 255, 255, 255], 2));
    }

    #[test]
    fn only_the_page_in_view_is_measured_before_it_is_shown() {
        let (book, mut pages) = view(Zoom::FitPage, PageMode::One, (600, 400));
        pages.set_trim(true, &book);
        assert_eq!(book.draws.get(), 1, "one page drawn to open the book");
        assert!(pages.measuring());
        // The rest, one at a time, in quiet moments: the same pages, so
        // the same margins, and nothing to show again.
        let mut more = 0;
        while pages.measuring() {
            assert!(!pages.measure_more(&book));
            more += 1;
        }
        assert_eq!(more, MARGIN_SAMPLES * 2 - 1);
        assert!(!pages.measure_more(&book), "nothing left");

        // A page with wider print found later: the trim gives way to it,
        // and the reader stays where they were.
        // Fitted to the width, so that wider print shows as a smaller scale.
        let arrangement =
            Arrangement { zoom: Zoom::FitWidth, mode: PageMode::One, trim: false, cover: false };
        let mut pages = PageView::new(&Uneven, arrangement, (600, 400), 1.0);
        pages.go_to_page(0);
        pages.set_trim(true, &Uneven);
        let narrow = pages.visible()[0].scale;
        assert!(!pages.measure_more(&Uneven), "page 1: as page 0");
        assert!(pages.measure_more(&Uneven), "page 2 is wider");
        // Not while page 0 is in view: it does not jump.
        let mut pixels = vec![0u32; 600 * 400];
        let mut canvas = Canvas::new(&mut pixels, 600, 400).unwrap();
        pages.paint(&mut canvas, &Uneven, &Theme::LIGHT);
        assert_eq!(pages.visible()[0].scale, narrow);
        // Another page comes with the new margins: the next left page
        // is trimmed less.
        pages.go_to_page(2);
        pages.paint(&mut canvas, &Uneven, &Theme::LIGHT);
        assert!(pages.visible()[0].scale < narrow);
        assert_eq!(pages.current_page(), 2);
        // Trimming switched off: nothing more is measured.
        pages.set_trim(false, &Uneven);
        assert!(!pages.measure_more(&Uneven) && !pages.measuring());
    }

    #[test]
    fn whole_pages_lie_one_after_another_on_a_strip_when_they_are_scrolled() {
        // Pages of 600 x 800 points whole in a view of 600 x 1000: turned at first.
        let (_, mut pages) = view(Zoom::FitPage, PageMode::One, (600, 1000));
        assert!(pages.turns_pages());
        assert_eq!(pages.step_distance(), 0.0);
        assert!(!pages.scroll_by(0.0, 100.0), "a page that is turned is not moved");
        assert!(pages.step(true, true));
        assert_eq!((pages.current_page(), pages.pages_in_view()), (1, (1, 1)));

        // Scrolled: as large as before, one under another, and the page in view stays in view.
        pages.set_continuous(true);
        assert!(!pages.turns_pages());
        let frames = pages.visible();
        assert_eq!((frames[0].page, frames[0].y, frames[0].width, frames[0].height), (1, 0.0, 600.0, 800.0));
        assert_eq!(frames[1].page, 2, "the next page begins below it, in the same view");
        let step = pages.step_distance();
        assert!(step > 800.0 && step < 820.0, "a page and the gap after it: {step}");
        // It moves by pixels, and stays where it is put.
        assert!(pages.scroll_by(0.0, 300.0));
        assert_eq!(pages.visible()[0].y, -300.0);
        assert_eq!(pages.pages_in_view(), (1, 2));
        // A large step: the next page begins at the top; a small one moves it a little.
        assert!(pages.step(true, true));
        assert_eq!((pages.visible()[0].page, pages.visible()[0].y), (2, 0.0));
        assert!(pages.step(false, false));
        assert_eq!(pages.visible()[0].page, 1, "the foot of the page before is in view again");
        // To the last page, and no further: its foot is at the foot of the view.
        pages.go_to_end();
        let last = *pages.visible().last().unwrap();
        assert_eq!((last.page, last.y + last.height), (pages.page_count() - 1, 1000.0));
        assert!(!pages.step(true, true) && !pages.scroll_by(0.0, 50.0));
        // Turned again: the page that was being read has the view to itself.
        let reading = pages.current_page();
        pages.set_continuous(false);
        assert!(pages.turns_pages());
        assert_eq!((pages.current_page(), pages.visible().len()), (reading, 1));
        // Pages as wide as the view were a strip already, and step by most of a view.
        pages.set_zoom(Zoom::FitWidth);
        assert!(!pages.turns_pages());
        assert_eq!(pages.step_distance(), 900.0);
    }

    #[test]
    fn the_page_drawn_ahead_is_the_one_the_reader_is_going_towards() {
        // A strip of whole pages, with memory for the page ahead only (as on a phone).
        let (book, mut pages) = view(Zoom::FitPage, PageMode::One, (600, 1000));
        pages.set_limits(Limits { keep_behind: false, ..Limits::default() });
        pages.set_continuous(true);
        pages.go_to_page(4);
        let theme = Theme::LIGHT;
        let mut pixels = vec![0u32; 600 * 1000];
        let mut paint = |pages: &mut PageView, book: &Book| {
            pages.paint(&mut Canvas::new(&mut pixels, 600, 1000).unwrap(), book, &theme);
        };
        let kept = |pages: &PageView| {
            let mut kept: Vec<usize> = pages.drawn.iter().map(|drawn| drawn.page).collect();
            kept.sort_unstable();
            kept
        };
        // Onwards: pages 4 and 5 are in view, and 6 is drawn in a quiet moment - once.
        paint(&mut pages, &book);
        assert!(pages.draw_ahead(&book, &theme) && !pages.draw_ahead(&book, &theme));
        assert_eq!(kept(&pages), [4, 5, 6]);
        // The reader goes back a little: now the page before is the one wanted, and it stays
        // when the page is painted again, while the one left behind is let go.
        assert!(pages.scroll_by(0.0, -300.0));
        paint(&mut pages, &book);
        assert!(pages.draw_ahead(&book, &theme) && !pages.draw_ahead(&book, &theme));
        paint(&mut pages, &book);
        assert_eq!(kept(&pages), [2, 3, 4], "3 and 4 in view, 2 ahead of a reader going back");
        // Moving there takes no drawing.
        let draws = book.draws.get();
        assert!(pages.scroll_by(0.0, -700.0));
        paint(&mut pages, &book);
        assert_eq!(book.draws.get(), draws);
        // Onwards again, and after a place is gone to: the page after is the one drawn.
        assert!(pages.scroll_by(0.0, 10.0));
        paint(&mut pages, &book);
        assert_eq!(kept(&pages), [2, 3, 4], "a sliver of 4 is in view again");
        assert!(pages.draw_ahead(&book, &theme));
        assert_eq!(kept(&pages), [2, 3, 4, 5]);
        assert!(pages.scroll_by(0.0, -10.0));
        pages.go_to_page(7);
        paint(&mut pages, &book);
        assert!(pages.draw_ahead(&book, &theme));
        assert_eq!(kept(&pages), [7, 8, 9]);
        // At the first page there is nothing before it to draw.
        pages.go_to_page(1);
        assert!(pages.scroll_by(0.0, -5000.0));
        paint(&mut pages, &book);
        assert!(!pages.draw_ahead(&book, &theme));
    }

    #[test]
    fn a_page_drawn_elsewhere_is_painted_as_one_drawn_here() {
        let theme = Theme::SEPIA;
        let strip = || {
            let (book, mut pages) = view(Zoom::FitWidth, PageMode::One, (600, 1000));
            pages.set_continuous(true);
            assert!(pages.scroll_by(0.0, 500.0));
            (book, pages)
        };
        let shot = |pages: &mut PageView, book: &Book, draw: bool| {
            let mut pixels = vec![0u32; 600 * 1000];
            let mut canvas = Canvas::new(&mut pixels, 600, 1000).unwrap();
            let whole = if draw {
                pages.paint(&mut canvas, book, &theme);
                true
            } else {
                pages.paint_drawn(&mut canvas, book, &theme)
            };
            (pixels, whole)
        };
        // Drawn as it is painted: pages 0 and 1 are in view.
        let (book, mut here) = strip();
        let (as_drawn_here, _) = shot(&mut here, &book, true);
        assert_eq!(book.draws.get(), 2);
        // Painted without drawing: paper where the pages are, and no page was drawn for it.
        let (book, mut pages) = strip();
        let (empty, whole) = shot(&mut pages, &book, false);
        assert!(!whole && empty.iter().all(|&pixel| pixel == empty[0]) && book.draws.get() == 0);
        // What is wanted is what is in view - first the page the reader is going towards -
        // and a page that comes back is in view, so worth painting.
        let first = pages.wanted(&theme).unwrap();
        assert_eq!((first.page, first.width, first.height), (1, 600, 800));
        assert!(pages.shows(&first) && pages.keep(first.draw(&book)));
        let (half, whole) = shot(&mut pages, &book, false);
        assert!(!whole && half != empty && half != as_drawn_here);
        let second = pages.wanted(&theme).unwrap();
        assert_eq!(second.page, 0);
        assert!(pages.keep(second.draw(&book)));
        // With both it is the picture of pages drawn here, and nothing was drawn twice.
        let (both, whole) = shot(&mut pages, &book, false);
        assert!(whole && both == as_drawn_here);
        assert_eq!(book.draws.get(), 2);
        // Then the page ahead is wanted: it is not in view, and kept for when it is.
        let ahead = pages.wanted(&theme).unwrap();
        assert_eq!(ahead.page, 2);
        assert!(!pages.shows(&ahead) && !pages.keep(ahead.draw(&book)));
        assert_eq!(pages.wanted(&theme), None, "all that is wanted is drawn");
        assert!(pages.scroll_by(0.0, 900.0));
        let (_, whole) = shot(&mut pages, &book, false);
        assert!(whole && book.draws.get() == 3, "pages 1 and 2: moving there took no drawing");
        // Turning round: the page before those in view was kept, so nothing is wanted.
        assert!(pages.scroll_by(0.0, -100.0));
        assert_eq!(pages.wanted(&theme), None);
    }

    #[test]
    fn a_page_that_comes_back_late_or_twice_or_not_at_all_does_no_harm() {
        let theme = Theme::LIGHT;
        let (book, mut pages) = view(Zoom::FitWidth, PageMode::One, (600, 1000));
        pages.set_continuous(true);
        let mut pixels = vec![0u32; 600 * 1000];
        let mut paint = |pages: &mut PageView, book: &dyn PageSource| {
            pages.paint_drawn(&mut Canvas::new(&mut pixels, 600, 1000).unwrap(), book, &theme)
        };
        assert!(!paint(&mut pages, &book));
        // The same page twice: kept once.
        let wanted = pages.wanted(&theme).unwrap();
        assert!(pages.keep(wanted.draw(&book)) && pages.keep(wanted.draw(&book)));
        assert_eq!(pages.drawn.len(), 1);
        // The reader is far away when a page comes back: it is let go at the next painting.
        let late = pages.wanted(&theme).unwrap();
        pages.go_to_page(8);
        assert!(!pages.keep(late.draw(&book)));
        paint(&mut pages, &book);
        assert!(pages.drawn.is_empty(), "nothing of pages 0 and 1 is kept at page 8");
        // A page that cannot be drawn is not asked for again, and the view counts as whole
        // without it: there is nothing to wait for.
        struct Blank;
        impl PageSource for Blank {
            fn page_count(&self) -> usize {
                10
            }
            fn page_size(&self, _: usize) -> Option<(f32, f32)> {
                Some((600.0, 800.0))
            }
            fn draw_page(&self, _: usize, _: u32, _: u32) -> Option<Vec<u8>> {
                None
            }
            fn locator(&self, page: usize) -> Locator {
                Locator::chapter_start(page)
            }
            fn page_at(&self, locator: &Locator) -> usize {
                locator.chapter
            }
        }
        let mut asked = Vec::new();
        while let Some(wanted) = pages.wanted(&theme) {
            asked.push(wanted.page);
            assert!(!pages.keep(wanted.draw(&Blank)));
            assert!(asked.len() < 10, "asked for ever: {asked:?}");
        }
        assert_eq!(asked, [9, 8], "the two in view; after the book's last page there is none");
        assert!(paint(&mut pages, &Blank));
    }

    #[test]
    fn pages_are_kept_in_the_order_of_the_pixels_they_are_painted_in() {
        // A page with ink on it, on a canvas of each order: the same picture, each in its order.
        struct Inked;
        impl PageSource for Inked {
            fn page_count(&self) -> usize {
                3
            }
            fn page_size(&self, _: usize) -> Option<(f32, f32)> {
                Some((60.0, 80.0))
            }
            fn draw_page(&self, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
                let colour = [200 - 60 * page as u8, 40, 90 + 50 * page as u8];
                Some(colour.iter().copied().cycle().take((width * height * 3) as usize).collect())
            }
            fn locator(&self, page: usize) -> Locator {
                Locator::chapter_start(page)
            }
            fn page_at(&self, locator: &Locator) -> usize {
                locator.chapter
            }
        }
        let arrangement =
            Arrangement { zoom: Zoom::FitWidth, mode: PageMode::One, trim: false, cover: false };
        let picture = |order: PixelOrder| {
            let mut pages = PageView::new(&Inked, arrangement, (60, 100), 1.0);
            let mut pixels = vec![0u32; 60 * 100];
            let theme = Theme::SEPIA;
            pages.paint(&mut Canvas::new_as(&mut pixels, 60, 100, order).unwrap(), &Inked, &theme);
            // The page drawn ahead is kept in that order too, and is the one painted next.
            assert!(pages.draw_ahead(&Inked, &theme));
            pages.scroll_by(0.0, 60.0);
            let mut moved = vec![0u32; 60 * 100];
            pages.paint(&mut Canvas::new_as(&mut moved, 60, 100, order).unwrap(), &Inked, &theme);
            (pixels, moved)
        };
        let (rgb, rgb_moved) = picture(PixelOrder::Rgb);
        let (other, other_moved) = picture(PixelOrder::Rgba);
        let put = |pixels: &[u32]| pixels.iter().map(|p| PixelOrder::Rgba.from_rgb(*p)).collect::<Vec<u32>>();
        assert_eq!((put(&rgb), put(&rgb_moved)), (other, other_moved));
        assert_ne!(rgb[0], rgb[99 * 60], "ink of two pages");
    }

    #[test]
    fn a_painting_leaves_nothing_of_the_picture_before() {
        // Whatever the canvas held - the pages as they were a moment ago - every pixel is
        // painted anew: the pages where they are, the paper around them.
        const STALE: u32 = 0x00FF_00FF;
        let cases = [
            (Zoom::FitPage, PageMode::One, false, (600, 1000)),
            (Zoom::FitPage, PageMode::One, true, (600, 1000)),
            (Zoom::FitPage, PageMode::Two, false, (1202, 800)),
            (Zoom::FitPage, PageMode::Two, true, (1202, 700)),
            (Zoom::FitWidth, PageMode::One, false, (500, 700)),
            (Zoom::Custom(0.31), PageMode::One, true, (700, 900)),
            (Zoom::Custom(2.3), PageMode::One, false, (333, 517)),
        ];
        for (zoom, mode, continuous, size) in cases {
            let (book, mut pages) = view(zoom, mode, size);
            pages.set_continuous(continuous);
            for moved in [0.0, 137.0, 291.5, 100_000.0] {
                pages.scroll_by(13.0, moved);
                let mut pixels = vec![STALE; (size.0 * size.1) as usize];
                let mut canvas = Canvas::new(&mut pixels, size.0, size.1).unwrap();
                pages.paint(&mut canvas, &book, &Theme::LIGHT);
                let left = pixels.iter().filter(|pixel| **pixel == STALE).count();
                assert_eq!(left, 0, "{zoom:?} {mode:?} scrolled {continuous}, moved {moved}");
                // And it is the picture a clean canvas gets.
                let mut clean = vec![Theme::LIGHT.background.to_pixel(); (size.0 * size.1) as usize];
                pages.paint(&mut Canvas::new(&mut clean, size.0, size.1).unwrap(), &book, &Theme::LIGHT);
                assert!(pixels == clean, "{zoom:?} {mode:?} scrolled {continuous}, moved {moved}");
            }
        }
    }

    #[test]
    fn pairs_sit_side_by_side() {
        let (_, mut pages) = view(Zoom::FitPage, PageMode::Two, (1202, 800));
        assert_eq!((pages.rows.len(), pages.rows[0].count, pages.pages_per_row()), (5, 2, 2));
        assert_eq!((pages.rows[0].scale, pages.rows[0].width, pages.rows[0].x), (1.0, 1202.0, 0.0));
        let frames = pages.visible();
        assert_eq!((frames[0].x, frames[1].x, frames[1].page), (0.0, 602.0, 1), "two pixels apart");
        assert_eq!(pages.frame_at(700.0, 10.0).map(|frame| frame.page), Some(1));
        // As in a book: the cover alone, then 2-3, 4-5...
        pages.set_cover(true);
        let firsts: Vec<(usize, usize)> = pages.rows.iter().map(|row| (row.first, row.count)).collect();
        assert_eq!(firsts, [(0, 1), (1, 2), (3, 2), (5, 2), (7, 2), (9, 1)]);
        pages.go_to_page(4);
        assert_eq!((pages.current_page(), pages.pages_in_view()), (3, (3, 4)));
        pages.set_cover(false);
        // Automatic: pairs in a wide window, single pages in a tall one.
        pages.set_mode(PageMode::Auto);
        assert_eq!(pages.pages_per_row(), 2);
        pages.resize(600, 800);
        assert_eq!((pages.pages_per_row(), pages.rows.len()), (1, 10));
    }

    #[test]
    fn moves_by_pages_or_by_steps() {
        let (_, mut pages) = view(Zoom::FitPage, PageMode::One, (600, 800));
        assert!(pages.step(true, false) && pages.step(true, true));
        assert_eq!((pages.current_page(), pages.pages_in_view()), (2, (2, 2)), "page by page either way");
        assert!(!pages.scroll_by(0.0, 300.0), "no dragging between pages");
        pages.go_to_end();
        assert_eq!((pages.current_page(), pages.step(true, true)), (9, false));
        // Scrolling: fit width in a short view.
        let (_, mut pages) = view(Zoom::FitWidth, PageMode::One, (600, 400));
        assert!(pages.step(true, false));
        assert_eq!(pages.top, 48.0);
        assert!(pages.step(true, true));
        assert_eq!(pages.top, 408.0, "nine tenths of the view");
        assert!(pages.scroll_by(0.0, 500.0));
        assert_eq!((pages.current_page(), pages.pages_in_view()), (1, (1, 1)));
        // A place out of view is brought a third of the way down.
        pages.show_spot(3, 400.0);
        assert_eq!(pages.top, (3.0 * 806.0 + 400.0 - 400.0 / 3.0f32).round());
        // Changing the size keeps the place: still on page 2, as far in.
        pages.go_to_page(1);
        pages.scroll_by(0.0, 403.0);
        pages.set_zoom(Zoom::Custom(0.375));
        assert_eq!((pages.current_page(), pages.top), (1, 406.0 + 203.0), "half-way down the second page");
    }

    #[test]
    fn draws_each_page_once_and_in_theme_colours() {
        let (book, mut pages) = view(Zoom::FitPage, PageMode::One, (60, 80));
        let mut pixels = vec![0u32; 60 * 80];
        let mut canvas = Canvas::new(&mut pixels, 60, 80).unwrap();
        pages.paint(&mut canvas, &book, &Theme::LIGHT);
        pages.paint(&mut canvas, &book, &Theme::LIGHT);
        assert_eq!(book.draws.get(), 1, "the second paint came from the store");
        // The next page is drawn ahead, once; turning to it then draws
        // nothing.
        assert!(pages.draw_ahead(&book, &Theme::LIGHT) && !pages.draw_ahead(&book, &Theme::LIGHT));
        pages.step(true, true);
        let mut canvas = Canvas::new(&mut pixels, 60, 80).unwrap();
        pages.paint(&mut canvas, &book, &Theme::LIGHT);
        assert_eq!(book.draws.get(), 2);
        assert_eq!((pixels[0], pixels[40 * 60 + 30]), (Theme::LIGHT.background.to_pixel(), 0));
        // At night: the paper dark, the ink light.
        let mut canvas = Canvas::new(&mut pixels, 60, 80).unwrap();
        pages.paint(&mut canvas, &book, &Theme::DARK);
        assert_eq!(
            (pixels[0], pixels[40 * 60 + 30]),
            (Theme::DARK.background.to_pixel(), Theme::DARK.text.to_pixel())
        );
        // Colours keep their hue when light and dark change places.
        let [r, g, b] = Theme::DARK.printed([200, 0, 0]);
        assert!(r > g + 50 && r > b + 50 && g.abs_diff(b) < 6, "{r} {g} {b}");
        let [r, g, b] = Theme::DARK.printed([255, 255, 0]);
        assert!(r < 110 && g < 110 && b < r, "a highlighter turns dark: {r} {g} {b}");
        let sepia = Theme::SEPIA.background;
        assert_eq!(Theme::SEPIA.printed([255, 255, 255]), [sepia.0, sepia.1, sepia.2]);
    }

    #[test]
    fn only_the_pages_around_the_view_are_kept() {
        let (book, mut pages) = view(Zoom::FitPage, PageMode::One, (60, 80));
        let mut pixels = vec![0u32; 60 * 80];
        for _ in 0..6 {
            pages.draw_ahead(&book, &Theme::LIGHT);
            pages.step(true, true);
            let mut canvas = Canvas::new(&mut pixels, 60, 80).unwrap();
            pages.paint(&mut canvas, &book, &Theme::LIGHT);
        }
        // On page 6: pages 5, 6 and 7 (drawn ahead) are kept, no more.
        let mut kept: Vec<usize> = pages.drawn.iter().map(|drawn| drawn.page).collect();
        kept.sort_unstable();
        assert_eq!((pages.current_page(), kept), (6, vec![5, 6]));
        pages.draw_ahead(&book, &Theme::LIGHT);
        assert_eq!(pages.drawn.len(), 3);
        // Turning back a page draws nothing.
        let draws = book.draws.get();
        pages.step(false, true);
        let mut canvas = Canvas::new(&mut pixels, 60, 80).unwrap();
        pages.paint(&mut canvas, &book, &Theme::LIGHT);
        assert_eq!(book.draws.get(), draws);
        // Shown in other colours: the page drawn in the old ones goes.
        let mut canvas = Canvas::new(&mut pixels, 60, 80).unwrap();
        pages.paint(&mut canvas, &book, &Theme::DARK);
        assert_eq!(pages.drawn.iter().filter(|drawn| drawn.page == 5).count(), 1);
    }

    #[test]
    fn zoom_names() {
        for zoom in [Zoom::FitPage, Zoom::FitWidth, Zoom::Custom(1.25)] {
            assert_eq!(Zoom::from_name(&zoom.name()), Some(zoom));
        }
        assert_eq!(
            (Zoom::from_name("150%"), Zoom::from_name("5"), Zoom::from_name("huge")),
            (Some(Zoom::Custom(1.5)), None, None)
        );
    }
    /// Pages of sizes of their own, drawn by a backend that, like the
    /// real ones, draws no side longer than 16384 pixels - and one page,
    /// if said so, not at all. Notes what it was asked for.
    struct Odd {
        sizes: Vec<(f32, f32)>,
        broken: Option<usize>,
        asked: std::cell::RefCell<Vec<(usize, u32, u32)>>,
    }

    impl Odd {
        fn new(sizes: &[(f32, f32)], broken: Option<usize>) -> Self {
            Self { sizes: sizes.to_vec(), broken, asked: Default::default() }
        }
    }

    impl PageSource for Odd {
        fn page_count(&self) -> usize {
            self.sizes.len()
        }
        fn page_size(&self, page: usize) -> Option<(f32, f32)> {
            self.sizes.get(page).copied()
        }
        fn draw_page(&self, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
            self.asked.borrow_mut().push((page, width, height));
            let fits = width <= 16_384 && height <= 16_384 && self.broken != Some(page);
            fits.then(|| vec![255u8; width as usize * height as usize * 3])
        }
        fn locator(&self, page: usize) -> Locator {
            Locator::chapter_start(page)
        }
        fn page_at(&self, locator: &Locator) -> usize {
            locator.chapter
        }
    }

    fn paint_once(pages: &mut PageView, book: &Odd, size: (u32, u32)) {
        let mut pixels = vec![0u32; size.0 as usize * size.1 as usize];
        let mut canvas = Canvas::new(&mut pixels, size.0, size.1).unwrap();
        pages.paint(&mut canvas, book, &Theme::LIGHT);
    }

    #[test]
    fn a_very_long_page_is_shown_as_large_as_it_can_be_drawn() {
        // A strip nearly twenty-three times as long as it is wide, as wide
        // as the view: that would be 820 x 18758 pixels, and no backend
        // draws a side that long.
        let size = (820, 600);
        let book = Odd::new(&[(612.0, 792.0), (612.0, 14_000.0), (612.0, 792.0)], None);
        let arrangement =
            Arrangement { zoom: Zoom::FitWidth, mode: PageMode::One, trim: false, cover: false };
        let mut pages = PageView::new(&book, arrangement, size, 1.0);
        pages.go_to_page(1);
        paint_once(&mut pages, &book, size);
        let asked = book.asked.borrow().clone();
        let strip: Vec<_> = asked.iter().filter(|(page, ..)| *page == 1).collect();
        assert!(
            !strip.is_empty() && strip.iter().all(|(_, width, height)| *width.max(height) <= 16_384),
            "{asked:?}"
        );
        assert!(pages.drawn.iter().any(|drawn| drawn.page == 1), "and so it is drawn");
        // Its neighbours are as wide as the view, as before.
        assert_eq!(pages.rows[0].scale, 820.0 / 612.0);
    }

    #[test]
    fn a_page_that_cannot_be_drawn_is_asked_for_once() {
        let size = (600, 400);
        let book = Odd::new(&[(600.0, 800.0); 4], Some(1));
        let arrangement = Arrangement { zoom: Zoom::FitPage, mode: PageMode::One, trim: false, cover: false };
        let mut pages = PageView::new(&book, arrangement, size, 1.0);
        let asked_for = |page: usize| book.asked.borrow().iter().filter(|asked| asked.0 == page).count();
        // It is the page after the one in view: quiet moments do not go
        // on trying it for ever.
        paint_once(&mut pages, &book, size);
        let mut busy = 0;
        while pages.draw_ahead(&book, &Theme::LIGHT) {
            busy += 1;
            assert!(busy < 10, "drawing ahead never comes to rest");
        }
        assert_eq!(asked_for(1), 1);
        // In view, it is left as paper, and not tried at every repaint.
        pages.go_to_page(1);
        for _ in 0..3 {
            paint_once(&mut pages, &book, size);
        }
        assert_eq!(asked_for(1), 1);
        while pages.draw_ahead(&book, &Theme::LIGHT) {}
        assert_eq!((asked_for(1), asked_for(2)), (1, 1), "the page after it is drawn ahead");
    }

    #[test]
    fn no_page_of_a_pair_is_larger_than_memory_allows() {
        // A small page and a very large one side by side, enlarged: the
        // row is held back by the larger of the two, not by the first.
        let size = (1400, 1040);
        let book = Odd::new(&[(298.0, 420.0), (2384.0, 3370.0), (298.0, 420.0)], None);
        let arrangement =
            Arrangement { zoom: Zoom::Custom(3.0), mode: PageMode::Two, trim: false, cover: false };
        let mut pages = PageView::new(&book, arrangement, size, 1.0);
        paint_once(&mut pages, &book, size);
        while pages.draw_ahead(&book, &Theme::LIGHT) {}
        let asked = book.asked.borrow().clone();
        let most = MAX_PAGE_PIXELS * 1.01;
        assert!(
            asked.iter().all(|(_, width, height)| (*width as f32) * (*height as f32) <= most),
            "{asked:?}"
        );
    }
}
