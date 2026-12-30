//! One open book, as the app has it in hand.
//!
//! This is all the Java side can do with a book, in plain words: turn the
//! page, go somewhere, look for words, mark, paint what is in view. It
//! holds no screen and knows no touch; what comes in are points and
//! numbers, what goes out are pixels and facts as text (`telling.rs`).
//! The rules are the engine's (`cogitata_engine`), so they are the
//! desktop's: `Session` for every book, `Paged` for those whose pages
//! are pictures (`pages.rs`).

use std::cell::Cell;
use std::io;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::ThreadId;

use cogitata_annotations::{AnnotationId, Annotations, FileStore, HighlightColor, MemoryStore};
use cogitata_engine::{explain, progress_marks, progress_read, Activation, Ahead, Excerpt, NoHyphenation};
use cogitata_engine::{ProgressLine, Results, Session};
use cogitata_fonts::{FontBackend, FontNames, FontSet};
use cogitata_locale::say;
use cogitata_model::{BookError, BookSource, LinkId, Locator, PageSource, TocEntry};
use cogitata_render::{Canvas, PixelOrder};

use crate::book;
use crate::drawer::{Drawer, Opener};
use crate::fonts::{dress, DeviceFonts};
use crate::pages::{Pages, Tapped};
use crate::view::View;
use crate::wire::{ask, came, refused};

/// What an action led to: what the app does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to show for it.
    Nothing,
    /// The page looks different: paint it.
    Changed,
    /// A link leads out of the book, to [`Reading::address`].
    Outside,
    /// There is more to do in a quiet moment: ask again when there is time.
    More,
    /// A highlight is at the point: this one.
    Mark(u64),
    /// A note of the book is ready to be shown where the reader is.
    Note,
    /// The list of the places found has grown, or is complete; and there
    /// may be more to do in a quiet moment.
    Found,
}

impl Outcome {
    /// As one number: the kind in the lowest byte (`wire::came`), a mark
    /// above it.
    pub fn code(self) -> i64 {
        let kind = match self {
            Outcome::Nothing => came::NOTHING,
            Outcome::Changed => came::CHANGED,
            Outcome::Outside => came::OUTSIDE,
            Outcome::More => came::MORE,
            Outcome::Mark(_) => came::MARK,
            Outcome::Note => came::NOTE,
            Outcome::Found => came::FOUND,
        };
        match self {
            Outcome::Mark(id) => i64::from(kind) | ((id as i64) << 8),
            _ => i64::from(kind),
        }
    }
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
            BookError::Locked { tried: false } => refused::WANTS_PASSWORD,
            BookError::Locked { tried: true } => refused::WRONG_PASSWORD,
            _ => refused::UNREADABLE,
        } as u8;
        // The desktop's words for a locked book go on to name an option of
        // its command line; a phone has none, and asks for the password.
        let words = explain(error);
        let words = if kind == refused::WANTS_PASSWORD as u8 {
            words.split([':', '：']).next().unwrap_or_default().to_owned()
        } else {
            words
        };
        Self { kind, words }
    }
}

/// The widest a note is shown, and what is left free at its sides, in
/// density-independent pixels; and the highest it is painted, in pixels.
const NOTE_WIDTH: f32 = 520.0;
const NOTE_EDGE: f32 = 22.0;
pub(crate) const NOTE_MOST: f32 = 6000.0;

