//! The window: the composition root of the graphical reader. Here the
//! concrete types are chosen and wired together (the backends of every
//! format, the fonts, the state file, the window); everything below
//! depends only on traits.

use std::path::Path;
use std::rc::Rc;

use cogitata_bundled_fonts::BundledFonts;
use cogitata_djvu::DjvuBook;
use cogitata_engine::{explain, PageMode, Session};
use cogitata_fonts::{CachedLocator, Chain, FontBackend, FontLocator, FontNames, FontSet, Fontconfig};
use cogitata_model::{BookSource, Target};
use cogitata_pdf::{PdfBook, PdfPages};
use cogitata_render::{encode_png, Canvas};

use crate::book::{self, Format};
use crate::cli::Args;
use crate::export::NotesFile;
use crate::library::Disk;
use crate::look::{self, Margins, Spacing, Typeface};
use crate::pageview::Trimming;
use crate::reader::{Preferences, Reader, DEFAULT_FONT_PX};
use crate::store::{self, book_key, font_cache, full_path, Stamp, Store, Trimmed};
use crate::{command, pageview, pdf, sidebar, window, Error};

/// Choose the backend for a file; everything else works with
/// [`BookSource`].
fn open_book(
    path: &Path,
    pdf_as_text: bool,
    system_fonts: bool,
    password: &str,
) -> cogitata_model::Result<Box<dyn BookSource>> {
    Ok(match book::format(path) {
        Format::Djvu => Box::new(DjvuBook::open(path)?),
        // Pages as they are, unless the text was asked for, reflowed.
        Format::Pdf if pdf_as_text => Box::new(PdfBook::open_with(path, password, false)?),
        Format::Pdf => {
            let book = PdfBook::open_with(path, password, true)?;
            Box::new(PdfPages::new(book, pdf::renderer(font_locator(system_fonts))))
        }
        Format::Epub | Format::Fb2 => book::open_text(path)?,
    })
}

/// Where fonts are looked for: the typeface that ships inside the
/// program first (unless only the system's are wanted), then the
/// system's, through fontconfig, with lookups remembered between runs.
fn font_locator(system_only: bool) -> Box<dyn FontLocator> {
    match (font_cache(), system_only) {
        (Some((path, watched)), false) => {
            Box::new(Chain(BundledFonts, CachedLocator::new(Fontconfig, path, &watched)))
        }
        (Some((path, watched)), true) => Box::new(CachedLocator::new(Fontconfig, path, &watched)),
        (None, false) => Box::new(Chain(BundledFonts, Fontconfig)),
        (None, true) => Box::new(Fontconfig),
    }
}

/// Choose where fonts come from. Book text is set in the typeface that
/// ships inside the program; the system's fonts (found through fontconfig,
/// with lookups remembered between runs) supply the rest: the interface,
/// monospace, and characters the bundled typeface lacks. With
/// `system_only`, the system's serif font is used for the text too.
fn open_fonts(system_only: bool) -> Rc<dyn FontBackend> {
    let names = FontNames::default();
    match (font_cache(), system_only) {
        (Some((path, watched)), false) => {
            let system = CachedLocator::new(Fontconfig, path, &watched);
            Rc::new(FontSet::new(Chain(BundledFonts, system), names))
        }
        (Some((path, watched)), true) => {
            Rc::new(FontSet::new(CachedLocator::new(Fontconfig, path, &watched), names))
        }
        (None, false) => Rc::new(FontSet::new(Chain(BundledFonts, Fontconfig), names)),
        (None, true) => Rc::new(FontSet::system(names)),
    }
}

/// What stays the same from one book to the next in a run of the
/// window: the fonts, the state file, what the command line asked for
/// every book. It makes the readers, and keeps what they leave.
struct Shell {
    fonts: Rc<dyn FontBackend>,
    store: Option<Store>,
    /// A PDF is read as text laid out anew, not as its pages.
    pdf_as_text: bool,
    system_fonts: bool,
    /// The password given for a locked PDF.
    password: String,
    /// What the book in the window is stored under.
    key: String,
    /// Its file as it was when it was opened.
    stamp: Option<Stamp>,
}

impl Shell {
    /// What a book's place is stored under. The page view and the text
    /// view of a PDF count places differently: each remembers its own.
    fn key_of(&self, file: &Path) -> String {
        if self.pdf_as_text {
            format!("{}#text", book_key(file))
        } else {
            book_key(file)
        }
    }

