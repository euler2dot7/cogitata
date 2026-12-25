//! One open book, as the app has it in hand.
//!
//! This is all the Java side can do with a book, in plain words: turn the
//! page, go somewhere, look for words, mark, paint what is in view. It
//! holds no screen and knows no touch; what comes in are points and
//! numbers, what goes out are pixels and facts as text. The rules are the
//! session's (`cogitata_engine::Session`), so they are the desktop's.

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::ThreadId;

use cogitata_annotations::{AnnotationId, Annotations, Exporter, FileStore, HighlightColor, MemoryStore};
use cogitata_engine::{explain, Activation, Session};
use cogitata_fonts::{Family, FontBackend, FontNames, FontSet, Recast};
use cogitata_locale::{say, Text};
use cogitata_model::paged::page_of_key;
use cogitata_model::{BookError, Locator, PageSource, Position, Target, TocEntry};
use cogitata_render::{Canvas, Color, Theme};

use crate::book;
use crate::fonts::DeviceFonts;
use crate::view::View;
use crate::wire::{record, records};

/// What an action led to: what the app does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to show for it.
    Nothing,
    /// The page looks different: paint it.
    Changed,
    /// A link leads out of the book, to [`Reading::address`].
    Outside,
    /// Pages are still being counted: ask again when there is time.
    More,
    /// A highlight is at the point: this one.
    Mark(u64),
}

impl Outcome {
    /// As one number: the kind in the lowest byte, a mark above it.
    pub fn code(self) -> i64 {
        match self {
            Outcome::Nothing => 0,
            Outcome::Changed => 1,
            Outcome::Outside => 2,
            Outcome::More => 3,
            Outcome::Mark(id) => 4 | ((id as i64) << 8),
        }
    }
}

/// What the app can ask for, by the numbers it sends.
pub mod ask {
    pub const NEXT: i32 = 1;
    pub const PREVIOUS: i32 = 2;
    pub const TAP: i32 = 3;
    pub const BACK: i32 = 4;
    /// To a share of the book: `x` is 0 to 1.
    pub const SLIDE: i32 = 5;
    /// To an entry of the contents: `id` is its number, depth first.
    pub const CONTENTS: i32 = 6;
    pub const BOOKMARK: i32 = 7;
    /// To a bookmark or a highlight.
    pub const TO_MARK: i32 = 8;
    pub const REMOVE_MARK: i32 = 9;
    /// Count the pages of one more chapter.
    pub const COUNT: i32 = 10;
    /// To a page by its number, from 1: `id`.
    pub const PAGE: i32 = 11;
    pub const SELECT_WORD: i32 = 12;
    pub const SELECT_TO: i32 = 13;
    pub const DESELECT: i32 = 14;
    /// Highlight the selection: `id` is the colour, 0 to 3.
    pub const HIGHLIGHT: i32 = 15;
    /// Another colour for a highlight: `x` is the colour.
    pub const RECOLOUR: i32 = 16;
}

/// Which list or text is asked for.
pub mod which {
    pub const CONTENTS: i32 = 0;
    pub const BOOKMARKS: i32 = 1;
    pub const HIGHLIGHTS: i32 = 2;

    pub const SELECTED: i32 = 0;
    pub const ADDRESS: i32 = 1;
    pub const NOTES_FILE: i32 = 2;
    pub const NOTE: i32 = 3;
}

/// Why a book was not opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// 0: it cannot be read; 1: it wants a password; 2: the password
    /// given is not the one.
    pub kind: u8,
    /// For the reader, in the language spoken.
    pub words: String,
}

impl Refusal {
    fn of(error: &BookError) -> Self {
        let kind = match error {
            BookError::Locked { tried: false } => 1,
            BookError::Locked { tried: true } => 2,
            _ => 0,
        };
        // The desktop's words for a locked book go on to name an option of
        // its command line; a phone has none, and asks for the password.
        let words = explain(error);
        let words =
            if kind == 1 { words.split([':', '：']).next().unwrap_or_default().to_owned() } else { words };
        Self { kind, words }
    }
}