pub struct Reading {
    pub(crate) session: Session,
    /// The fonts of the device, and the reader's own once they are asked
    /// for; the session has them dressed for the typeface chosen.
    fonts: Rc<dyn FontBackend>,
    own_fonts: Option<Rc<dyn FontBackend>>,
    /// The fonts the text is set in now.
    pub(crate) dressed: Rc<dyn FontBackend>,
    pub(crate) view: View,
    /// The language of the book, for its hyphenation.
    language: String,
    /// Words of that language can be broken at the ends of lines.
    breaks: bool,
    /// Shared with the book ([`book::Set`]): its text is set ragged.
    ragged: Rc<Cell<bool>>,
    /// A note of the book, laid out to be shown over the page, and the
    /// link that leads to it.
    pub(crate) note: Option<(Excerpt, LinkId)>,
    /// The pages of the book in the view, where they are pictures;
    /// `None` for a book of text, which the session lays out.
    pub(crate) fixed: Option<Pages>,
    /// The words that were looked for last, while they are found.
    sought: Option<String>,
    /// All the places where they stand, once the reader asked for the
    /// list: made in quiet moments ([`Reading::look_on`]).
    pub(crate) places: Option<Results>,
    /// Who draws those pages beside the reading, once one was wanted,
    /// and how the book is opened for it. Without the second, pages are
    /// drawn here, between what the reader asks for.
    drawer: Option<Drawer>,
    again: Option<Opener>,
    /// The reader last moved the pages under the finger: painting them
    /// waits for no page.
    moving: bool,
    /// How far the strip of scrolled text has been moved in all, in
    /// pixels: less than was asked where the book begins and ends.
    pub(crate) travel: f64,
    /// The pages of a book of text were all counted when last asked.
    counted: bool,
    /// The line along the foot of the view: how far the reader is, and
    /// where the chapters begin. It is the window's own.
    progress: ProgressLine,
    /// The file's name, for a book that has no title.
    pub(crate) name: String,
    /// What the file is called where it was opened, without its ending.
    pub(crate) stem: String,
    /// Something to tell the reader once.
    pub(crate) notice: Option<String>,
    /// Where the link tapped last leads, outside the book.
    pub(crate) address: Option<String>,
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
    /// `notes`. `as_text`: a PDF is read as text, not as its pages.
    pub fn open(
        path: &Path,
        name: &str,
        notes: Option<&Path>,
        view: View,
        place: Option<Locator>,
        password: &str,
        as_text: bool,
    ) -> Result<Self, Refusal> {
        let book = book::open(path, name, password, as_text).map_err(|error| Refusal::of(&error))?;
        // Marks that cannot be read are not a reason to refuse the book.
        let kept = notes.and_then(|file| Annotations::load(Box::new(FileStore::new(file, name))).ok());
        let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let mut reading = Self::of(book, name, &stem, kept, view, place);
        if reading.fixed.is_some() {
            let (path, name, password) = (path.to_owned(), name.to_owned(), password.to_owned());
            reading.draw_beside(Arc::new(move || book::open(&path, &name, &password, false).ok()));
        }
        Ok(reading)
    }

    /// A book that is open already, in a view.
    pub(crate) fn of(
        book: Box<dyn BookSource>,
        name: &str,
        stem: &str,
        marks: Option<Annotations>,
        view: View,
        place: Option<Locator>,
    ) -> Self {
        let fixed = book.pages().is_some();
        let language = book.metadata().language.clone().unwrap_or_default();
        let breaks = cogitata_hyphen::for_language(&language).is_some();
        let ragged = Rc::new(Cell::new(view.ragged(breaks)));
        let book: Box<dyn BookSource> = Box::new(book::Set::new(book, Rc::clone(&ragged)));
        let fonts: Rc<dyn FontBackend> = Rc::new(FontSet::new(DeviceFonts::system(), FontNames::default()));
        let annotations = marks.unwrap_or_else(|| Annotations::empty(Box::new(MemoryStore::default())));
        let size = (view.width, view.height);
        let mut own_fonts = None;
        let dressed = dress(&fonts, &mut own_fonts, view.typeface);
        let mut session = Session::open(book, Rc::clone(&dressed), view.settings(fixed), size, place)
            .with_annotations(annotations);
        if let Some(hyphenator) = cogitata_hyphen::for_language(&language).filter(|_| view.hyphens) {
            session = session.with_hyphenator(hyphenator);
        }
        // Text is scrolled if the reader wants it so; pages that are pictures move in their own way.
        session.set_scrolling(view.scroll && !fixed);
        Self {
            progress: ProgressLine::new(progress_marks(&session)),
            fixed: Pages::of(&session, &view),
            sought: None,
            places: None,
            drawer: None,
            again: None,
            moving: false,
            travel: 0.0,
            counted: session.pages_counted(),
            stem: stem.to_owned(),
            session,
            fonts,
            own_fonts,
            dressed,
            view,
            language,
            breaks,
            ragged,
            note: None,
            name: name.to_owned(),
            notice: None,
            address: None,
            owner: std::thread::current().id(),
            broken: false,
        }
    }

