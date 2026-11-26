//! Which format a file is, and opening the formats that are text.
//!
//! This is the only place that tells formats apart by name. The formats
//! made of text (EPUB, FB2) are opened here for both front ends; those
//! made of pages (PDF, DjVu) need a renderer and are the window's.

use std::path::Path;

use cogitata_epub::EpubBook;
use cogitata_fb2::Fb2Book;
use cogitata_model::{BookSource, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Epub,
    Fb2,
    Pdf,
    Djvu,
}

/// The format of a file, by its name. What is not known by name is
/// taken for an EPUB, and opening it says if it is not.
pub fn format(path: &Path) -> Format {
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ends = |endings: &[&str]| endings.iter().any(|ending| name.ends_with(ending));
    if path.is_dir() {
        Format::Epub
    } else if ends(&[".fb2", ".fb2.zip", ".fbz"]) {
        Format::Fb2
    } else if ends(&[".djvu", ".djv"]) {
        Format::Djvu
    } else if ends(&[".pdf"]) {
        Format::Pdf
    } else {
        Format::Epub
    }
}

/// Open a book of text: an EPUB (packed, or unpacked in a directory) or
/// an FB2.
pub fn open_text(path: &Path) -> Result<Box<dyn BookSource>> {
    Ok(match format(path) {
        Format::Fb2 => Box::new(Fb2Book::open(path)?),
        _ if path.is_dir() => Box::new(EpubBook::open_dir(path)?),
        _ => Box::new(EpubBook::open(path)?),
    })
}

/// What a book that does not name itself goes by: its file's name,
/// tidied.
pub fn title_of(path: &Path) -> String {
    let stem = path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    stem.replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_by_name() {
        assert_eq!(format(Path::new("/b/War and Peace.FB2.ZIP")), Format::Fb2);
        assert_eq!(format(Path::new("a.fbz")), Format::Fb2);
        assert_eq!(format(Path::new("a.djv")), Format::Djvu);
        assert_eq!(format(Path::new("a.PDF")), Format::Pdf);
        assert_eq!(format(Path::new("a.epub")), Format::Epub);
        assert_eq!(format(Path::new("unnamed")), Format::Epub);
        assert_eq!(title_of(Path::new("/b/Hume_David-An_Enquiry.epub")), "Hume David An Enquiry");
    }
}