pub struct Reading {
    session: Session,
    /// The fonts as they are; the session has them dressed for the
    /// typeface chosen.
    fonts: Rc<dyn FontBackend>,
    view: View,
    /// The file's name, for a book that has no title.
    name: String,
    /// Something to tell the reader once.
    notice: Option<String>,
    /// Where the link tapped last leads, outside the book.
    address: Option<String>,
    /// The thread that opened the book: the only one to use it.
    owner: ThreadId,
    /// A fault was caught while it was used: it is not used again.
    broken: bool,
}

impl std::fmt::Debug for Reading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reading").field("name", &self.name).field("view", &self.view).finish_non_exhaustive()
    }
}

impl Reading {
    /// Open the book in `path`, which the reader knows as `name`, for a
    /// view; at `place` if it was read before. Its marks are kept in
    /// `notes`.
    pub fn open(
        path: &Path,
        name: &str,
        notes: Option<&Path>,
        view: View,
        place: Option<Locator>,
        password: &str,
    ) -> Result<Self, Refusal> {
        let book = book::open(path, name, password).map_err(|error| Refusal::of(&error))?;
        let fixed = book.pages().is_some();
        let fonts: Rc<dyn FontBackend> = Rc::new(FontSet::new(DeviceFonts::system(), FontNames::default()));
        // Marks that cannot be read are not a reason to refuse the book.
        let kept = notes.and_then(|file| Annotations::load(Box::new(FileStore::new(file, name))).ok());
        let annotations = kept.unwrap_or_else(|| Annotations::empty(Box::new(MemoryStore::default())));
        let language = book.metadata().language.clone().unwrap_or_default();
        let size = (view.width, view.height);
        let mut session = Session::open(book, dressed(&fonts, &view), view.settings(fixed), size, place)
            .with_annotations(annotations);
        if let Some(hyphenator) = cogitata_hyphen::for_language(&language) {
            session = session.with_hyphenator(hyphenator);
        }
        Ok(Self {
            session,
            fonts,
            view,
            name: name.to_owned(),
            notice: None,
            address: None,
            owner: std::thread::current().id(),
            broken: false,
        })
    }

    /// Whether the book may be used here and now: by the thread that
    /// opened it, and only while no fault was caught in it.
    pub fn is_usable(&self) -> bool {
        !self.broken && std::thread::current().id() == self.owner
    }

    /// A fault was caught while the book was used: what it holds may be
    /// half done, so it is not used again.
    pub fn give_up(&mut self) {
        self.broken = true;
    }

    fn pages(&self) -> Option<&dyn PageSource> {
        self.session.book().pages()
    }

    /// The first of the fixed pages in view, and how many are.
    fn pages_in_view(&self) -> Option<(usize, usize)> {
        let pages = self.pages()?;
        let first = pages.page_at(&self.session.locator());
        let shown = self.session.page_info().shown.clamp(1, 2);
        Some((first, shown.min(pages.page_count().saturating_sub(first)).max(1)))
    }

    /// The view changed its size, or the reader chose another look.
    pub fn set_view(&mut self, view: View) {
        let fixed = self.pages().is_some();
        if view.typeface != self.view.typeface {
            self.session.set_fonts(dressed(&self.fonts, &view));
        }
        if (view.width, view.height) != (self.view.width, self.view.height) {
            self.session.resize(view.width, view.height);
        }
        self.session.set_settings(view.settings(fixed));
        self.view = view;
    }

    // ----- Painting ---------------------------------------------------------

    /// Paint what is in view into `pixels` (`0x00RRGGBB`), which must be
    /// of the size of the view.
    pub fn paint(&mut self, pixels: &mut [u32], width: u32, height: u32) -> bool {
        if (width, height) != (self.view.width, self.view.height) {
            return false;
        }
        let Some(mut canvas) = Canvas::new(pixels, width, height) else { return false };
        match self.pages_in_view() {
            Some((first, shown)) => self.paint_fixed(&mut canvas, first, shown),
            None => self.session.paint(&mut canvas),
        }
        true
    }

