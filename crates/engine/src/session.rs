use std::cmp::Ordering;
use std::io;
use std::rc::Rc;

use cogitata_annotations::{Annotation, AnnotationId, Annotations, HighlightColor, MemoryStore};

use cogitata_fonts::FontBackend;
use cogitata_layout::{layout_chapter, ChapterLayout, Hyphenator, LayoutConfig, NoHyphenation, Page, Rect};
use cogitata_locale::say;
use cogitata_model::{
    Block, BookSource, Chapter, Inline, LinkId, LinkTarget, Locator, Metadata, Paragraph, Position, Target,
    TextRun, TocEntry,
};
use cogitata_render::{paint_page, Canvas, Theme};

use crate::contents;
use crate::images::ImageStore;
use crate::marker;
use crate::note::{self, Excerpt};
use crate::pagemap::{BookPages, PageMap};
use crate::search::{self, find_in, Found};
use crate::settings::{PageMode, ViewSettings};
use crate::stretch::Stretch;
use crate::trouble::explain;

/// How many "back" steps are remembered.
const HISTORY_LIMIT: usize = 64;
/// The text area never gets smaller than this many em of the base font,
/// however small the view.
const MIN_TEXT_AREA_EM: f32 = 2.0;
/// A bookmark is labelled with the first words of its page, up to this
/// many bytes.
const BOOKMARK_LABEL_BYTES: usize = 160;
/// Space between the two pages of a spread, in em of the base font.
const GUTTER_EM: f32 = 3.0;
/// [`PageMode::Two`] shows two pages only if each gets at least this many
/// em of width; a narrower view falls back to one page.
const MIN_SPREAD_PAGE_EM: f32 = 16.0;
/// [`PageMode::Auto`] switches to two pages once each gets this many em.
/// Just below that, a single page is about 43 em wide - still readable.
const AUTO_SPREAD_PAGE_EM: f32 = 20.0;

/// Where the pages on screen are: one page, or the two pages of a spread.
#[derive(Debug, Clone, Copy)]
struct Spread {
    first: Rect,
    second: Option<Rect>,
}

impl Spread {
    fn rects(&self) -> impl Iterator<Item = Rect> {
        std::iter::once(self.first).chain(self.second)
    }

    fn len(&self) -> usize {
        1 + usize::from(self.second.is_some())
    }
}

/// Where the reader is, for status displays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageInfo {
    /// Zero-based chapter index and the number of chapters.
    pub chapter: usize,
    pub chapter_count: usize,
    /// Zero-based page within the chapter (the left one of a spread) and
    /// the chapter's page count.
    pub page: usize,
    pub page_count: usize,
    /// Pages on screen: 2 on a full spread, otherwise 1.
    pub shown: usize,
    /// Estimated progress through the whole book, `0.0..=1.0`.
    pub progress: f32,
}

/// A place was typed that the book does not have; says what it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoSuchPlace {
    /// The pages of the book.
    pub pages: usize,
}

impl std::fmt::Display for NoSuchPlace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&say::pages_there_are(self.pages))
    }
}

/// What happened when a point on the page was activated (clicked).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Activation {
    /// Nothing there.
    Nothing,
    /// An internal link was followed; the view changed.
    Navigated,
    /// An external link. The session never opens URLs itself; the front
    /// end decides what, if anything, to do with it.
    External(String),
}

/// Where a followed link was: what a note's marker returns to.
#[derive(Debug, Clone, Copy)]
struct Origin {
    /// The top of the page that was in view.
    page: Locator,
    /// The text of the link itself. It is selected on return, so that
    /// the eye finds the place on the page at once.
    link: Option<(Position, Position)>,
}

/// The bottom of the lowest thing on a page.
fn content_bottom(page: &Page) -> f32 {
    let texts = page.texts.iter().map(|item| item.top + item.height);
    let images = page.images.iter().map(|item| item.rect.y + item.rect.h);
    let rules = page.rules.iter().map(|rule| rule.y + rule.h);
    texts.chain(images).chain(rules).fold(0.0, f32::max)
}

mod scroll;

/// An open book being read.
pub struct Session {
    book: Box<dyn BookSource>,
    /// The book's contents with names for the entries it left without
    /// one, if it left any ([`contents::named`]).
    contents: Option<Vec<TocEntry>>,
    fonts: Rc<dyn FontBackend>,
    settings: ViewSettings,
    size: (u32, u32),
    images: ImageStore,
    /// `weights[i]` is the total weight of all chapters before chapter `i`;
    /// one extra entry holds the grand total.
    weights: Vec<u64>,
    /// The pages of the whole book, as far as they are counted.
    page_map: PageMap,
    chapter_index: usize,
    chapter: Chapter,
    layout: ChapterLayout,
    page: usize,
    /// The text the reader is at. Unlike `page`, it is not changed by
    /// re-layout, so zooming in and back out returns to the same page
    /// instead of drifting towards the start of the chapter.
    anchor: Position,
    /// The line that scrolling by lines has put at the top of a page.
    /// While set, the chapter's pages are counted from that line.
    break_at: Option<Position>,
    history: Vec<Locator>,
    /// Where "back" was made from, most recent last: "forward" returns
    /// there. A new jump empties it.
    future: Vec<Locator>,
    /// Links of the chapter in view that lead back to where a followed
    /// link came from: the markers of the notes that were jumped to.
    return_links: Vec<(LinkId, Origin)>,
    annotations: Annotations,
    hyphenator: Box<dyn Hyphenator>,
    /// Text selection as (where the drag began, where it is now); the
    /// two may be in either order. It is of the chapter `selected_in`,
    /// and stays while the text moves: it is there again when that
    /// chapter is.
    selection: Option<(Position, Position)>,
    /// The word the selection began with ([`Session::select_word`]): it
    /// stays whole however the selection is drawn out from it.
    held: Option<(Position, Position)>,
    selected_in: usize,
    /// While the text is scrolled instead of turned (`scroll.rs`): how
    /// far the top of the view is below the top of the line the reader
    /// is at.
    scrolled: Option<f32>,
    /// While scrolling, the chapter after this one, where it is in view
    /// below this one's end or about to be.
    after: Option<Box<scroll::After>>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("title", &self.book.metadata().title)
            .field("locator", &self.locator())
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// Start reading `book` in a view of `size` pixels, at `start` or at
    /// the beginning.
    pub fn open(
        book: Box<dyn BookSource>,
        fonts: Rc<dyn FontBackend>,
        settings: ViewSettings,
        size: (u32, u32),
        start: Option<Locator>,
    ) -> Self {
        let mut weights = Vec::with_capacity(book.chapter_count() + 1);
        let mut total = 0;
        let own: Vec<u64> = (0..book.chapter_count()).map(|index| book.chapter_weight(index)).collect();
        for weight in &own {
            weights.push(total);
            total += weight;
        }
        weights.push(total);
        let page_map = PageMap::new(own, book.toc());
        let contents = contents::named(&*book);

        let mut session = Self {
            book,
            contents,
            fonts,
            settings,
            size,
            images: ImageStore::default(),
            weights,
            page_map,
            chapter_index: usize::MAX,
            chapter: Chapter::default(),
            layout: ChapterLayout::default(),
            page: 0,
            anchor: Position::default(),
            break_at: None,
            history: Vec::new(),
            future: Vec::new(),
            return_links: Vec::new(),
            annotations: Annotations::empty(Box::new(MemoryStore::default())),
            hyphenator: Box::new(NoHyphenation),
            selection: None,
            held: None,
            selected_in: 0,
            scrolled: None,
            after: None,
        };
        session.restore(start.unwrap_or_default());
        session
    }