    /// Open the book in a file for reading in a view of some size, at
    /// the place it was left at.
    fn session(
        &self,
        file: &Path,
        preferences: &Preferences,
        scale: f32,
        size: (u32, u32),
    ) -> Result<Session, Error> {
        let book = open_book(file, self.pdf_as_text, self.system_fonts, &self.password)
            .map_err(|e| format!("{}: {}", file.display(), explain(&e)))?;
        let key = self.key_of(file);
        let start = self.store.as_ref().and_then(|store| store.load().books.get(&key).copied());
        let annotations = crate::open_annotations(&key)?;
        let settings = Reader::view_settings(preferences, scale);
        // Hyphenation rules follow the book's language, where we have any.
        let language = book.metadata().language.clone().unwrap_or_default();
        let fonts = preferences.typeface.dress(&self.fonts);
        let mut session = Session::open(book, fonts, settings, size, start).with_annotations(annotations);
        if let Some(hyphenator) = cogitata_hyphen::for_language(&language) {
            session = session.with_hyphenator(hyphenator);
        }
        Ok(session)
    }

    /// A reader around a session, which from now on is the one whose
    /// state is kept.
    fn reader(&mut self, session: Session, file: &Path, preferences: Preferences, scale: f32) -> Reader {
        self.key = self.key_of(file);
        self.stamp = store::stamp(file);
        let known = self.trimming().filter(|_| preferences.trim && session.book().pages().is_some());
        let mut reader = Reader::trimmed(session, Rc::clone(&self.fonts), preferences, scale, known);
        reader.set_fallback_title(book::title_of(file));
        reader.set_file(&full_path(file));
        reader.set_exporter(Box::new(NotesFile::new(&full_path(file), store::exports_folder())));
        reader.set_library(Box::new(Disk::new(Store::standard())));
        reader.follow_session();
        reader
    }

    /// How the pages of the book in the window were trimmed when it was
    /// last read, if its file is still the same.
    fn trimming(&self) -> Option<Trimming> {
        let state = self.store.as_ref()?.load();
        let Trimmed { stamp, at, margins } = *state.trimmed.get(&self.key)?;
        (Some(stamp) == self.stamp).then_some(Trimming { at, margins })
    }

    /// The book was opened: it is the first of those read last.
    fn remember(&self, file: &Path, reader: &Reader) {
        let Some(store) = &self.store else { return };
        // A book without a name is kept without one: what to call it is
        // said in the language spoken when the list is shown.
        let (path, title) = (full_path(file), reader.given_title());
        if let Err(error) = store.update(|state| state.remember(&path, title, store::now())) {
            eprintln!("cogitata: could not save the list of recent books: {error}");
        }
    }
}

impl window::Host for Shell {
    fn save(&mut self, reader: &Reader) {
        // What is this window's own goes into the file as it is now:
        // another reader may have written to it since this one read it.
        let saved = self.store.as_ref().map(|store| {
            store.update(|state| {
                state.books.insert(self.key.clone(), reader.session().locator());
                if let (Some(Trimming { at, margins }), Some(stamp)) = (reader.trimming(), self.stamp) {
                    state.keep_trimmed(&self.key, Trimmed { stamp, at, margins });
                }
                state.font_px = Some(reader.preferences().font_px);
                state.theme = Some(reader.preferences().theme_name().to_owned());
                state.pages = Some(reader.preferences().pages.name().to_owned());
                state.zoom = Some(reader.preferences().zoom.name());
                state.trim = Some(reader.preferences().trim);
                state.cover = Some(reader.preferences().cover);
                state.wide = Some(reader.preferences().wide);
                state.font = Some(reader.preferences().typeface.name().to_owned());
                state.spacing = Some(reader.preferences().spacing.name().to_owned());
                state.margins = Some(reader.preferences().margins.name().to_owned());
                state.sidebar_width = Some(reader.preferences().sidebar_width);
                state.sidebar_pinned = Some(reader.preferences().sidebar_pinned);
                state.sidebar_open = reader.sidebar_docked();
            })
        });
        if let Some(Err(error)) = saved {
            eprintln!("cogitata: could not save reading position: {error}");
        }
    }