    /// Where the fixed pages in view are painted, each as large as its
    /// part of the view lets it be; two meet in the middle like the pages
    /// of an open book. For each: its number, left, top, width, height.
    fn fitted(&self, first: usize, shown: usize) -> Vec<(usize, i32, i32, u32, u32)> {
        let Some(pages) = self.pages() else { return Vec::new() };
        let (left, top, width, height) = self.view.page_area();
        let slot = width / shown as f32;
        let mut places = Vec::new();
        for number in 0..shown {
            let page = first + number;
            let Some((page_width, page_height)) = pages.page_size(page) else { continue };
            let scale = (slot / page_width).min(height / page_height);
            let (w, h) = ((page_width * scale).floor().max(1.0), (page_height * scale).floor().max(1.0));
            let x = match (shown, number) {
                (1, _) => left + (slot - w) / 2.0,
                (_, 0) => left + slot - w,
                _ => left + slot,
            };
            places.push((page, x as i32, (top + (height - h) / 2.0) as i32, w as u32, h as u32));
        }
        places
    }

    fn paint_fixed(&self, canvas: &mut Canvas<'_>, first: usize, shown: usize) {
        let theme = self.view.theme();
        canvas.clear(theme.background);
        let Some(pages) = self.pages() else { return };
        for (page, x, y, w, h) in self.fitted(first, shown) {
            match pages.draw_page(page, w, h) {
                Some(rgb) => draw_printed(canvas, &rgb, (x, y), (w, h), &theme),
                None => canvas.fill_rect(x, y, w, h, paper(&theme)),
            }
        }
    }

    /// One fixed page alone, as large as `width` x `height`: for a
    /// reader who wants it larger than the view.
    pub fn paint_page(&self, page: usize, pixels: &mut [u32], width: u32, height: u32) -> bool {
        let theme = self.view.theme();
        let Some(mut canvas) = Canvas::new(pixels, width, height) else { return false };
        let Some(rgb) = self.pages().and_then(|pages| pages.draw_page(page, width, height)) else {
            return false;
        };
        draw_printed(&mut canvas, &rgb, (0, 0), (width, height), &theme);
        true
    }

    // ----- Doing ------------------------------------------------------------

    pub fn act(&mut self, what: i32, x: f32, y: f32, id: i64) -> Outcome {
        let changed = |changed: bool| if changed { Outcome::Changed } else { Outcome::Nothing };
        let mark = AnnotationId(id.max(0) as u64);
        match what {
            ask::NEXT => changed(self.session.next_page()),
            ask::PREVIOUS => changed(self.session.prev_page()),
            ask::TAP => self.tap(x, y),
            ask::BACK => changed(self.session.back()),
            ask::SLIDE => changed(self.slide(x)),
            ask::CONTENTS => changed(self.go_to_entry(id.max(0) as usize)),
            ask::BOOKMARK => changed(self.bookmark()),
            ask::TO_MARK => changed(self.session.go_to_annotation(mark)),
            ask::REMOVE_MARK => {
                let removed = self.session.remove_annotation(mark);
                changed(self.kept(removed).unwrap_or(false))
            }
            ask::COUNT => {
                if self.pages().is_none() && self.session.count_pages() {
                    Outcome::More
                } else {
                    Outcome::Nothing
                }
            }
            ask::PAGE => changed(self.go_to_page(id.max(1) as usize - 1)),
            ask::SELECT_WORD => changed(self.session.select_word(x, y)),
            ask::SELECT_TO => changed(self.session.extend_selection(x, y)),
            ask::DESELECT => {
                let selected = self.session.selection().is_some();
                self.session.clear_selection();
                changed(selected)
            }
            ask::HIGHLIGHT => {
                // The new highlight is told, for a note to be written on it.
                let made = self.session.highlight_selection(colour(id));
                self.kept(made).flatten().map_or(Outcome::Nothing, |made| Outcome::Mark(made.0))
            }
            ask::RECOLOUR => {
                let set = self.session.set_highlight_color(mark, colour(x as i64));
                changed(self.kept(set).unwrap_or(false))
            }
            _ => Outcome::Nothing,
        }
    }

