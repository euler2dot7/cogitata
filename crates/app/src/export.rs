//! Where the notes of a book are written to when they are exported: a
//! file beside the book, or, where nothing can be written there, one in
//! the program's own folder.

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use cogitata_annotations::Exporter;
use cogitata_locale::say;

/// What the name of the file adds to the name of the book.
const ENDING: &str = " - notes";
/// The longest name of a book that is taken whole, in bytes: systems
/// allow names of 255.
const LONGEST: usize = 200;
/// How many files of one name are tried before giving up.
const NAMES: usize = 1000;

/// Writes Markdown files named after a book. A file that is there and
/// says something else is never touched: it may have been written in.
#[derive(Debug)]
pub struct NotesFile {
    /// The folders to try, in order.
    folders: Vec<PathBuf>,
    name: OsString,
}

impl NotesFile {
    /// For the book in `file` (its full path); `fallback` is the folder
    /// for notes that cannot be written beside it.
    pub fn new(file: &Path, fallback: Option<PathBuf>) -> Self {
        let beside = file.parent().map(Path::to_owned);
        Self { folders: beside.into_iter().chain(fallback).collect(), name: name_of(file) }
    }

    fn write_in(&self, folder: &Path, text: &str) -> io::Result<PathBuf> {
        for number in 1..=NAMES {
            let mut name = self.name.clone();
            name.push(ENDING);
            if number > 1 {
                name.push(format!(" ({number})"));
            }
            name.push(".md");
            let path = folder.join(name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let written = file.write_all(text.as_bytes());
                    if written.is_err() {
                        // Half a file, made just now, is no use.
                        let _ = fs::remove_file(&path);
                    }
                    return written.map(|()| path);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if says(&path, text) {
                        return Ok(path);
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(io::ErrorKind::AlreadyExists, say::TOO_MANY_NOTE_FILES.text()))
    }
}

impl Exporter for NotesFile {
    fn export(&self, text: &str) -> io::Result<PathBuf> {
        let mut failed = io::Error::new(io::ErrorKind::NotFound, "no folder to write to");
        for (number, folder) in self.folders.iter().enumerate() {
            // The program's own folder may have to be made.
            let there = if number > 0 { fs::create_dir_all(folder) } else { Ok(()) };
            match there.and_then(|()| self.write_in(folder, text)) {
                Ok(path) => return Ok(path),
                Err(error) => failed = error,
            }
        }
        Err(failed)
    }
}

/// Whether a file holds exactly this text.
fn says(path: &Path, text: &str) -> bool {
    let same_size = fs::metadata(path).is_ok_and(|file| file.is_file() && file.len() == text.len() as u64);
    same_size && fs::read(path).is_ok_and(|there| there == text.as_bytes())
}

/// The name of a book's file without its ending (or endings:
/// "book.fb2.zip").
fn name_of(file: &Path) -> OsString {
    let stem = file.file_stem().unwrap_or(OsStr::new("book"));
    let inner = Path::new(stem);
    let packed = inner.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("fb2"));
    let stem = if packed { inner.file_stem().unwrap_or(stem) } else { stem };
    if stem.len() <= LONGEST {
        return stem.to_owned();
    }
    let text = stem.to_string_lossy();
    let end = (0..=LONGEST).rev().find(|&at| text.is_char_boundary(at)).unwrap_or(0);
    text[..end].into()
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("cogitata-export-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_file_that_says_something_else_is_left_alone() {
        let folder = Folder::new("beside");
        let notes = NotesFile::new(&folder.0.join("A Book.fb2.zip"), None);
        let first = notes.export("one").unwrap();
        assert_eq!(first, folder.0.join("A Book - notes.md"));
        assert_eq!(notes.export("one").unwrap(), first, "the same again is the same file");
        // Written in by the reader, or notes that have changed.
        fs::write(&first, "one, and my own words").unwrap();
        let second = notes.export("two").unwrap();
        assert_eq!(second, folder.0.join("A Book - notes (2).md"));
        assert_eq!(notes.export("two").unwrap(), second);
        assert_eq!(fs::read_to_string(&first).unwrap(), "one, and my own words");
        assert_eq!(fs::read_to_string(&second).unwrap(), "two");
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2);
    }

    #[test]
    fn where_nothing_can_be_written_beside_the_book_the_fallback_is_used() {
        let folder = Folder::new("fallback");
        let fallback = folder.0.join("own/exports");
        // (A folder that is not there cannot be written in by anyone.)
        let book = folder.0.join("gone/book.epub");
        let path = NotesFile::new(&book, Some(fallback.clone())).export("text").unwrap();
        assert_eq!(path, fallback.join("book - notes.md"));
        assert!(NotesFile::new(&book, None).export("text").is_err());
        assert!(!folder.0.join("gone").exists());
    }

    #[test]
    fn names_that_are_not_text_or_too_long_make_files() {
        let folder = Folder::new("names");
        let odd = OsStr::from_bytes(b"\xca\xed\xe8\xe3\xe0.epub");
        let path = NotesFile::new(&folder.0.join(odd), None).export("text").unwrap();
        assert_eq!(path.file_name().unwrap().as_bytes(), b"\xca\xed\xe8\xe3\xe0 - notes.md");
        assert_eq!(fs::read(&path).unwrap(), b"text");
        // 125 Cyrillic letters are 250 bytes: with more, too many.
        let long = folder.0.join(format!("{}.pdf", "ж".repeat(125)));
        let path = NotesFile::new(&long, None).export("text").unwrap();
        assert_eq!(path.file_name().unwrap(), format!("{} - notes.md", "ж".repeat(100)).as_str());
    }
}
