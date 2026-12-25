//! cogitata - a fast, small reader for EPUB, FB2, PDF and DjVu books.
//!
//! This crate is the *composition root*: the one place where concrete
//! types are chosen and wired together. It holds two front ends, each
//! behind a feature and each with its own root - [`gui`] for the window,
//! [`terminal`] for the terminal - over what they share: the command
//! line, the state file, the book formats that are text.

mod book;
mod cli;
mod export;
mod store;

#[cfg(feature = "gui")]
mod appearance;
#[cfg(feature = "gui")]
mod chrome;
#[cfg(feature = "gui")]
mod clipboard;
#[cfg(feature = "gui")]
mod command;
#[cfg(feature = "gui")]
mod gui;
#[cfg(feature = "gui")]
mod icons;
#[cfg(feature = "gui")]
mod library;
#[cfg(feature = "gui")]
mod look;
#[cfg(feature = "gui")]
mod menu;
#[cfg(feature = "gui")]
mod notes;
#[cfg(feature = "gui")]
mod opener;
#[cfg(feature = "gui")]
mod paged;
#[cfg(feature = "gui")]
mod pageview;
#[cfg(feature = "gui")]
mod pdf;
#[cfg(feature = "gui")]
mod progress;
#[cfg(feature = "gui")]
mod reader;
#[cfg(feature = "gui")]
mod results;
#[cfg(feature = "gui")]
mod sidebar;
#[cfg(feature = "tui")]
mod terminal;
#[cfg(feature = "gui")]
mod topbar;
#[cfg(feature = "gui")]
mod turner;
#[cfg(feature = "gui")]
mod window;

#[cfg(not(any(feature = "gui", feature = "tui")))]
compile_error!("cogitata needs a front end: build with the feature `gui`, `tui` or both");

use std::process::ExitCode;

use cogitata_annotations::{Annotations, FileStore, MemoryStore};
use cogitata_locale::{trouble, Language};

use crate::cli::{Args, Parsed};
use crate::store::annotations_path;

type Error = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Parsed::Help) => print!("{}", cli::usage()),
        Ok(Parsed::Version) => println!("cogitata {}", env!("CARGO_PKG_VERSION")),
        Ok(Parsed::Run(args)) => {
            if let Err(error) = choose_language(&args).and_then(|()| run(args)) {
                eprintln!("cogitata: {error}");
                return ExitCode::FAILURE;
            }
        }
        Err(message) => {
            eprintln!("cogitata: {message}\nTry 'cogitata --help'.");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

/// Speak the language that was asked for, or else the system's.
fn choose_language(args: &Args) -> Result<(), Error> {
    let language = match &args.language {
        Some(code) => Language::named(code).ok_or_else(|| {
            let codes: Vec<&str> = Language::all().iter().map(|language| language.code).collect();
            format!("unknown language '{code}' ({})", codes.join(", "))
        })?,
        None => Language::of_system(|name| std::env::var(name).ok()),
    };
    cogitata_locale::speak(language);
    Ok(())
}

/// Open the book in the front end that was asked for, or in the one
/// that suits where the program was started.
#[cfg(all(feature = "gui", feature = "tui"))]
fn run(args: Args) -> Result<(), Error> {
    // A picture of a page is the window's work, wherever it is made.
    let display = ["WAYLAND_DISPLAY", "DISPLAY"].iter().any(|name| std::env::var_os(name).is_some());
    let in_terminal = args.terminal || (!args.window && args.render.is_none() && !display);
    if in_terminal {
        terminal::run(args)
    } else {
        gui::run(args)
    }
}

#[cfg(all(feature = "gui", not(feature = "tui")))]
fn run(args: Args) -> Result<(), Error> {
    if args.terminal {
        return Err("this cogitata was built without the terminal reader".into());
    }
    gui::run(args)
}

#[cfg(all(feature = "tui", not(feature = "gui")))]
fn run(args: Args) -> Result<(), Error> {
    if args.window || args.render.is_some() {
        return Err("this cogitata was built for the terminal only: it has no window".into());
    }
    terminal::run(args)
}

/// The book to open: the one named on the command line, or else the
/// one read last that this front end can show.
fn book_to_open(
    args: &Args,
    state: &store::State,
    suits: impl Fn(&std::path::Path) -> bool,
) -> Result<std::path::PathBuf, Error> {
    let last = || state.last_book(suits);
    args.book.clone().or_else(last).ok_or_else(|| "no book given, and none was read before".into())
}

/// A book's highlights, notes and bookmarks, from where they are kept.
/// Both front ends read and write the same file.
fn open_annotations(key: &str) -> Result<Annotations, Error> {
    Ok(match annotations_path(key) {
        Some(path) => {
            let store = Box::new(FileStore::new(&path, key));
            Annotations::load(store).map_err(|e| format!("{}: {}", path.display(), trouble(&e)))?
        }
        // No home directory: highlights work but are not kept.
        None => Annotations::empty(Box::new(MemoryStore::default())),
    })
}