    /// A finger came down and up at a point: what is there, in the order
    /// a reader would expect.
    fn tap(&mut self, x: f32, y: f32) -> Outcome {
        if self.session.selection().is_some() {
            self.session.clear_selection();
            return Outcome::Changed;
        }
        if let Some(id) =
            self.session.annotation_at(x, y).filter(|mark| !mark.is_bookmark()).map(|mark| mark.id)
        {
            return Outcome::Mark(id.0);
        }
        match self.session.activate(x, y) {
            Activation::Navigated => Outcome::Changed,
            Activation::External(address) => {
                self.address = Some(address);
                Outcome::Outside
            }
            Activation::Nothing => Outcome::Nothing,
        }
    }

    /// Say what went wrong with keeping the marks, if anything did.
    fn kept<T>(&mut self, done: io::Result<T>) -> Option<T> {
        match done {
            Ok(done) => Some(done),
            Err(error) => {
                self.notice = Some(say::cannot_save(cogitata_locale::trouble(&error)));
                None
            }
        }
    }

    fn bookmark(&mut self) -> bool {
        let toggled = match self.pages_in_view() {
            Some((first, shown)) => self.session.toggle_bookmark_on_pages(first, first + shown - 1),
            None => self.session.toggle_bookmark(),
        };
        self.kept(toggled).is_some()
    }

    fn go_to_page(&mut self, page: usize) -> bool {
        match self.pages().map(|pages| (pages.page_count(), pages.locator(page))) {
            Some((count, place)) => page < count && self.session.go_to_locator(place),
            None => self.session.go_to_book_page(page),
        }
    }

    /// To a share of the book, as a slider gives it.
    fn slide(&mut self, share: f32) -> bool {
        let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
        let count = match self.pages() {
            Some(pages) => pages.page_count(),
            None if self.session.pages_counted() => self.session.book_pages().count,
            None => return self.session.go_to_fraction(share),
        };
        self.go_to_page((share * count.saturating_sub(1) as f32).round() as usize)
    }

    fn go_to_entry(&mut self, number: usize) -> bool {
        let mut targets = Vec::new();
        TocEntry::walk(self.session.toc(), &mut |_, entry| targets.push(&entry.target));
        match targets.get(number).map(|&target| target.clone()) {
            Some(target) => self.session.go_to(&target),
            None => false,
        }
    }

    /// Look for words, on from where the reader is, or back.
    pub fn find(&mut self, words: &str, forward: bool) -> bool {
        let found = self.session.find(words, forward);
        if !found && !words.trim().is_empty() {
            self.notice = Some(say::not_found(words.trim()));
        }
        found
    }

    pub fn set_note(&mut self, id: u64, note: &str) -> bool {
        let set = self.session.set_note(AnnotationId(id), note);
        self.kept(set).unwrap_or(false)
    }

    // ----- Telling ----------------------------------------------------------