    /// Use this book's saved highlights and notes. Without this call the
    /// session keeps annotations in memory only.
    pub fn with_annotations(mut self, annotations: Annotations) -> Self {
        self.annotations = annotations;
        self
    }

    /// Hyphenate words with the given rules (none by default). Choose
    /// them to match the book's language.
    pub fn with_hyphenator(mut self, hyphenator: Box<dyn Hyphenator>) -> Self {
        self.set_hyphenator(hyphenator);
        self
    }

    /// Hyphenate by other rules from now on, or by none. The reader stays
    /// at the same text.
    pub fn set_hyphenator(&mut self, hyphenator: Box<dyn Hyphenator>) {
        self.hyphenator = hyphenator;
        self.reflow();
    }

    // ----- Queries ---------------------------------------------------------

    /// The size of the view, in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The book being read.
    pub fn book(&self) -> &dyn BookSource {
        &*self.book
    }

    pub fn metadata(&self) -> &Metadata {
        self.book.metadata()
    }

    /// The contents of the book, every entry with a name.
    pub fn toc(&self) -> &[TocEntry] {
        self.contents.as_deref().unwrap_or_else(|| self.book.toc())
    }

    pub fn settings(&self) -> &ViewSettings {
        &self.settings
    }

    /// The content of the chapter in view. Together with
    /// [`Session::pages_in_view`] it is all a front end needs to show
    /// the pages by its own means - as characters in a terminal, say -
    /// instead of having them painted.
    pub fn chapter(&self) -> &Chapter {
        &self.chapter
    }