    /// Have the pages of a book of pictures drawn beside the reading, by
    /// a thread that opens the book for itself with `open`.
    pub(crate) fn draw_beside(&mut self, open: Opener) {
        self.again = Some(open);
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

    /// The book's pages, if they are pictures.
    pub(crate) fn pages(&self) -> Option<&dyn PageSource> {
        self.session.book().pages()
    }

    /// The view changed its size, or the reader chose another look.
    pub fn set_view(&mut self, view: View) {
        let fixed = self.fixed.is_some();
        if view.typeface != self.view.typeface {
            self.dressed = dress(&self.fonts, &mut self.own_fonts, view.typeface);
            self.session.set_fonts(Rc::clone(&self.dressed));
        }
        if (view.width, view.height) != (self.view.width, self.view.height) {
            self.session.resize(view.width, view.height);
        }
        if view.hyphens != self.view.hyphens {
            let rules = cogitata_hyphen::for_language(&self.language).filter(|_| view.hyphens);
            self.session.set_hyphenator(rules.unwrap_or_else(|| Box::new(NoHyphenation)));
        }
        self.session.set_settings(view.settings(fixed));
        let ragged = view.ragged(self.breaks);
        if ragged != self.ragged.get() {
            // The book hands its chapters out set the other way from now
            // on: the one in view is read again, at the same place.
            self.ragged.set(ragged);
            self.session.restore(self.session.locator());
        }
        match &mut self.fixed {
            Some(pages) => pages.set_view(&self.session, &view),
            None => self.session.set_scrolling(view.scroll),
        }
        self.counted = self.session.pages_counted();
        self.note = None;
        self.view = view;
    }

    // ----- Painting ---------------------------------------------------------

    /// Paint what is in view into `pixels` (`0x00RRGGBB`), which must be
    /// of the size of the view.
    pub fn paint(&mut self, pixels: &mut [u32], width: u32, height: u32) -> bool {
        self.paint_as(pixels, width, height, PixelOrder::Rgb)
    }

    /// Paint what is in view into pixels of an order: the one an Android
    /// bitmap keeps them in, so that they are painted once and not gone
    /// through again to be put in it.
    pub fn paint_as(&mut self, pixels: &mut [u32], width: u32, height: u32, order: PixelOrder) -> bool {
        if (width, height) != (self.view.width, self.view.height) {
            return false;
        }
        let Some(mut canvas) = Canvas::new_as(pixels, width, height, order) else { return false };
        let theme = self.view.theme();
        if self.fixed.is_some() {
            self.paint_pages(&mut canvas);
        } else {
            self.session.paint(&mut canvas);
        }
        // Along the foot, above what the screen keeps there: how far the reader is.
        let (scale, above) = self.view.progress_line();
        let last = self.fixed.as_ref().map(|pages| (pages.in_view().1, pages.count()));
        let read = progress_read(&self.session, last);
        self.progress.draw(&mut canvas.rows(0, above), &theme, scale, read);
        true
    }

    /// Paint pages that are pictures. While the reader moves them, none
    /// is drawn for it: one that is not drawn yet is left as paper and
    /// painted when it comes from beside the reading. Otherwise - a
    /// page turned or gone to - all in view are there when it is shown.
    fn paint_pages(&mut self, canvas: &mut Canvas<'_>) {
        let theme = self.view.theme();
        self.take_drawn();
        let beside = self.moving && self.ask_ahead();
        if let (false, Some(pages), Some(drawer)) = (beside, &mut self.fixed, &mut self.drawer) {
            // A page in view is being drawn beside the reading: waited for, not drawn twice.
            if drawer.busy().is_some_and(|busy| pages.shows(busy)) {
                if let Some(page) = drawer.wait() {
                    pages.keep(page);
                }
            }
        }
        if let Some(pages) = &mut self.fixed {
            pages.paint(canvas, &self.session, &theme, !beside);
        }
        self.ask_ahead();
    }

    /// Take the pages that were drawn beside the reading. `true` if one
    /// of them is in view.
    fn take_drawn(&mut self) -> bool {
        let (Some(pages), Some(drawer)) = (&mut self.fixed, &mut self.drawer) else { return false };
        let mut shown = false;
        while let Some(page) = drawer.take() {
            shown |= pages.keep(page);
        }
        shown
    }

    /// Have the page that is wanted next drawn beside the reading, if
    /// nothing is being drawn there. `false`: pages are not drawn there,
    /// so here.
    fn ask_ahead(&mut self) -> bool {
        let Some(pages) = &self.fixed else { return false };
        if self.drawer.as_ref().is_some_and(Drawer::is_gone) {
            // It could not open the book, or a page was its undoing: no second try.
            (self.drawer, self.again) = (None, None);
        }
        let Some(open) = &self.again else { return false };
        let theme = self.view.theme();
        if self.drawer.as_ref().is_some_and(|drawer| drawer.busy().is_some()) {
            return true;
        }
        let Some(wanted) = pages.wanted(&theme) else { return true };
        if self.drawer.is_none() {
            self.drawer = Drawer::start(Arc::clone(open));
        }
        match &mut self.drawer {
            Some(drawer) => drawer.ask(wanted),
            None => {
                self.again = None;
                false
            }
        }
    }

    /// Paint the note that is shown ([`Outcome::Note`]) on paper of its
    /// own: `pixels` are of the size [`which::NOTE_SIZE`] gives.
    pub fn paint_note(&mut self, pixels: &mut [u32], width: u32, height: u32) -> bool {
        self.paint_note_as(pixels, width, height, PixelOrder::Rgb)
    }

    /// The same, into pixels of an order ([`Reading::paint_as`]).
    pub fn paint_note_as(&mut self, pixels: &mut [u32], width: u32, height: u32, order: PixelOrder) -> bool {
        let Some(mut canvas) = Canvas::new_as(pixels, width, height, order) else { return false };
        canvas.clear(self.view.theme().background);
        match &self.note {
            Some((note, _)) => self.session.paint_excerpt(note, &mut canvas, (0.0, 0.0)),
            None => return false,
        }
        true
    }

    // ----- Doing ------------------------------------------------------------

    /// Do what the app asks for by a number of `wire::ask`.
    pub fn act(&mut self, what: i32, x: f32, y: f32, id: i64) -> Outcome {
        if what != ask::QUIET {
            self.moving = what == ask::MOVE;
        }
        let came = self.do_it(what, x, y, id);
        // Wherever that took the session, pages that are pictures follow.
        if let Some(pages) = &mut self.fixed {
            pages.follow(&self.session);
        }
        came
    }

    fn do_it(&mut self, what: i32, x: f32, y: f32, id: i64) -> Outcome {
        let changed = |changed: bool| if changed { Outcome::Changed } else { Outcome::Nothing };
        let mark = AnnotationId(id.max(0) as u64);
        match what {
            ask::NEXT | ask::PREVIOUS => changed(match &mut self.fixed {
                Some(pages) => pages.step(&mut self.session, what == ask::NEXT),
                None if what == ask::NEXT => self.session.next_page(),
                None => self.session.prev_page(),
            }),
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
            ask::QUIET => self.look_on().unwrap_or_else(|| self.quiet()),
            ask::PAGE => changed(self.go_to_page(id.max(1) as usize - 1)),
            ask::SELECT_WORD => changed(match &mut self.fixed {
                Some(pages) => pages.select_word(&self.session, x, y),
                None => self.session.select_word(x, y),
            }),
            ask::SELECT_TO => changed(match &mut self.fixed {
                Some(pages) => pages.select_to(&self.session, x, y),
                None => self.session.extend_selection(x, y),
            }),
            ask::DESELECT => {
                let on_pages = self.fixed.as_mut().is_some_and(Pages::deselect);
                let selected = self.session.selection().is_some();
                self.session.clear_selection();
                changed(selected || on_pages)
            }
            ask::HIGHLIGHT => {
                // The new highlight is told, for a note to be written on it.
                let made = match &mut self.fixed {
                    Some(pages) => pages.highlight(&mut self.session, colour(id)),
                    None => self.session.highlight_selection(colour(id)),
                };
                self.kept(made).flatten().map_or(Outcome::Nothing, |made| Outcome::Mark(made.0))
            }
            ask::RECOLOUR => {
                let set = self.session.set_highlight_color(mark, colour(x as i64));
                changed(self.kept(set).unwrap_or(false))
            }
            ask::TO_NOTE => match self.note.take() {
                Some((_, link)) => changed(self.session.follow_link(link)),
                None => Outcome::Nothing,
            },
            ask::NEW_FONT => {
                self.own_fonts = None;
                self.dressed = dress(&self.fonts, &mut self.own_fonts, self.view.typeface);
                self.session.set_fonts(Rc::clone(&self.dressed));
                Outcome::Changed
            }
            ask::SELECT_FROM => {
                match &mut self.fixed {
                    Some(pages) => pages.select_from(&self.session, x, y, id),
                    None => self.session.begin_selection(x, y),
                }
                Outcome::Nothing
            }
            ask::MOVE => changed(match &mut self.fixed {
                Some(pages) => pages.move_by(&mut self.session, x, y),
                // Scrolled text goes up and down with the finger, and nowhere else.
                None => {
                    let went = self.session.scroll_distance(-y);
                    self.travel += f64::from(went);
                    went != 0.0
                }
            }),
            ask::STRIP => {
                let to = id as f64 / 100.0;
                if self.fixed.is_none() && to.is_finite() {
                    let went = self.session.scroll_distance((to - self.travel) as f32);
                    self.travel += f64::from(went);
                }
                // (Painted wherever it came to rest: that is the answer.)
                Outcome::Changed
            }
            ask::LARGER => {
                let factor = id as f32 / 1000.0;
                changed(
                    self.fixed.as_mut().is_some_and(|pages| pages.larger(&mut self.session, factor, x, y)),
                )
            }
            ask::FIT => changed(self.fixed.as_mut().is_some_and(|pages| pages.fit(&mut self.session))),
            ask::END_SEARCH => {
                (self.sought, self.places) = (None, None);
                changed(self.fixed.as_mut().is_some_and(Pages::end_search))
            }
            ask::PLACES => self.list_places(),
            ask::TO_PLACE => changed(self.go_to_place(id)),
            ask::REST => {
                if let Some(pages) = &mut self.fixed {
                    pages.rest();
                }
                // The thread that draws goes with them, and what it has of the book.
                self.drawer = None;
                self.session.rest();
                Outcome::Nothing
            }
            _ => Outcome::Nothing,
        }
    }

    /// Use a quiet moment. A book of text has the pages of one more
    /// chapter counted; when all are, that is worth showing once. Pages
    /// that are pictures have their margins settled, then the page drawn
    /// that will be wanted next.
    fn quiet(&mut self) -> Outcome {
        if self.fixed.is_some() {
            // A page came from beside the reading, and is in view: worth showing.
            if self.take_drawn() {
                return Outcome::Changed;
            }
            // Nothing comes from there any more: what it was asked for is drawn here, and
            // shown.
            if self.drawer.as_ref().is_some_and(Drawer::is_gone) {
                (self.drawer, self.again) = (None, None);
                return Outcome::Changed;
            }
            // The next one is asked for there, once the trimming is settled; while it is
            // drawn there is nothing to do here but ask again.
            if !self.fixed.as_ref().is_some_and(Pages::measuring) && self.ask_ahead() {
                let busy = self.drawer.as_ref().is_some_and(|drawer| drawer.busy().is_some());
                return if busy { Outcome::More } else { Outcome::Nothing };
            }
        }
        if let (Some(pages), Some(source)) = (&mut self.fixed, self.session.book().pages()) {
            return match pages.work_ahead(source, &self.view.theme()) {
                Ahead::Nothing => Outcome::Nothing,
                Ahead::Worked => Outcome::More,
                Ahead::Retrimmed => Outcome::Changed,
            };
        }
        if self.session.count_pages() {
            Outcome::More
        } else if std::mem::replace(&mut self.counted, true) {
            Outcome::Nothing
        } else {
            Outcome::Changed
        }
    }

    /// The reader asks for all the places where the words looked for
    /// stand: the list is begun, unless it is there already.
    fn list_places(&mut self) -> Outcome {
        let Some(words) = &self.sought else { return Outcome::Nothing };
        match self.places.get_or_insert_with(|| Results::new(words)).done() {
            true => Outcome::Found,
            false => Outcome::More,
        }
    }

    /// Use a quiet moment for that list, which the reader is waiting for:
    /// it comes before the rest. `None`: there is nothing to do for it.
    fn look_on(&mut self) -> Option<Outcome> {
        if self.places.as_ref().is_none_or(Results::done) || self.drawer.as_ref().is_some_and(Drawer::is_gone)
        {
            return None;
        }
        // Pages go on being drawn beside the reading meanwhile, and are shown as they come.
        if self.take_drawn() {
            return Some(Outcome::Changed);
        }
        if self.fixed.as_ref().is_some_and(|pages| !pages.measuring()) {
            self.ask_ahead();
        }
        let grown = self.places.as_mut()?.look_on(&self.session);
        Some(if grown { Outcome::Found } else { Outcome::More })
    }

    /// To a place of the list, by its number; the search goes on from it.
    fn go_to_place(&mut self, number: i64) -> bool {
        let (Some(places), Ok(number)) = (&self.places, usize::try_from(number)) else { return false };
        places.go_to(number, &mut self.session, self.fixed.as_mut().map(Pages::paged_mut)).is_some()
    }

    /// A finger came down and up at a point: what is there, in the order
    /// a reader would expect.
    fn tap(&mut self, x: f32, y: f32) -> Outcome {
        if let Some(pages) = &mut self.fixed {
            // Pages that are pictures: what is known of their text answers.
            return match pages.tapped(&self.session, x, y) {
                Tapped::Selection => Outcome::Changed,
                Tapped::Page(page) => match self.go_to_page(page) {
                    true => Outcome::Changed,
                    false => Outcome::Nothing,
                },
                Tapped::Address(address) => {
                    self.address = Some(address);
                    Outcome::Outside
                }
                Tapped::Mark(mark) => Outcome::Mark(mark.0),
                Tapped::Nothing => Outcome::Nothing,
            };
        }
        if self.session.selection().is_some() {
            self.session.clear_selection();
            return Outcome::Changed;
        }
        if let Some(id) =
            self.session.annotation_at(x, y).filter(|mark| !mark.is_bookmark()).map(|mark| mark.id)
        {
            return Outcome::Mark(id.0);
        }
        // A note is read where its number stands, not by leaving the page.
        let link = self.session.reference_at(x, y);
        if let Some((link, note)) = link.and_then(|link| Some((link, self.session.note(link)?))) {
            let [left, _, right, _] = self.view.insets;
            let most = NOTE_WIDTH * self.view.density;
            let width =
                (self.view.width as f32 - left - right - 2.0 * NOTE_EDGE * self.view.density).min(most);
            self.note = Some((self.session.excerpt(note, width.max(1.0)), link));
            return Outcome::Note;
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
        let toggled = match self.fixed.as_ref().map(Pages::in_view) {
            Some((first, last)) => self.session.toggle_bookmark_on_pages(first, last),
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
        let missing = match &mut self.fixed {
            Some(pages) => pages.find(&mut self.session, words, forward),
            None => (!self.session.find(words, forward)).then(|| say::not_found(words.trim())),
        };
        let found = missing.is_none();
        // The list of places is of these words, or there is none.
        self.sought = Some(words.trim().to_owned()).filter(|words| found && !words.is_empty());
        if self.places.as_ref().map(Results::query) != self.sought.as_deref() {
            self.places = None;
        }
        if !words.trim().is_empty() {
            self.notice = missing.or(self.notice.take());
        }
        found
    }

    pub fn set_note(&mut self, id: u64, note: &str) -> bool {
        let set = self.session.set_note(AnnotationId(id), note);
        self.kept(set).unwrap_or(false)
    }
}

fn colour(number: i64) -> HighlightColor {
    HighlightColor::ALL[number.clamp(0, 3) as usize]
}