    /// What the book is called: by itself, or by its file.
    pub fn title(&self) -> String {
        match self.session.metadata().title.trim() {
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
    /// one record. The notice in it is told once: it is gone after.
    pub fn state(&mut self) -> String {
        let info = self.session.page_info();
        let place = self.session.locator();
        let (label, share, count, first, shape) = match self.pages_in_view() {
            Some((first, shown)) => {
                let pages = self.pages();
                let count = pages.map_or(0, PageSource::page_count);
                let label = match shown {
                    1 => format!("{} / {count}", first + 1),
                    _ => format!("{}\u{2013}{} / {count}", first + 1, first + shown),
                };
                // Where the page is in the view, when it is alone there:
                // the app can then show it larger.
                let shape = match self.fitted(first, shown)[..] {
                    [(page, x, y, w, h)] => format!("{page} {x} {y} {w} {h}"),
                    _ => String::new(),
                };
                let share = first as f32 / count.saturating_sub(1).max(1) as f32;
                (label, share, count, first, shape)
            }
            None => {
                let pages = self.session.book_pages();
                let share = match pages.exact {
                    true => pages.first as f32 / pages.count.saturating_sub(1).max(1) as f32,
                    false => info.progress,
                };
                (pages.to_string(), share, pages.count, pages.first, String::new())
            }
        };
        let bookmarked = match self.pages_in_view() {
            Some((first, shown)) => self.session.bookmark_on_pages(first, first + shown - 1).is_some(),
            None => self.session.bookmark_in_view().is_some(),
        };
        let fixed = self.pages().is_some();
        let flags = [
            self.session.can_go_back(),
            bookmarked,
            fixed,
            !fixed && !self.session.pages_counted(),
            self.session.selection().is_some(),
            info.shown > 1,
            !self.session.toc().is_empty(),
        ];
        let flags: u32 = flags.iter().enumerate().map(|(bit, &on)| u32::from(on) << bit).sum();
        let theme = self.view.theme();
        let colours = [theme.background, theme.text, theme.muted, theme.link, theme.selection]
            .map(|colour| (0xFF00_0000 | colour.to_pixel()).to_string())
            .join(" ");
        let position = place.position;
        record(&[
            label,
            share.clamp(0.0, 1.0).to_string(),
            self.session.section_title().unwrap_or_default().to_owned(),
            flags.to_string(),
            format!("{} {} {} {}", place.chapter, position.block, position.inline, position.byte),
            self.notice.take().unwrap_or_default(),
            colours,
            self.title(),
            self.session.metadata().authors.join(", "),
            count.to_string(),
            first.to_string(),
            shape,
        ])
    }

    /// The contents, the bookmarks or the highlights, a record for each.
    pub fn list(&self, which: i32) -> String {
        match which {
            which::CONTENTS => {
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
            which::BOOKMARKS | which::HIGHLIGHTS => {
                let marks = self.session.annotations().iter();
                let wanted = marks.filter(|mark| mark.is_bookmark() == (which == which::BOOKMARKS));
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
            _ => String::new(),
        }
    }

    /// A text the app asks for by its number.
    pub fn text(&mut self, which: i32, id: u64) -> String {
        match which {
            which::SELECTED => self.session.selected_text().unwrap_or_default(),
            which::ADDRESS => self.address.clone().unwrap_or_default(),
            which::NOTES_FILE => self.notes_file().unwrap_or_default(),
            which::NOTE => {
                self.session.annotations().get(AnnotationId(id)).map_or(String::new(), |m| m.note.clone())
            }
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

/// Paint the first page of a book small, as a picture to know it by in a
/// list. `false` if the file is no book that can be read.
pub fn cover(path: &Path, name: &str, pixels: &mut [u32], width: u32, height: u32) -> bool {
    // A page as a phone shows it, made small: 360 points across.
    let line = format!("{width} {height} {} 0 18 0 0 0 0 0 0 0", width as f32 / 360.0);
    let Some(view) = View::parse(&line) else { return false };
    let Ok(mut reading) = Reading::open(path, name, None, view, None, "") else { return false };
    reading.paint(pixels, width, height)
}

/// The texts of the interface, in the language spoken, in the order the
/// app numbers them (`T.java`). A text that goes on in a second line for
/// the desktop's keys is cut at its first: a phone has no such keys.
pub fn texts() -> String {
    const ALL: [Text; 39] = [
        say::OPEN_A_BOOK,
        say::RECENTLY_READ,
        say::NO_RECENT_BOOKS,
        say::CONTENTS,
        say::BOOKMARKS,
        say::HIGHLIGHTS,
        say::NO_CONTENTS,
        say::NO_BOOKMARKS,
        say::NO_HIGHLIGHTS,
        say::SEARCH,
        say::APPEARANCE,
        say::LOOK_THEME,
        say::THEME_LIGHT,
        say::THEME_SEPIA,
        say::THEME_DARK,
        say::LOOK_TEXT_SIZE,
        say::LOOK_FONT,
        say::FONT_SERIF,
        say::FONT_SANS,
        say::LOOK_LINE_SPACING,
        say::LOOK_MARGINS,
        say::MARGINS_NARROW,
        say::MARGINS_MEDIUM,
        say::MARGINS_WIDE,
        say::BACK,
        say::GO_TO_PAGE,
        say::BOOKMARK_THIS_PAGE,
        say::REMOVE_BOOKMARK,
        say::COPY,
        say::HIGHLIGHT,
        say::WRITE_NOTE,
        say::EDIT_NOTE,
        say::REMOVE_HIGHLIGHT,
        say::SEARCH_FOR_THIS,
        say::EXPORT_NOTES,
        say::NOTHING_TO_EXPORT,
        say::BOOK_WRONG_PASSWORD,
        say::MISSING,
        say::REMOVE_FROM_LIST,
    ];
    records(ALL.iter().map(|text| text.text().lines().next().unwrap_or_default().to_owned()))
}

/// How long ago, in words.
pub fn ago(seconds: u64) -> String {
    let seconds = usize::try_from(seconds).unwrap_or(usize::MAX);
    let (hours, days) = (seconds / 3_600, seconds / 86_400);
    match (hours, days) {
        (0, _) => say::JUST_NOW.into(),
        (_, 0) => say::hours_ago(hours),
        (_, 1) => say::YESTERDAY.into(),
        (_, 2..=13) => say::days_ago(days),
        (_, 14..=59) => say::weeks_ago(days / 7),
        (_, 60..=729) => say::months_ago(days / 30),
        _ => say::years_ago(days / 365),
    }
}

/// The fonts as the typeface chosen has them.
fn dressed(fonts: &Rc<dyn FontBackend>, view: &View) -> Rc<dyn FontBackend> {
    match view.typeface {
        0 => Rc::clone(fonts),
        _ => Rc::new(Recast::new(Rc::clone(fonts), Family::Serif, Family::Sans)),
    }
}

fn colour(number: i64) -> HighlightColor {
    HighlightColor::ALL[number.clamp(0, 3) as usize]
}

/// The fixed page an entry of the contents leads to, from 0.
fn fixed_page_of(pages: &dyn PageSource, target: &Target) -> usize {
    let named = target.anchor.as_deref().and_then(|key| page_of_key(key, pages.page_count()));
    named
        .unwrap_or_else(|| pages.page_at(&Locator { chapter: target.chapter, position: Position::default() }))
}

/// The colour of an empty page in a theme.
fn paper(theme: &Theme) -> Color {
    let [r, g, b] = theme.printed([255, 255, 255]);
    Color(r, g, b)
}

/// Put a drawn page (three bytes a point) on the canvas in the colours of
/// a theme.
fn draw_printed(
    canvas: &mut Canvas<'_>,
    rgb: &[u8],
    (x, y): (i32, i32),
    (width, height): (u32, u32),
    theme: &Theme,
) {
    if rgb.len() != width as usize * height as usize * 3 {
        return canvas.fill_rect(x, y, width, height, paper(theme));
    }
    let themed = |point: &[u8; 3]| {
        let [r, g, b] = theme.printed(*point);
        Color(r, g, b).to_pixel()
    };
    let pixels: Vec<u32> = rgb.as_chunks::<3>().0.iter().map(themed).collect();
    canvas.blit(&pixels, width, x, y);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{FIELD, RECORD};

    /// A small book in a file: two parts with a link between them, and
    /// notes without a heading.
    fn book(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("cogitata-android-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut text = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook xmlns:l=\"http://www.w3.org/1999/xlink\">\
             <description><title-info><book-title>A Small Book</book-title>\
             <author><first-name>Ann</first-name><last-name>Author</last-name></author><lang>en</lang>\
             </title-info></description><body>",
        );
        for part in ["One", "Two"] {
            text.push_str(&format!("<section><title><p>Part {part}</p></title>"));
            for paragraph in 0..60 {
                text.push_str(&format!(
                    "<p>Paragraph {paragraph} of part {part} has a remarkable word in it, and goes on for \
                     long enough to fill a line or two of a narrow page.</p>"
                ));
            }
            text.push_str("</section>");
        }
        text.push_str(
            "</body><body name=\"notes\"><section id=\"n1\"><p>A note.</p></section></body></FictionBook>",
        );
        std::fs::write(folder.join("book.fb2"), text).unwrap();
        folder
    }

    fn view() -> View {
        View::parse("360 640 1 0 18 0 1 0 0 0 0 0").unwrap()
    }

    fn fields(record: &str) -> Vec<String> {
        record.split(FIELD).map(str::to_owned).collect()
    }

    #[test]
    fn a_book_is_opened_read_and_marked() {
        let folder = book("read");
        let notes = folder.join("marks.tsv");
        let mut reading =
            Reading::open(&folder.join("book.fb2"), "book.fb2", Some(&notes), view(), None, "").unwrap();
        assert!(reading.is_usable());
        // What the app shows around the page.
        let state = fields(&reading.state());
        assert_eq!(state.len(), 12, "{state:?}");
        assert!(state[0].ends_with("1 / ") || state[0].contains("1 / "), "{:?}", state[0]);
        assert_eq!(
            (state[2].as_str(), state[7].as_str(), state[8].as_str()),
            ("Part One", "A Small Book", "Ann Author")
        );
        assert_eq!(state[4], "0 0 0 0", "at the start");
        let flags: u32 = state[3].parse().unwrap();
        assert_eq!(
            flags & 0b0100_0111,
            0b0100_0000,
            "has contents; no way back, no bookmark, not fixed pages"
        );
        let colours: Vec<u32> = state[6].split(' ').map(|c| c.parse().unwrap()).collect();
        assert_eq!(colours[0], 0xFFFB_FAF7, "the paper of the light theme, opaque");

        // It is painted in the theme's colours, and pages turn.
        let mut pixels = vec![0u32; 360 * 640];
        assert!(reading.paint(&mut pixels, 360, 640));
        assert_eq!(pixels[0], Theme::LIGHT.background.to_pixel());
        assert!(!reading.paint(&mut pixels, 100, 100), "not the size of the view");
        assert_eq!(reading.act(ask::NEXT, 0.0, 0.0, 0), Outcome::Changed);
        assert_ne!(fields(&reading.state())[4], "0 0 0 0");
        assert_eq!(reading.act(ask::PREVIOUS, 0.0, 0.0, 0), Outcome::Changed);
        assert_eq!(reading.act(ask::PREVIOUS, 0.0, 0.0, 0), Outcome::Nothing, "the first page");

        // The pages are counted piece by piece; then the numbers are exact.
        while reading.act(ask::COUNT, 0.0, 0.0, 0) == Outcome::More {}
        let state = fields(&reading.state());
        let count: usize = state[9].parse().unwrap();
        assert!(count > 4 && state[0] == format!("1 / {count}"), "{state:?}");

        // The contents: notes without a heading get a name here.
        let contents: Vec<Vec<String>> = reading.list(which::CONTENTS).split(RECORD).map(fields).collect();
        let titles: Vec<&str> = contents.iter().map(|row| row[3].as_str()).collect();
        assert_eq!(titles, ["Part One", "Part Two", "Notes"]);
        assert_eq!((contents[0][2].as_str(), contents[1][2].as_str()), ("1", "0"), "where the reader is");
        assert_eq!(reading.act(ask::CONTENTS, 0.0, 0.0, 1), Outcome::Changed);
        assert_eq!(fields(&reading.state())[2], "Part Two");
        assert_eq!(reading.act(ask::BACK, 0.0, 0.0, 0), Outcome::Changed);

        // The slider, a page by its number, and searching.
        assert_eq!(reading.act(ask::SLIDE, 1.0, 0.0, 0), Outcome::Changed);
        assert_eq!(fields(&reading.state())[0], format!("{count} / {count}"));
        assert_eq!(reading.act(ask::PAGE, 0.0, 0.0, 2), Outcome::Changed);
        assert_eq!(fields(&reading.state())[0], format!("2 / {count}"));
        assert!(reading.find("remarkable", true));
        assert_eq!(reading.text(which::SELECTED, 0), "remarkable");
        assert!(!reading.find("zebra", true));
        assert_eq!(fields(&reading.state())[5], "\u{201c}zebra\u{201d} not found");
        assert_eq!(fields(&reading.state())[5], "", "told once");

        // What was found is selected: it becomes a highlight with a note.
        assert!(reading.find("remarkable", true));
        assert!(matches!(reading.act(ask::HIGHLIGHT, 0.0, 0.0, 2), Outcome::Mark(_)));
        let marks: Vec<Vec<String>> = reading.list(which::HIGHLIGHTS).split(RECORD).map(fields).collect();
        assert_eq!((marks.len(), marks[0][2].as_str(), marks[0][3].as_str()), (1, "2", "remarkable"));
        let id: u64 = marks[0][0].parse().unwrap();
        assert!(reading.set_note(id, "Why remarkable?"));
        assert_eq!(reading.text(which::NOTE, id), "Why remarkable?");
        // A bookmark on the page, and both written out.
        assert_eq!(reading.act(ask::BOOKMARK, 0.0, 0.0, 0), Outcome::Changed);
        assert_eq!(fields(&reading.state())[3].parse::<u32>().unwrap() & 2, 2);
        assert_eq!(reading.list(which::BOOKMARKS).split(RECORD).count(), 1);
        let file = reading.text(which::NOTES_FILE, 0);
        assert!(
            file.starts_with("# A Small Book")
                && file.contains("Why remarkable?")
                && file.contains("## Bookmarks")
        );

        // They are kept: the book opened again has them, at the place given.
        let place = Locator { chapter: 1, position: Position::default() };
        let mut again =
            Reading::open(&folder.join("book.fb2"), "book.fb2", Some(&notes), view(), Some(place), "")
                .unwrap();
        assert_eq!(fields(&again.state())[2], "Part Two");
        assert_eq!(again.list(which::HIGHLIGHTS).split(RECORD).count(), 1);
        assert_eq!(again.act(ask::REMOVE_MARK, 0.0, 0.0, id as i64), Outcome::Changed);
        assert_eq!(again.list(which::HIGHLIGHTS), "");

        // Another look: the same place, another theme and size.
        again.set_view(View::parse("720 400 2 2 22 2 2 1 0 0 0 0").unwrap());
        let state = fields(&again.state());
        assert_eq!(state[2], "Part Two");
        assert_eq!(
            state[6].split(' ').next(),
            Some((0xFF00_0000u32 | Theme::DARK.background.to_pixel()).to_string().as_str())
        );
        let mut wide = vec![0u32; 720 * 400];
        assert!(again.paint(&mut wide, 720, 400));

        // The first page, small, for the list of books.
        let mut small = vec![0u32; 120 * 180];
        assert!(cover(&folder.join("book.fb2"), "book.fb2", &mut small, 120, 180));
        assert_eq!(small[0], Theme::LIGHT.background.to_pixel());
    }

    #[test]
    fn what_is_no_book_is_refused_in_words() {
        let folder = book("refused");
        std::fs::write(folder.join("empty.epub"), b"not a book").unwrap();
        let refused =
            Reading::open(&folder.join("empty.epub"), "empty.epub", None, view(), None, "").unwrap_err();
        assert_eq!(refused.kind, 0);
        assert!(refused.words.contains("damaged"), "{}", refused.words);
        let missing =
            Reading::open(&folder.join("none.pdf"), "none.pdf", None, view(), None, "").unwrap_err();
        assert!(missing.words.contains("no such file"), "{}", missing.words);
        let mut pixels = vec![0u32; 4];
        assert!(!cover(&folder.join("empty.epub"), "empty.epub", &mut pixels, 2, 2));
        // The texts of the interface are whole, one for each number the app has.
        assert_eq!(texts().split(RECORD).count(), 39);
        assert!(texts().starts_with("Open a book") && texts().contains("No bookmarks yet.\u{1e}"));
        assert_eq!((ago(30), ago(3 * 86_400)), ("just now".to_owned(), "3 days ago".to_owned()));
        assert_eq!(Outcome::Mark(7).code(), 4 | (7 << 8));
    }
}