    /// The laid-out pages on screen, left to right, each with the
    /// rectangle of the view that holds its text.
    pub fn pages_in_view(&self) -> impl Iterator<Item = (Rect, &Page)> + '_ {
        self.placed().into_iter().filter_map(|(page, rect)| Some((rect, self.layout.pages.get(page)?)))
    }

    /// Which pages of the chapter are in view, and where: side by side
    /// when pages are turned, one under another when the text is scrolled.
    fn placed(&self) -> Vec<(usize, Rect)> {
        if self.scrolled.is_some() {
            return self.placed_strip();
        }
        let spread = self.spread();
        let pages = self.page..self.layout.pages.len();
        pages.zip(spread.rects()).collect()
    }

    pub fn locator(&self) -> Locator {
        Locator { chapter: self.chapter_index, position: self.anchor }
    }

    pub fn page_info(&self) -> PageInfo {
        let page_count = self.layout.pages.len().max(1);
        let total = self.weights.last().copied().unwrap_or(0).max(1) as f64;
        let before = self.weights.get(self.chapter_index).copied().unwrap_or(0) as f64;
        let own = self.book.chapter_weight(self.chapter_index) as f64;
        let within = self.page as f64 / page_count as f64;
        PageInfo {
            chapter: self.chapter_index,
            chapter_count: self.book.chapter_count(),
            page: self.page,
            page_count,
            shown: self.pages_shown().min(page_count - self.page.min(page_count - 1)),
            progress: ((before + own * within) / total).clamp(0.0, 1.0) as f32,
        }
    }

    /// Where the pages in view are among all pages of the book.
    pub fn book_pages(&self) -> BookPages {
        // After scrolling by lines the page in view begins within one of
        // the chapter's own pages, and goes by the number of that one.
        let start = self.layout.pages.get(self.page).map(|page| page.start).unwrap_or_default();
        let first = match self.break_at {
            Some(_) => self.page_map.page_of(self.chapter_index, start),
            None => self.page_map.page(self.chapter_index, self.page),
        };
        let shown = self.page_info().shown.max(1);
        let end = self.page_map.page(self.chapter_index, usize::MAX);
        BookPages {
            first,
            last: (first + shown - 1).min(end).max(first),
            count: self.page_map.count(),
            exact: self.page_map.missing().is_none(),
        }
    }

    /// The page of the book (from zero) that holds a place in it.
    pub fn book_page_of(&self, locator: &Locator) -> usize {
        self.page_map.page_of(locator.chapter, locator.position)
    }

    /// The page of the book that an entry of the contents leads to;
    /// entries are numbered in depth-first order.
    pub fn book_page_of_entry(&self, entry: usize, target: &Target) -> usize {
        self.page_map.page_of_entry(entry, target.chapter)
    }

    /// The page of the book at a share of it, 0 to 1: where
    /// [`Session::go_to_fraction`] goes.
    pub fn book_page_at(&self, fraction: f32) -> usize {
        self.place_at(fraction).map_or(0, |(chapter, within)| {
            let pages = self.page_map.pages_in(chapter);
            self.page_map.page(chapter, (within * pages as f64) as usize)
        })
    }

    /// Index, in depth-first order, of the table-of-contents entry the
    /// current page belongs to.
    pub fn current_toc_index(&self) -> Option<usize> {
        let mut current = None;
        let mut index = 0;
        TocEntry::walk(self.toc(), &mut |_, entry| {
            let reached = match entry.target.chapter.cmp(&self.chapter_index) {
                Ordering::Less => true,
                Ordering::Greater => false,
                Ordering::Equal => {
                    let page = entry.target.anchor.as_deref().and_then(|id| self.layout.page_of_anchor(id));
                    page.unwrap_or(0) < self.page + self.pages_shown()
                }
            };
            if reached {
                current = Some(index);
            }
            index += 1;
        });
        current
    }

    /// Title of the contents entry the current page belongs to.
    pub fn section_title(&self) -> Option<&str> {
        let current = self.current_toc_index()?;
        let mut all = Vec::with_capacity(current + 1);
        TocEntry::walk(self.toc(), &mut |_, entry| all.push(entry));
        all.get(current).map(|entry| entry.title.as_str())
    }

    /// The rectangle of the view that holds the text: the page, or both
    /// pages of a spread together.
    pub fn text_area(&self) -> Rect {
        let spread = self.spread();
        let right = spread.second.unwrap_or(spread.first);
        Rect { w: right.x + right.w - spread.first.x, ..spread.first }
    }

    /// How many pages are shown side by side (1 or 2); follows
    /// [`ViewSettings::pages`] and the width of the view.
    pub fn pages_shown(&self) -> usize {
        self.spread().len()
    }

    fn spread(&self) -> Spread {
        let s = &self.settings;
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        let smallest = MIN_TEXT_AREA_EM * s.font_px;
        let h = (height - s.margin_top - s.margin_bottom).max(smallest);
        let available = width - 2.0 * s.margin_x;
        let longest = s.max_line_em * s.font_px;
        let rect = |x: f32, w: f32| Rect { x: x.max(0.0).round(), y: s.margin_top, w, h };

        let gutter = GUTTER_EM * s.font_px;
        let half = (available - gutter) / 2.0;
        let min_half_em = match s.pages {
            PageMode::Auto => AUTO_SPREAD_PAGE_EM,
            PageMode::Two => MIN_SPREAD_PAGE_EM,
            PageMode::One => f32::INFINITY,
        };
        let two = half >= min_half_em * s.font_px;
        // Scrolled text is one column: two strips side by side would move as one.
        if two && self.scrolled.is_none() {
            // The two pages and the gutter fill the view between its margins.
            let second = rect(s.margin_x + half + gutter, half);
            return Spread { first: rect(s.margin_x, half), second: Some(second) };
        }
        // One page fills the view too, unless that was asked for by name:
        // then it is a column of comfortable width. So is scrolled text
        // where two pages would lie; elsewhere it is as wide as the page
        // that is turned, and its pages are the same pages.
        let w = if s.pages == PageMode::One || two { available.min(longest) } else { available };
        let w = w.max(smallest);
        Spread { first: rect((width - w) / 2.0, w), second: None }
    }

    /// The page under a point of the view, and the point in that page's
    /// own coordinates.
    fn page_under(&self, x: f32, y: f32) -> Option<(&Page, f32, f32)> {
        if self.scrolled.is_some() {
            let (page, rect) = self.strip_page_at(y)?;
            return Some((self.layout.pages.get(page)?, x - rect.x, y - rect.y));
        }
        let spread = self.spread();
        let (slot, rect) = match spread.second {
            // The gutter is split down the middle between the two pages.
            Some(second) if x >= (spread.first.x + spread.first.w + second.x) / 2.0 => (1, second),
            _ => (0, spread.first),
        };
        let page = self.layout.pages.get(self.page + slot)?;
        Some((page, x - rect.x, y - rect.y))
    }

    /// Whether the point (in view pixels) is over a link.
    pub fn link_at(&self, x: f32, y: f32) -> Option<&LinkTarget> {
        self.chapter.link(self.link_id_at(x, y)?)
    }

    fn link_id_at(&self, x: f32, y: f32) -> Option<LinkId> {
        let (page, x, y) = self.page_under(x, y)?;
        page.link_at(x, y)
    }

    /// The reference to a note under a point (in view pixels), if there
    /// is one: a link into the book whose text is a note's number or
    /// mark. [`Session::note`] gives the note itself.
    pub fn reference_at(&self, x: f32, y: f32) -> Option<LinkId> {
        let link = self.link_id_at(x, y)?;
        // (The marker of a note that leads back is not a reference.)
        if self.return_links.iter().any(|&(known, _)| known == link) {
            return None;
        }
        is_reference(&self.chapter, link).then_some(link)
    }

    /// The note a link of the chapter in view leads to, taken out of its
    /// chapter to be read where the reference is. `None` if the link
    /// leads to no place with text of its own.
    pub fn note(&self, link: LinkId) -> Option<Chapter> {
        self.note_of(&self.chapter, link)
    }

    /// The reference to a note at a point of an excerpt (measured from
    /// its top left corner): a note may refer to another.
    pub fn reference_in_excerpt(&self, excerpt: &Excerpt, x: f32, y: f32) -> Option<LinkId> {
        let link = excerpt.page.link_at(x, y)?;
        is_reference(&excerpt.chapter, link).then_some(link)
    }

    /// The note a link in an excerpt leads to.
    pub fn note_in_excerpt(&self, excerpt: &Excerpt, link: LinkId) -> Option<Chapter> {
        self.note_of(&excerpt.chapter, link)
    }

    /// The note that the link `link` of `chapter` leads to.
    fn note_of(&self, chapter: &Chapter, link: LinkId) -> Option<Chapter> {
        let Some(LinkTarget::Internal(target)) = chapter.link(link) else {
            return None;
        };
        let anchor = target.anchor.as_deref()?;
        if target.chapter == self.chapter_index {
            note::extract(&self.chapter, anchor)
        } else if target.chapter < self.book.chapter_count() {
            note::extract(&self.book.chapter(target.chapter).ok()?, anchor)
        } else {
            None
        }
    }

    /// Follow a link of the chapter in view, as a click on it does:
    /// the reader goes to where it leads, and "back" returns.
    pub fn follow_link(&mut self, link: LinkId) -> bool {
        match self.chapter.link(link).cloned() {
            Some(LinkTarget::Internal(target)) => self.follow(&target, link),
            _ => false,
        }
    }

    /// Lay a piece of the book out by itself, `width` pixels wide and as
    /// long as it is, in the text size of the page.
    pub fn excerpt(&self, chapter: Chapter, width: f32) -> Excerpt {
        let config = LayoutConfig {
            width,
            // One column, never broken into pages.
            height: 1.0e7,
            base_px: self.settings.font_px,
            line_height: self.settings.line_height,
            break_at: None,
        };
        let sizes = self.images.sizes(&*self.book);
        let mut layout = layout_chapter(&chapter, &config, &*self.fonts, &sizes, &*self.hyphenator);
        let page = layout.pages.drain(..).next().unwrap_or_default();
        let height = content_bottom(&page);
        Excerpt { chapter, page, width, height, selection: None }
    }

    /// Lay an excerpt out again, to another width (or after the text
    /// size has changed).
    pub fn refit(&self, excerpt: &mut Excerpt, width: f32) {
        *excerpt = self.excerpt(std::mem::take(&mut excerpt.chapter), width);
    }

    /// Paint an excerpt with its top left corner at `origin`, in the
    /// colours of the page. Nothing is cleared: the caller decides what
    /// it stands on. What falls outside the canvas is left out.
    pub fn paint_excerpt(&mut self, excerpt: &Excerpt, canvas: &mut Canvas<'_>, origin: (f32, f32)) {
        let (images, book) = (&mut self.images, &*self.book);
        let mut image = |src: &str, width: u32, height: u32| images.bitmap(book, src, width, height);
        let theme = &self.settings.theme;
        let selected = excerpt.selection().map_or_else(Vec::new, |(start, end)| {
            let rects = excerpt.page.range_rects(start, end, &excerpt.chapter, &*self.fonts);
            rects.into_iter().map(|rect| (rect, theme.selection)).collect()
        });
        paint_page(
            canvas,
            &excerpt.page,
            &excerpt.chapter,
            origin,
            &selected,
            theme,
            &*self.fonts,
            &mut image,
        );
    }

    /// Select text in an excerpt with the pointer, at a point measured
    /// from the excerpt's top left corner: start a selection there, or
    /// with `extend` draw the one started out to there. `true` if what
    /// is selected changed.
    pub fn select_in_excerpt(&self, excerpt: &mut Excerpt, x: f32, y: f32, extend: bool) -> bool {
        let at = excerpt.page.position_at(x, y, &excerpt.chapter, &*self.fonts);
        let before = excerpt.selection;
        excerpt.selection = match (extend, before, at) {
            (true, Some((origin, _)), Some(at)) => Some((origin, at)),
            (true, before, _) => before,
            (false, _, at) => at.map(|at| (at, at)),
        };
        excerpt.selection != before
    }

    /// Select the word at a point of an excerpt. `false` if there is none.
    pub fn select_word_in_excerpt(&self, excerpt: &mut Excerpt, x: f32, y: f32) -> bool {
        let at = excerpt.page.position_at(x, y, &excerpt.chapter, &*self.fonts);
        let word = at.and_then(|at| word_at(&excerpt.chapter, at));
        if word.is_some() {
            excerpt.selection = word;
        }
        word.is_some()
    }

    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.future.is_empty()
    }

    // ----- Navigation ------------------------------------------------------

    /// Turn one page forward, moving into the next chapter at a chapter's
    /// end. Returns `false` at the end of the book.
    pub fn next_page(&mut self) -> bool {
        if self.scrolled.is_some() {
            return self.scroll_by(self.scroll_step());
        }
        let step = self.pages_shown();
        if self.page + step < self.layout.pages.len() {
            self.show_page(self.page + step);
            true
        } else {
            self.next_chapter()
        }
    }

    /// Turn one page back, moving to the previous chapter's last page at a
    /// chapter's start. Returns `false` at the beginning of the book.
    pub fn prev_page(&mut self) -> bool {
        if self.scrolled.is_some() {
            return self.scroll_by(-self.scroll_step());
        }
        // After scrolling by lines, the page above the current one is
        // whatever was left over. Go back to the chapter's own pages
        // first: if that puts the current line in the middle of a page,
        // that page is the one to show - it has the text above the line.
        //
        // Further down, though, the pages are counted from that line,
        // and each has the one before it right above: turning back
        // from there returns to exactly what was shown, up to the line
        // that was scrolled to.
        let below_the_line = self
            .break_at
            .is_some_and(|line| self.layout.pages.get(self.page).is_some_and(|page| page.start > line));
        if below_the_line {
            self.show_page(self.page.saturating_sub(self.pages_shown()));
            return true;
        }
        if self.break_at.take().is_some() {
            self.layout();
            let page = self.layout.page_at(self.anchor);
            if self.layout.pages.get(page).is_some_and(|natural| natural.start != self.anchor) {
                self.show_page(page);
                return true;
            }
            self.page = self.spread_start(page);
        }
        if self.page > 0 {
            self.show_page(self.page.saturating_sub(self.pages_shown()));
            true
        } else if self.chapter_index > 0 {
            self.load_chapter(self.chapter_index - 1);
            self.show_page(self.layout.pages.len().saturating_sub(1));
            true
        } else {
            false
        }
    }

    /// Scroll by lines: positive towards the end of the book. The line
    /// that comes to the top starts a page, so reading can go on from
    /// there with page turns. With two pages in view it is the left one
    /// that begins with that line, and the text runs on over the right
    /// one. Returns `false` at either end of the book.
    pub fn scroll_lines(&mut self, lines: i32) -> bool {
        if lines == 0 {
            return false;
        }
        if self.scrolled.is_some() {
            return self.scroll_by(lines as f32 * self.settings.font_px * self.settings.line_height);
        }
        let count = lines.unsigned_abs() as usize;
        if lines > 0 {
            self.scroll_on(count)
        } else {
            self.scroll_back(count)
        }
    }

    fn scroll_on(&mut self, count: usize) -> bool {
        let last_page = self.page + 1 >= self.layout.pages.len();
        if last_page && self.chapter_index + 1 >= self.book.chapter_count() {
            // The end of the book stays in view.
            return false;
        }
        let Some(starts) = self.layout.pages.get(self.page).map(|page| &page.line_starts) else {
            return false;
        };
        let target = match starts.get(count) {
            Some(&start) => start,
            // The last of the chapter goes out of view, and the next
            // one begins on the page left empty.
            None if last_page => return self.next_chapter(),
            None => match starts.last() {
                Some(&start) if starts.len() > 1 => start,
                _ => return self.next_page(),
            },
        };
        self.start_at_line(target);
        true
    }

    fn scroll_back(&mut self, count: usize) -> bool {
        if self.page > 0 {
            // So many lines up, over as many of the pages above as it
            // takes - or to the chapter's first line, if it has fewer.
            let above = self.layout.pages[..self.page].iter().rev();
            let line = above.flat_map(|page| page.line_starts.iter().rev()).take(count).last().copied();
            return match line {
                Some(line) => {
                    self.start_at_line(line);
                    true
                }
                None => self.prev_page(),
            };
        }
        if self.chapter_index == 0 {
            return false;
        }
        // The top of a chapter: the last lines of the one before come
        // into view above it.
        self.fetch_chapter(self.chapter_index - 1);
        self.layout();
        let lines = self.layout.pages.iter().rev().flat_map(|page| page.line_starts.iter().rev());
        let target = lines.copied().nth(count - 1);
        let first = self.layout.pages.first().map(|page| page.start);
        match target {
            // (A chapter shorter than that is in view from its start.)
            Some(target) if Some(target) != first => self.start_at_line(target),
            _ => {
                let page = if target.is_some() { 0 } else { self.layout.pages.len().saturating_sub(1) };
                self.page = self.spread_start(page);
                self.anchor = self.layout.pages.get(self.page).map(|page| page.start).unwrap_or_default();
            }
        }
        true
    }

    /// Make the page in view begin with the line at `line`; the pages
    /// after it are counted from there.
    fn start_at_line(&mut self, line: Position) {
        self.break_at = Some(line);
        self.anchor = line;
        self.layout();
        self.page = self.spread_start(self.layout.page_at(line));
    }

    /// Move the text one step while a selection is being made (the
    /// pointer is held at the top or bottom edge of the view, and what
    /// lies beyond is wanted too): a line with one page in view, the
    /// next pages with two. The selection stays as it is; extend it to
    /// the pointer afterwards. A selection is of one chapter, so this
    /// stops at the chapter's ends; `false` then, and when nothing is
    /// being selected.
    pub fn scroll_selecting(&mut self, forward: bool) -> bool {
        let Some(selection) = self.selection else {
            return false;
        };
        let last_in_view = self.page + self.pages_shown() >= self.layout.pages.len();
        let at_start = self.page == 0 && self.break_at.is_none();
        if (forward && last_in_view) || (!forward && at_start) {
            return false;
        }
        let chapter = self.chapter_index;
        let moved = self.scroll_lines(if forward { 1 } else { -1 });
        // (The chapter is the same: its ends were looked for above.)
        if moved && self.chapter_index == chapter {
            self.selection = Some(selection);
            self.selected_in = chapter;
        }
        moved
    }

    pub fn next_chapter(&mut self) -> bool {
        let has_next = self.chapter_index + 1 < self.book.chapter_count();
        if has_next {
            self.load_chapter(self.chapter_index + 1);
        }
        has_next
    }

    /// Go to the start of this chapter, or of the previous one if already
    /// there.
    pub fn prev_chapter(&mut self) -> bool {
        if self.page > 0 {
            self.show_page(0);
            true
        } else if self.chapter_index > 0 {
            self.load_chapter(self.chapter_index - 1);
            true
        } else {
            false
        }
    }

    /// Jump to a link or contents target, remembering where we were so
    /// that [`Session::back`] returns here.
    pub fn go_to(&mut self, target: &Target) -> bool {
        if target.chapter >= self.book.chapter_count() {
            return false;
        }
        let origin = self.locator();
        if target.chapter != self.chapter_index {
            self.load_chapter(target.chapter);
        }
        self.arrive(target, origin);
        true
    }

    /// Follow a link in the text. Like [`Session::go_to`], and in
    /// addition the marker of the note arrived at (its number) becomes a
    /// link back to here, whether or not the book provides one.
    fn follow(&mut self, target: &Target, link: LinkId) -> bool {
        if target.chapter >= self.book.chapter_count() {
            return false;
        }
        let origin = Origin { page: self.locator(), link: self.link_text(link) };
        let other_chapter = target.chapter != self.chapter_index;
        if other_chapter {
            self.fetch_chapter(target.chapter);
        }
        let changed = target.anchor.as_deref().is_some_and(|id| self.mark_return(id, origin));
        // The marker has become a link, which is part of the layout.
        if other_chapter || changed {
            self.layout();
        }
        self.arrive(target, origin.page);
        true
    }

    /// The text that carries a link, as a range of the chapter in view.
    fn link_text(&self, link: LinkId) -> Option<(Position, Position)> {
        link_text(&self.chapter, link)
    }

    /// Show a target in the chapter in view, coming from `origin`.
    fn arrive(&mut self, target: &Target, origin: Locator) {
        self.show_page(target.anchor.as_deref().and_then(|id| self.layout.page_of_anchor(id)).unwrap_or(0));
        if self.locator() != origin {
            self.remember(origin);
        }
    }

    /// Make the marker of the note at `anchor` lead back to `origin`.
    /// Returns whether the chapter's content changed.
    fn mark_return(&mut self, anchor: &str, origin: Origin) -> bool {
        let Some(place) = marker::find(&self.chapter, anchor) else {
            return false;
        };
        let new_link = LinkId(self.chapter.links.len() as u32);
        let Some(run) = marker::run_mut(&mut self.chapter, place) else {
            return false;
        };
        // A marker that is a link already keeps looking the same; it is
        // only where it leads that changes: back to where the reader was.
        let existing = run.link;
        let link = *run.link.get_or_insert(new_link);
        if existing.is_none() {
            // Should the link be followed by other means, it still leads
            // to the right chapter.
            let fallback = Target { chapter: origin.page.chapter, anchor: None };
            self.chapter.links.push(LinkTarget::Internal(fallback));
        }
        self.return_links.retain(|&(known, _)| known != link);
        self.return_links.push((link, origin));
        existing.is_none()
    }

    /// Show a page of the current chapter by its zero-based number;
    /// `false` if the chapter is shorter than that.
    pub fn go_to_page(&mut self, page: usize) -> bool {
        let exists = page < self.layout.pages.len();
        if exists {
            self.show_page(page);
        }
        exists
    }

    /// Go to a page of the whole book by its number, counted from zero;
    /// "back" returns. `false` if there are not so many.
    pub fn go_to_book_page(&mut self, page: usize) -> bool {
        // Only a number counted, not estimated, is the page meant.
        while self.count_pages() {}
        let Some((chapter, page)) = self.page_map.find(page) else {
            return false;
        };
        let origin = self.locator();
        if chapter != self.chapter_index {
            self.load_chapter(chapter);
        } else if self.break_at.take().is_some() {
            self.layout();
        }
        self.show_page(page);
        if self.locator() != origin {
            self.remember(origin);
        }
        true
    }

    /// Go to a place typed by the reader: the number of a page of the
    /// book, or how far into it ("40%", "12,5%"). "Back" returns.
    pub fn go_to_typed(&mut self, typed: &str) -> Result<(), NoSuchPlace> {
        let typed = typed.trim();
        let found = match typed.strip_suffix('%').map(|share| share.trim().replace(',', ".").parse::<f32>()) {
            Some(Ok(percent)) if (0.0..=100.0).contains(&percent) => self.go_to_fraction(percent / 100.0),
            Some(_) => false,
            None => typed.parse().is_ok_and(|number: usize| number > 0 && self.go_to_book_page(number - 1)),
        };
        if found {
            Ok(())
        } else {
            Err(NoSuchPlace { pages: self.book_pages().count })
        }
    }

    /// Count the pages of one more chapter: a piece of work for a quiet
    /// moment. `false` once all are counted. Nothing of the chapter is
    /// kept but where its pages begin.
    pub fn count_pages(&mut self) -> bool {
        let Some(index) = self.page_map.missing() else {
            return false;
        };
        let chapter = self.read_chapter(index);
        let sizes = self.images.sizes(&*self.book);
        let config = self.layout_config(None);
        let layout = layout_chapter(&chapter, &config, &*self.fonts, &sizes, &*self.hyphenator);
        self.page_map.record(index, &layout, self.book.toc());
        true
    }

    /// Whether every page of the book has been counted.
    pub fn pages_counted(&self) -> bool {
        self.page_map.missing().is_none()
    }

    /// A jump was made from `origin`: "back" returns there, and there is
    /// no longer anything to go "forward" to.
    fn remember(&mut self, origin: Locator) {
        self.future.clear();
        Self::push(&mut self.history, origin);
    }

    fn push(places: &mut Vec<Locator>, place: Locator) {
        if places.len() == HISTORY_LIMIT {
            places.remove(0);
        }
        places.push(place);
    }

    /// Return to where the last [`Session::go_to`] was made from.
    pub fn back(&mut self) -> bool {
        let Some(locator) = self.history.pop() else {
            return false;
        };
        let here = self.locator();
        Self::push(&mut self.future, here);
        self.restore(locator);
        true
    }

    /// Undo the last [`Session::back`]: go again to where it was made
    /// from.
    pub fn forward(&mut self) -> bool {
        let Some(locator) = self.future.pop() else {
            return false;
        };
        let here = self.locator();
        Self::push(&mut self.history, here);
        self.restore(locator);
        true
    }

    /// Like [`Session::go_to`], for a content position: shows the page
    /// of the chapter that the position is on.
    pub fn go_to_locator(&mut self, locator: Locator) -> bool {
        self.jump(locator, false)
    }

    /// Jump to a position, remembering where we were. `as_it_was`: the
    /// position is the top of a page seen before, and that page is to be
    /// shown again exactly.
    fn jump(&mut self, locator: Locator, as_it_was: bool) -> bool {
        if locator.chapter >= self.book.chapter_count() {
            return false;
        }
        let origin = self.locator();
        self.show_locator(locator, as_it_was);
        if self.locator() != origin {
            self.remember(origin);
        }
        true
    }

    /// Activate whatever is at a point of the view (a mouse click).
    pub fn activate(&mut self, x: f32, y: f32) -> Activation {
        let Some(link) = self.link_id_at(x, y) else {
            return Activation::Nothing;
        };
        if let Some(&(_, origin)) = self.return_links.iter().find(|&&(known, _)| known == link) {
            self.jump(origin.page, true);
            if self.chapter_index == origin.page.chapter {
                self.selection = origin.link;
                self.selected_in = self.chapter_index;
            }
            return Activation::Navigated;
        }
        match self.chapter.link(link).cloned() {
            Some(LinkTarget::Internal(target)) if self.follow(&target, link) => Activation::Navigated,
            Some(LinkTarget::External(url)) => Activation::External(url),
            _ => Activation::Nothing,
        }
    }

    /// Return to a reading position recorded earlier ([`Session::locator`]),
    /// without touching the history: the page begins with the same line
    /// as it did then.
    pub fn restore(&mut self, locator: Locator) {
        self.show_locator(locator, true);
    }

    fn show_locator(&mut self, locator: Locator, as_it_was: bool) {
        let last = self.book.chapter_count().saturating_sub(1);
        let chapter = locator.chapter.min(last);
        if chapter != self.chapter_index {
            self.load_chapter(chapter);
        }
        if chapter == locator.chapter {
            self.page = self.spread_start(self.layout.page_at(locator.position));
            self.anchor = locator.position;
            self.settle_at_the_line();
            self.selection = None;
            if as_it_was {
                self.start_page_at(locator.position);
            }
        }
    }

    /// Make the page in view begin with the line holding `position`, as
    /// it did when that position was recorded. Pages may since have come
    /// to break elsewhere (after scrolling by lines), and what the reader
    /// was looking at - a footnote reference, say - would then be on
    /// another page than the one shown. Two pages in view show enough
    /// around the position as they are.
    fn start_page_at(&mut self, position: Position) {
        if self.scrolled.is_some() {
            // Scrolled text has that line at the top of the view as it is.
            return;
        }
        let Some(page) = self.layout.pages.get(self.page) else {
            return;
        };
        let line = page.line_starts.iter().rev().find(|&&start| start <= position).copied();
        match line {
            Some(line) if line != page.start && self.pages_shown() == 1 => {
                self.break_at = Some(line);
                self.layout();
                self.page = self.layout.page_at(line);
            }
            _ => {}
        }
    }

    // ----- View changes ----------------------------------------------------

    /// Change the base font size. The reader stays at the same text.
    pub fn set_font_px(&mut self, px: f32) {
        let px = px.clamp(ViewSettings::MIN_FONT_PX, ViewSettings::MAX_FONT_PX);
        if px != self.settings.font_px {
            self.settings.font_px = px;
            self.reflow();
        }
    }

    /// The view was resized. The reader stays at the same text.
    pub fn resize(&mut self, width: u32, height: u32) {
        if (width, height) != self.size {
            self.size = (width, height);
            self.reflow();
        }
    }

    /// Replace all view settings at once.
    pub fn set_settings(&mut self, settings: ViewSettings) {
        let theme_only = ViewSettings { theme: self.settings.theme, ..settings } == self.settings;
        self.settings = settings;
        if !theme_only {
            self.reflow();
        }
    }

    /// The book hands its chapters out otherwise from now on - set another
    /// way, say: the one in view is read again and laid out anew. The
    /// reader stays at the same text, as when the look changes.
    pub fn read_again(&mut self) {
        self.chapter = self.read_chapter(self.chapter_index);
        self.reflow();
    }

    /// Set the text in other fonts. The reader stays at the same text.
    pub fn set_fonts(&mut self, fonts: Rc<dyn FontBackend>) {
        self.fonts = fonts;
        self.reflow();
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.settings.theme = theme;
    }

    /// Paint the current page (or spread), background included.
    pub fn paint(&mut self, canvas: &mut Canvas<'_>) {
        canvas.clear(self.settings.theme.background);
        self.tend_what_follows();
        let selection = self.selection();
        let theme = &self.settings.theme;

        for (index, rect) in self.placed() {
            let Some(page) = self.layout.pages.get(index) else {
                break;
            };
            // Highlights first, then the selection on top of them.
            let mut backdrops = Vec::new();
            let highlights = self.annotations.in_chapter(self.chapter_index).filter(|a| !a.is_bookmark());
            for annotation in highlights {
                let rects = page.range_rects(annotation.start, annotation.end, &self.chapter, &*self.fonts);
                if annotation.has_note() {
                    // A bar in the margin marks passages that carry a note.
                    let bar = (self.settings.font_px * 0.16).max(2.0);
                    let gap = self.settings.font_px * 0.55;
                    backdrops
                        .extend(rects.iter().map(|r| (Rect { x: -gap, y: r.y, w: bar, h: r.h }, theme.link)));
                }
                let color = theme.highlights[annotation.color.index()];
                backdrops.extend(rects.into_iter().map(|rect| (rect, color)));
            }
            if let Some((start, end)) = selection {
                let rects = page.range_rects(start, end, &self.chapter, &*self.fonts);
                backdrops.extend(rects.into_iter().map(|rect| (rect, theme.selection)));
            }

            let (images, book) = (&mut self.images, &*self.book);
            let mut image = |src: &str, width: u32, height: u32| images.bitmap(book, src, width, height);
            paint_page(
                canvas,
                page,
                &self.chapter,
                (rect.x, rect.y),
                &backdrops,
                theme,
                &*self.fonts,
                &mut image,
            );
        }
        if self.scrolled.is_none() {
            return;
        }
        // Scrolled: below the end of this chapter, the beginning of the next.
        let placed = self.placed_after();
        if let Some(after) = &self.after {
            for (number, rect) in placed {
                let Some(page) = after.layout.pages.get(number) else { break };
                let (images, book) = (&mut self.images, &*self.book);
                let mut image = |src: &str, width: u32, height: u32| images.bitmap(book, src, width, height);
                let corner = (rect.x, rect.y);
                paint_page(canvas, page, &after.chapter, corner, &[], theme, &*self.fonts, &mut image);
            }
        }
        // The text moves through its part of the view only: what the margins have of it is covered.
        let area = self.spread().first;
        let (width, height) = (canvas.width(), canvas.height());
        let below = (area.y + area.h).ceil() as i32;
        canvas.fill_rect(0, 0, width, area.y.max(0.0) as u32, theme.background);
        canvas.fill_rect(0, below, width, height.saturating_sub(below.max(0) as u32), theme.background);
    }

    // ----- Selection, highlights and notes ---------------------------------

    /// The content position nearest to a point of the view.
    fn position_at(&self, x: f32, y: f32) -> Option<Position> {
        let (page, x, y) = self.page_under(x, y)?;
        page.position_at(x, y, &self.chapter, &*self.fonts)
    }

    /// Start selecting text at a point (mouse button down).
    pub fn begin_selection(&mut self, x: f32, y: f32) {
        self.held = None;
        self.selection = self.position_at(x, y).map(|position| (position, position));
        self.selected_in = self.chapter_index;
    }

    /// Where a selection drawn out to a point ends: at the text nearest
    /// to it, as a click has it - but from below the page's last line
    /// all of that line is taken in, and from above its first, all of
    /// that one.
    fn drawn_out_to(&self, x: f32, y: f32) -> Option<Position> {
        let (page, x, y) = self.page_under(x, y)?;
        let x = match page.text_span() {
            Some((top, _)) if y < top => f32::MIN,
            Some((_, bottom)) if y >= bottom => f32::MAX,
            _ => x,
        };
        page.position_at(x, y, &self.chapter, &*self.fonts)
    }

    /// Extend the selection to a point (mouse drag). Returns whether the
    /// selection changed, i.e. whether a repaint is needed.
    pub fn extend_selection(&mut self, x: f32, y: f32) -> bool {
        let (Some((origin, focus)), Some(position)) = (self.selection, self.drawn_out_to(x, y)) else {
            return false;
        };
        // A word that was held stays whole: drawn out to before it, the
        // selection runs from its end; else from its start, and at least to
        // its end. (A finger lifted where it was held may be before the
        // word's first letter: that would leave nothing selected.)
        let now = match self.held {
            Some((from, to)) if position < from => (to, position),
            Some((from, to)) => (from, position.max(to)),
            None => (origin, position),
        };
        self.selection = Some(now);
        now != (origin, focus)
    }

    /// Select the word at a point (a double click). `false` if there is
    /// no word there.
    pub fn select_word(&mut self, x: f32, y: f32) -> bool {
        let Some(at) = self.position_at(x, y) else {
            return false;
        };
        let Some(word) = word_at(&self.chapter, at) else {
            return false;
        };
        // (Not from far out beyond the end of a line: nothing is there.)
        let near = self.page_under(x, y).is_some_and(|(page, x, _)| {
            let reach = self.settings.font_px * NEAR_A_WORD;
            let words = page.range_rects(word.0, word.1, &self.chapter, &*self.fonts);
            words.iter().any(|word| x >= word.x - reach && x <= word.x + word.w + reach)
        });
        if !near {
            return false;
        }
        self.selection = Some(word);
        self.held = self.selection;
        self.selected_in = self.chapter_index;
        true
    }

    pub fn clear_selection(&mut self) {
        self.held = None;
        self.selection = None;
    }

    /// The selected range in reading order, widened to whole words;
    /// `None` if nothing is selected.
    pub fn selection(&self) -> Option<(Position, Position)> {
        let (a, b) = self.selection.filter(|_| self.selected_in == self.chapter_index)?;
        whole_words(&self.chapter, a, b)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|(start, end)| self.chapter.text_between(start, end))
    }

    /// Turn the selection into a highlight.
    pub fn highlight_selection(&mut self, color: HighlightColor) -> io::Result<Option<AnnotationId>> {
        let Some((start, end)) = self.selection() else {
            return Ok(None);
        };
        let quote = self.chapter.text_between(start, end);
        self.selection = None;
        self.annotations.add(self.chapter_index, start, end, color, quote)
    }

    /// How far into the book a chapter begins, 0 to 1.
    pub fn chapter_fraction(&self, chapter: usize) -> f32 {
        let total = self.weights.last().copied().unwrap_or(0).max(1) as f64;
        let before = self.weights.get(chapter).or(self.weights.last()).copied().unwrap_or(0) as f64;
        (before / total) as f32
    }

    /// The chapter at a share of the whole book, and how far into it.
    fn place_at(&self, fraction: f32) -> Option<(usize, f64)> {
        let last = self.book.chapter_count().checked_sub(1)?;
        let total = self.weights.last().copied().unwrap_or(0).max(1);
        let wanted = (f64::from(fraction.clamp(0.0, 1.0)) * total as f64) as u64;
        let chapter = self.weights.partition_point(|&before| before <= wanted).saturating_sub(1).min(last);
        let own = self.book.chapter_weight(chapter).max(1) as f64;
        Some((chapter, (wanted.saturating_sub(self.weights[chapter]) as f64 / own).clamp(0.0, 1.0)))
    }

    /// Go to a place given as a share of the whole book, 0 to 1.
    pub fn go_to_fraction(&mut self, fraction: f32) -> bool {
        let Some((chapter, within)) = self.place_at(fraction) else {
            return false;
        };
        let origin = self.locator();
        if chapter != self.chapter_index {
            self.load_chapter(chapter);
        }
        self.show_page((within * self.layout.pages.len() as f64) as usize);
        if self.locator() != origin {
            self.remember(origin);
        }
        true
    }

    /// Look for text, onwards from the selection (or the top of the
    /// page) and round the end of the book, or backwards; what is found
    /// is shown and selected. Upper and lower case count as the same.
    pub fn find(&mut self, query: &str, forward: bool) -> bool {
        let needle = query.trim().to_lowercase();
        let count = self.book.chapter_count();
        if needle.is_empty() || count == 0 {
            return false;
        }
        let from = match self.selection() {
            Some((start, end)) => {
                if forward {
                    end
                } else {
                    start
                }
            }
            None => self.anchor,
        };
        for step in 0..=count {
            let index = if forward {
                (self.chapter_index + step) % count
            } else {
                (self.chapter_index + count - step % count) % count
            };
            // The chapter in hand is looked through from where the
            // reader is; the others (and it again, at last) entirely.
            let found = if step == 0 {
                find_in(&self.chapter, &needle, Some(from), forward)
            } else {
                self.book.chapter(index).ok().and_then(|chapter| find_in(&chapter, &needle, None, forward))
            };
            if let Some((start, end)) = found {
                let start = Locator { chapter: index, position: start };
                if index == self.chapter_index {
                    self.show_locator(start, false);
                } else {
                    self.jump(start, false);
                }
                self.select_found(start, end);
                return true;
            }
        }
        false
    }

    /// Whether a place found is the one selected now. (Not to be told
    /// from [`Session::selection`], which is widened to whole words.)
    pub fn is_at(&self, found: &Found) -> bool {
        self.selected_in == found.start.chapter && self.selection == Some((found.start.position, found.end))
    }

    fn select_found(&mut self, start: Locator, end: Position) {
        self.held = None;
        self.selection = Some((start.position, end));
        self.selected_in = start.chapter;
        self.show_what_was_found();
    }

    /// Every place in a chapter where text stands, in reading order, but
    /// no more than `most`: for a list of them, made chapter by chapter.
    pub fn find_all(&self, chapter: usize, query: &str, most: usize) -> Vec<Found> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        if chapter == self.chapter_index {
            return search::find_all(&self.chapter, chapter, &needle, most);
        }
        self.book
            .chapter(chapter)
            .map_or_else(|_| Vec::new(), |c| search::find_all(&c, chapter, &needle, most))
    }

    /// Go to a place found by [`Session::find_all`] and select what
    /// stands there; [`Session::find`] goes on from it, and "back"
    /// returns.
    pub fn go_to_found(&mut self, found: &Found) -> bool {
        let went = self.jump(found.start, false);
        if went {
            self.select_found(found.start, found.end);
        }
        went
    }

    /// Highlight a part of the text of a fixed page, `quote` being that
    /// text. `None` if the book has no fixed pages, or nothing is in it.
    pub fn highlight_stretch(
        &mut self,
        stretch: Stretch,
        color: HighlightColor,
        quote: String,
    ) -> io::Result<Option<AnnotationId>> {
        let Some(source) = self.book.pages() else { return Ok(None) };
        let (chapter, start, end) = stretch.range(source);
        self.add_highlight(chapter, start, end, color, quote)
    }

    /// Highlight a passage given outright.
    pub(crate) fn add_highlight(
        &mut self,
        chapter: usize,
        start: Position,
        end: Position,
        color: HighlightColor,
        quote: String,
    ) -> io::Result<Option<AnnotationId>> {
        self.annotations.add(chapter, start, end, color, quote)
    }

    pub fn annotations(&self) -> &Annotations {
        &self.annotations
    }

    /// The highlight under a point of the view, if any.
    pub fn annotation_at(&self, x: f32, y: f32) -> Option<&Annotation> {
        let (page, x, y) = self.page_under(x, y)?;
        // One hit test finds the text position under the point; only the
        // highlights around that position are then measured. This runs on
        // every pointer move, so it must not measure all of them.
        let position = page.position_at(x, y, &self.chapter, &*self.fonts)?;
        let near = self
            .annotations
            .in_chapter(self.chapter_index)
            .filter(|a| !a.is_bookmark() && a.start <= position && position <= a.end);
        // Later (inner) highlights are painted on top, so the last match wins.
        near.filter(|a| {
            page.range_rects(a.start, a.end, &self.chapter, &*self.fonts)
                .iter()
                .any(|rect| rect.contains(x, y))
        })
        .last()
    }

    // ----- Bookmarks -------------------------------------------------------

    /// The bookmark on the page (or spread) in view, if there is one.
    pub fn bookmark_in_view(&self) -> Option<AnnotationId> {
        let placed = self.placed();
        let shown = match (placed.first(), placed.last()) {
            (Some((first, _)), Some((last, _))) => *first..last + 1,
            _ => self.page..self.page + 1,
        };
        self.annotations
            .in_chapter(self.chapter_index)
            .find(|a| a.is_bookmark() && shown.contains(&self.layout.page_at(a.start)))
            .map(|a| a.id)
    }

    /// Bookmark the page in view, or remove the bookmark it has. Returns
    /// whether the page is bookmarked afterwards.
    pub fn toggle_bookmark(&mut self) -> io::Result<bool> {
        if let Some(id) = self.bookmark_in_view() {
            return self.annotations.remove(id).map(|_| false);
        }
        let Some(page) = self.layout.pages.get(self.page) else {
            return Ok(false);
        };
        // Label it with the first words of the page.
        let end = match self.layout.pages.get(self.page + 1) {
            Some(next) => next.start,
            None => Position { block: u32::MAX, inline: 0, byte: 0 },
        };
        let text = self.chapter.text_between(page.start, end);
        let mut label = String::new();
        for word in text.split_whitespace() {
            if label.len() + word.len() > BOOKMARK_LABEL_BYTES {
                break;
            }
            if !label.is_empty() {
                label.push(' ');
            }
            label.push_str(word);
        }
        self.annotations.add_bookmark(self.chapter_index, page.start, label).map(|_| true)
    }

    /// The bookmark on one of the fixed pages `first..=last`: those in
    /// view, which the front end that shows them knows. (The layout here
    /// can have several of them on one page of its own.)
    pub fn bookmark_on_pages(&self, first: usize, last: usize) -> Option<AnnotationId> {
        let source = self.book.pages()?;
        let page = |a: &Annotation| source.page_at(&Locator { chapter: a.chapter, position: a.start });
        self.annotations.iter().find(|a| a.is_bookmark() && (first..=last).contains(&page(a))).map(|a| a.id)
    }

    /// Bookmark the first of the fixed pages in view, or remove the
    /// bookmark on one of them. Returns whether there is one afterwards.
    pub fn toggle_bookmark_on_pages(&mut self, first: usize, last: usize) -> io::Result<bool> {
        if let Some(id) = self.bookmark_on_pages(first, last) {
            return self.annotations.remove(id).map(|_| false);
        }
        let Some(source) = self.book.pages() else { return Ok(false) };
        let at = source.locator(first);
        self.annotations.add_bookmark(at.chapter, at.position, String::new()).map(|_| true)
    }

    pub fn set_note(&mut self, id: AnnotationId, note: &str) -> io::Result<bool> {
        self.annotations.set_note(id, note)
    }

    pub fn set_highlight_color(&mut self, id: AnnotationId, color: HighlightColor) -> io::Result<bool> {
        self.annotations.set_color(id, color)
    }

    pub fn remove_annotation(&mut self, id: AnnotationId) -> io::Result<bool> {
        self.annotations.remove(id)
    }

    /// Jump to an annotation (remembering the current place for "back").
    pub fn go_to_annotation(&mut self, id: AnnotationId) -> bool {
        match self.annotations.get(id).map(|a| Locator { chapter: a.chapter, position: a.start }) {
            Some(locator) => self.go_to_locator(locator),
            None => false,
        }
    }

    // ----- Internals -------------------------------------------------------

    fn load_chapter(&mut self, index: usize) {
        self.fetch_chapter(index);
        self.layout();
        self.show_page(0);
    }

    fn read_chapter(&self, index: usize) -> Chapter {
        match self.book.chapter(index) {
            Ok(chapter) => chapter,
            // A damaged chapter should not stop the reader from reaching
            // the rest of the book: show the problem in its place.
            Err(error) => notice(&say::broken_section(explain(&error))),
        }
    }

    /// Read a chapter's content; it still has to be laid out.
    fn fetch_chapter(&mut self, index: usize) {
        self.chapter = self.read_chapter(index);
        self.chapter_index = index;
        self.images.release_bitmaps();
        self.break_at = None;
        self.return_links.clear();
    }

    /// Make `page` current and take its first line as the reading position.
    fn show_page(&mut self, page: usize) {
        self.page = self.spread_start(page.min(self.layout.pages.len().saturating_sub(1)));
        self.anchor = self.layout.pages.get(self.page).map(|page| page.start).unwrap_or_default();
        self.settle_at_the_line();
    }

    /// Lay the chapter out again and show the page holding the reading
    /// position.
    fn reflow(&mut self) {
        // The lines are different now; the page that holds the reading
        // position is found among the chapter's own pages again.
        self.break_at = None;
        self.page_map.clear();
        // (What is laid out of the chapter after this one was laid out for another look.)
        self.after = None;
        self.layout();
        self.page = self.spread_start(self.layout.page_at(self.anchor));
    }

    /// The first page of the spread that `page` is on: spreads always
    /// start on an even page, so a chapter pairs its pages the same way
    /// however it was entered. After scrolling by lines the pages are
    /// counted from the line scrolled to, and so are the pairs: the
    /// page that begins with it is a left one.
    fn spread_start(&self, page: usize) -> usize {
        let shown = self.pages_shown();
        let first_left = self.break_at.map_or(0, |line| self.layout.page_at(line)) % shown;
        page.saturating_sub((page + shown - first_left) % shown)
    }

    fn layout_config(&self, break_at: Option<Position>) -> LayoutConfig {
        let page = self.spread().first;
        LayoutConfig {
            width: page.w,
            height: page.h,
            base_px: self.settings.font_px,
            line_height: self.settings.line_height,
            break_at,
        }
    }

    fn layout(&mut self) {
        let config = self.layout_config(self.break_at);
        let sizes = self.images.sizes(&*self.book);
        self.layout = layout_chapter(&self.chapter, &config, &*self.fonts, &sizes, &*self.hyphenator);
        // Pages counted from a line scrolled to are not the chapter's own.
        if self.break_at.is_none() {
            self.page_map.record(self.chapter_index, &self.layout, self.book.toc());
        }
    }
}

