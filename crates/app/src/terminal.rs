//! The terminal: the composition root of the reader for terminals.
//!
//! The same session as the window's, given a book made for cells and a
//! font that measures in cells, and a terminal to show it on.

use std::rc::Rc;

use cogitata_engine::{explain, PageMode, Session};
use cogitata_model::Target;
use cogitata_tui::{CellMetrics, ColorDepth, Console, Plain, Preferences, Reader, Terminal, THEMES};

use crate::book::{self, Format};
use crate::cli::Args;
use crate::export::NotesFile;
use crate::store::{book_key, exports_folder, full_path, Store, TerminalState};
use crate::Error;

pub fn run(args: Args) -> Result<(), Error> {
    let store = Store::standard();
    let mut state = store.as_ref().map(Store::load).unwrap_or_default();
    // Without a book named: the one read last, of those read here.
    let path = crate::book_to_open(&args, &state, |path| book::format(path).is_text())?;
    if matches!(book::format(&path), Format::Pdf | Format::Djvu) {
        let window = if cfg!(feature = "gui") { " (without --tui)" } else { "" };
        return Err(format!(
            "{}: the terminal reads EPUB and FB2; PDF and DjVu are pages to look at, and open in the window{window}",
            path.display()
        )
        .into());
    }
    let book = book::open_text(&path).map_err(|e| format!("{}: {}", path.display(), explain(&e)))?;

    // The same key as the window's: one place in the book, one set of marks.
    let key = book_key(&path);
    let saved = state.terminal.take().unwrap_or_default();

    let theme = match &args.theme {
        Some(name) => {
            Preferences::theme_index(name).ok_or(format!("unknown theme '{name}' ({})", THEMES.join(", ")))?
        }
        None => Preferences::theme_index(&saved.theme).unwrap_or(0),
    };
    let defaults = Preferences::default();
    let preferences = Preferences {
        theme,
        pages: args.pages.as_deref().or(Some(&saved.pages)).and_then(PageMode::from_name).unwrap_or_default(),
        wide: saved.wide,
        column: if saved.column == 0 { defaults.column } else { saved.column }
            .clamp(Preferences::MIN_COLUMN, Preferences::MAX_COLUMN),
    };

    let annotations = crate::open_annotations(&key)?;
    // Hyphenation rules follow the book's language, where we have any.
    let language = book.metadata().language.clone().unwrap_or_default();
    // Until the terminal is taken over its size is a guess; the reader
    // lays the book out again for the real one.
    let size = (80, 24);
    let mut session = Session::open(
        Box::new(Plain::new(book)),
        Rc::new(CellMetrics),
        Reader::initial_settings(),
        (size.0.into(), size.1.into()),
        None,
    )
    .with_annotations(annotations);
    if let Some(hyphenator) = cogitata_hyphen::for_language(&language) {
        session = session.with_hyphenator(hyphenator);
    }

    let mut terminal =
        Terminal::enter(!args.no_mouse).map_err(|e| format!("this needs a terminal to read in ({e})"))?;
    let size = terminal.size().unwrap_or(size);
    let mut reader = Reader::new(session, preferences, size);
    reader.set_fallback_title(book::title_of(&path));
    reader.set_exporter(Box::new(NotesFile::new(&full_path(&path), exports_folder())));
    let title = match reader.session().metadata().title.trim() {
        "" => book::title_of(&path),
        title => title.to_owned(),
    };

    // Where the book was left, now that the pages are the right size;
    // a place given on the command line comes before it.
    if let Some(start) = state.books.get(&key).copied() {
        reader.session_mut().restore(start);
    }
    let mut asked = Ok(());
    if args.chapter.is_some() || args.page.is_some() {
        let session = reader.session_mut();
        if let Some(chapter) = args.chapter {
            if !session.go_to(&Target { chapter, anchor: None }) {
                asked = Err(format!("the book has only {} chapters", session.page_info().chapter_count));
            }
        }
        if asked.is_ok() && !session.go_to_page(args.page.unwrap_or(0)) {
            asked = Err("that chapter does not have so many pages".to_owned());
        }
    }

    let read = match &asked {
        Ok(()) => cogitata_tui::run(&mut reader, &mut terminal, ColorDepth::detect()),
        Err(_) => Ok(()),
    };
    // The terminal is given back before anything is printed.
    drop(terminal);
    asked?;

    // What is this reader's own goes into the file as it is now: another
    // reader may have written to it since this one read it.
    let preferences = reader.preferences();
    let terminal = TerminalState {
        theme: preferences.theme_name().to_owned(),
        pages: preferences.pages.name().to_owned(),
        wide: preferences.wide,
        column: preferences.column,
    };
    let saved = store.as_ref().map(|store| {
        store.update(|state| {
            // (It is the book read last, for the list of them and for
            // a start without a book named.)
            state.remember(&full_path(&path), &title, crate::store::now());
            state.books.insert(key, reader.session().locator());
            state.terminal = Some(terminal);
        })
    });
    if let Some(Err(error)) = saved {
        eprintln!("cogitata: could not save reading position: {error}");
    }
    Ok(read?)
}
