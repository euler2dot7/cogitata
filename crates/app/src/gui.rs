//! The window: the composition root of the graphical reader. Here the
//! concrete types are chosen and wired together (the backends of every
//! format, the fonts, the state file, the window); everything below
//! depends only on traits.

use std::path::Path;
use std::rc::Rc;

use cogitata_bundled_fonts::BundledFonts;
use cogitata_djvu::DjvuBook;
use cogitata_engine::{PageMode, Session};
use cogitata_fonts::{CachedLocator, Chain, FontBackend, FontLocator, FontNames, FontSet, Fontconfig};
use cogitata_model::{BookSource, Target};
use cogitata_pdf::{PdfBook, PdfPages};
use cogitata_render::{encode_png, Canvas};

use crate::book::{self, Format};
use crate::cli::Args;
use crate::reader::{Preferences, Reader, DEFAULT_FONT_PX};
use crate::store::{book_key, font_cache, Store};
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

pub fn run(args: Args) -> Result<(), Error> {
    let book = open_book(&args.book, args.text, args.system_fonts, args.password.as_deref().unwrap_or(""))
        .map_err(|e| format!("{}: {e}", args.book.display()))?;
    let fonts = open_fonts(args.system_fonts);

    let store = Store::standard();
    let mut state = store.as_ref().map(Store::load).unwrap_or_default();
    // The page view and the text view of a PDF count places differently:
    // each remembers its own.
    let key = if args.text { format!("{}#text", book_key(&args.book)) } else { book_key(&args.book) };

    let theme = match &args.theme {
        Some(name) => {
            Preferences::theme_index(name).ok_or(format!("unknown theme '{name}' (light, sepia, dark)"))?
        }
        None => state.theme.as_deref().and_then(Preferences::theme_index).unwrap_or(0),
    };
    let preferences = Preferences {
        font_px: args.font_px.or(state.font_px).unwrap_or(DEFAULT_FONT_PX),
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
        sidebar_width: state.sidebar_width.unwrap_or(sidebar::DEFAULT_WIDTH),
        sidebar_pinned: state.sidebar_pinned.unwrap_or(false),
        cover: state.cover.unwrap_or(false),
    };
    let size = args.size.unwrap_or(window::INITIAL_SIZE);
    let start = state.books.get(&key).copied();

    let annotations = crate::open_annotations(&key)?;
    let settings = Reader::view_settings(&preferences, 1.0);
    // Hyphenation rules follow the book's language, where we have any.
    let language = book.metadata().language.clone().unwrap_or_default();
    let mut session =
        Session::open(book, Rc::clone(&fonts), settings, size, start).with_annotations(annotations);
    if let Some(hyphenator) = cogitata_hyphen::for_language(&language) {
        session = session.with_hyphenator(hyphenator);
    }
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
    let mut reader = Reader::new(session, fonts, preferences, 1.0);
    reader.set_fallback_title(book::title_of(&args.book));

    reader.follow_session();
    // A panel that was pinned open is there again.
    if state.sidebar_open && state.sidebar_pinned == Some(true) && args.render.is_none() {
        reader.execute(command::Command::Sidebar);
    }

    if let Some(output) = &args.render {
        let mut pixels = vec![0u32; size.0 as usize * size.1 as usize];
        let mut canvas = Canvas::new(&mut pixels, size.0, size.1).ok_or("invalid page size")?;
        reader.paint(&mut canvas);
        let png = encode_png(&pixels, size.0, size.1).ok_or("could not encode the image")?;
        std::fs::write(output, png).map_err(|e| format!("{}: {e}", output.display()))?;
        return Ok(());
    }

    window::run(reader, |reader| {
        // What is this window's own goes into the file as it is now:
        // another reader may have written to it since this one read it.
        let saved = store.as_ref().map(|store| {
            store.update(|state| {
                state.books.insert(key.clone(), reader.session().locator());
                state.font_px = Some(reader.preferences().font_px);
                state.theme = Some(reader.preferences().theme_name().to_owned());
                state.pages = Some(reader.preferences().pages.name().to_owned());
                state.zoom = Some(reader.preferences().zoom.name());
                state.trim = Some(reader.preferences().trim);
                state.cover = Some(reader.preferences().cover);
                state.wide = Some(reader.preferences().wide);
                state.sidebar_width = Some(reader.preferences().sidebar_width);
                state.sidebar_pinned = Some(reader.preferences().sidebar_pinned);
                state.sidebar_open = reader.sidebar_docked();
            })
        });
        if let Some(Err(error)) = saved {
            eprintln!("cogitata: could not save reading position: {error}");
        }
    })
}