    fn open(&mut self, file: &Path, current: &Reader) -> Result<Reader, String> {
        // The new book is read as this one is: the same text size,
        // colours and pages, the panel beside it if it is there now.
        let preferences = *current.preferences();
        let session = self
            .session(file, &preferences, current.scale(), current.window_size())
            .map_err(|error| error.to_string())?;
        let mut reader = self.reader(session, file, preferences, current.scale());
        self.remember(file, &reader);
        if current.sidebar_docked() {
            reader.execute(command::Command::Sidebar);
        }
        Ok(reader)
    }
}

pub fn run(args: Args) -> Result<(), Error> {
    let store = Store::standard();
    let mut state = store.as_ref().map(Store::load).unwrap_or_default();
    // Without a book named: the one read last.
    let file = crate::book_to_open(&args, &state, |_| true)?;
    let mut shell = Shell {
        fonts: open_fonts(args.system_fonts),
        store,
        pdf_as_text: args.text,
        system_fonts: args.system_fonts,
        password: args.password.clone().unwrap_or_default(),
        key: String::new(),
        stamp: None,
    };

    let theme = match &args.theme {
        Some(name) => {
            Preferences::theme_index(name).ok_or(format!("unknown theme '{name}' (light, sepia, dark)"))?
        }
        None => state.theme.as_deref().and_then(Preferences::theme_index).unwrap_or(0),
    };
    let preferences = Preferences {
        font_px: Preferences::font_size(args.font_px.or(state.font_px).unwrap_or(DEFAULT_FONT_PX)),
        theme,
        pages: args
            .pages
            .or(state.pages.take())
            .and_then(|name| PageMode::from_name(&name))
            .unwrap_or_default(),
        zoom: args
            .zoom
            .as_deref()
            .or(state.zoom.as_deref())
            .and_then(pageview::Zoom::from_name)
            .unwrap_or(pageview::Zoom::FitPage),
        // Trimmed unless said otherwise: text, not paper, fills the window.
        trim: args.trim.or(state.trim).unwrap_or(true),
        wide: state.wide.unwrap_or(false),
        typeface: state
            .font
            .as_deref()
            .and_then(|name| look::named(&Typeface::ALL, Typeface::name, name))
            .unwrap_or_default(),
        spacing: state
            .spacing
            .as_deref()
            .and_then(|name| look::named(&Spacing::ALL, Spacing::name, name))
            .unwrap_or_default(),
        margins: state
            .margins
            .as_deref()
            .and_then(|name| look::named(&Margins::ALL, Margins::name, name))
            .unwrap_or_default(),
        sidebar_width: state.sidebar_width.unwrap_or(sidebar::DEFAULT_WIDTH),
        sidebar_pinned: state.sidebar_pinned.unwrap_or(false),
        cover: state.cover.unwrap_or(false),
    };
    let size = args.size.unwrap_or(window::INITIAL_SIZE);

    let mut session = shell.session(&file, &preferences, 1.0, size)?;
    // An explicit position on the command line overrides the saved one.
    // The session goes there before the reader is made around it: the
    // reader sets itself up for the page it starts on (it is that page
    // whose margins are measured for trimming).
    if args.chapter.is_some() || args.page.is_some() {
        if let Some(chapter) = args.chapter {
            if !session.go_to(&Target { chapter, anchor: None }) {
                return Err(
                    format!("the book has only {} chapters", session.page_info().chapter_count).into()
                );
            }
        }
        if !session.go_to_page(args.page.unwrap_or(0)) {
            return Err("that chapter does not have so many pages".into());
        }
    }
    let mut reader = shell.reader(session, &file, preferences, 1.0);

    if let Some(output) = &args.render {
        let mut pixels = vec![0u32; size.0 as usize * size.1 as usize];
        let mut canvas = Canvas::new(&mut pixels, size.0, size.1).ok_or("invalid page size")?;
        reader.paint(&mut canvas);
        let png = encode_png(&pixels, size.0, size.1).ok_or("could not encode the image")?;
        std::fs::write(output, png).map_err(|e| format!("{}: {e}", output.display()))?;
        return Ok(());
    }

    shell.remember(&file, &reader);
    // A panel that was pinned open is there again.
    if state.sidebar_open && state.sidebar_pinned == Some(true) {
        reader.execute(command::Command::Sidebar);
    }
    window::run(reader, shell)
}