/// The text that carries a link, as a range of its chapter.
fn link_text(chapter: &Chapter, link: LinkId) -> Option<(Position, Position)> {
    chapter.blocks.iter().enumerate().find_map(|(block, content)| {
        let Block::Paragraph(paragraph) = content else {
            return None;
        };
        paragraph.inlines.iter().enumerate().find_map(|(inline, item)| match item {
            Inline::Text(run) if run.link == Some(link) => {
                let at = |byte| Position { block: block as u32, inline: inline as u32, byte };
                Some((at(0), at(run.text.len() as u32)))
            }
            _ => None,
        })
    })
}

/// Whether a link of a chapter is a reference to a note: it leads to a
/// named place in the book, and its text is short, as a note's number
/// or mark is.
fn is_reference(chapter: &Chapter, link: LinkId) -> bool {
    let Some(LinkTarget::Internal(Target { anchor: Some(_), .. })) = chapter.link(link) else {
        return false;
    };
    let text = link_text(chapter, link).and_then(|(start, _)| run_text(chapter, start));
    text.is_some_and(note::is_reference)
}

/// The text of the run a position points into.
fn run_text(chapter: &Chapter, position: Position) -> Option<&str> {
    match chapter.blocks.get(position.block as usize)? {
        Block::Paragraph(paragraph) => match paragraph.inlines.get(position.inline as usize)? {
            Inline::Text(run) => Some(&run.text),
            _ => None,
        },
        Block::Rule => None,
    }
}

/// The range from `a` to `b` in reading order, widened to whole words:
/// nobody wants half of one. `None` if the two are the same place.
pub(crate) fn whole_words(chapter: &Chapter, a: Position, b: Position) -> Option<(Position, Position)> {
    if a == b {
        return None;
    }
    let (mut start, mut end) = (a.min(b), a.max(b));
    if let Some(text) = run_text(chapter, start) {
        let (before, after) = text.split_at_checked(start.byte as usize).unwrap_or((text, ""));
        if after.starts_with(char::is_alphanumeric) {
            let word =
                before.chars().rev().take_while(|c| c.is_alphanumeric()).map(char::len_utf8).sum::<usize>();
            start.byte -= word as u32;
        }
    }
    if let Some(text) = run_text(chapter, end) {
        let (before, after) = text.split_at_checked(end.byte as usize).unwrap_or((text, ""));
        if before.ends_with(char::is_alphanumeric) {
            let word = after.chars().take_while(|c| c.is_alphanumeric()).map(char::len_utf8).sum::<usize>();
            end.byte += word as u32;
        }
    }
    Some((start, end))
}

/// The word a position is in or at the end of, as a range. `None` if
/// there is no word there.
pub(crate) fn word_at(chapter: &Chapter, at: Position) -> Option<(Position, Position)> {
    let text = run_text(chapter, at)?;
    let (before, after) = text.split_at_checked(at.byte as usize).unwrap_or((text, ""));
    let letters = |c: &char| c.is_alphanumeric();
    let place = |byte: usize| Position { byte: byte as u32, ..at };
    let back: usize = before.chars().rev().take_while(letters).map(char::len_utf8).sum();
    let on: usize = after.chars().take_while(letters).map(char::len_utf8).sum();
    if back + on > 0 {
        return Some((place(before.len() - back), place(before.len() + on)));
    }
    // Beside a word - on the space after it, or its full stop - the nearer
    // word is meant.
    let near = |c: &(usize, (usize, char))| c.1 .1.is_alphanumeric();
    let last = before.char_indices().rev().enumerate().take(BESIDE_A_WORD + 1).find(near);
    let next = after.char_indices().enumerate().take(BESIDE_A_WORD + 1).find(near);
    let beside = match (last, next) {
        (Some((far, (byte, c))), next) if next.is_none_or(|(on, _)| far <= on) => byte + c.len_utf8(),
        (_, next) => before.len() + next?.1 .0,
    };
    word_at(chapter, place(beside))
}

/// How far to the side of a word a finger may be to mean it, in sizes of
/// the text.
const NEAR_A_WORD: f32 = 1.5;
/// So many characters from a word a finger is still on it.
pub(crate) const BESIDE_A_WORD: usize = 3;

/// A one-paragraph chapter carrying a message for the reader.
fn notice(message: &str) -> Chapter {
    let run = TextRun { text: message.to_owned(), style: Default::default(), link: None };
    let paragraph = Paragraph { style: Default::default(), inlines: vec![Inline::Text(run)] };
    Chapter { blocks: vec![Block::Paragraph(paragraph)], links: Vec::new() }
}
