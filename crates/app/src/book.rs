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

/// The endings of the names of the files that are books.
const ENDINGS: [(&str, Format); 7] = [
    (".fb2", Format::Fb2),
    (".fb2.zip", Format::Fb2),
    (".fbz", Format::Fb2),
    (".djvu", Format::Djvu),
    (".djv", Format::Djvu),
    (".pdf", Format::Pdf),
    (".epub", Format::Epub),
];

/// The format a file's name says it has, if it says one.
pub fn named_format(path: &Path) -> Option<Format> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    ENDINGS.iter().find(|(ending, _)| name.ends_with(ending)).map(|&(_, format)| format)
}

/// The format of a file, by its name. What is not known by name is
/// taken for an EPUB, and opening it says if it is not.
pub fn format(path: &Path) -> Format {
    if path.is_dir() {
        return Format::Epub;
    }
    named_format(path).unwrap_or(Format::Epub)
}

impl Format {
    /// What the format is called, in a few letters.
    #[cfg(feature = "gui")]
    pub fn label(self) -> &'static str {
        match self {
            Format::Epub => "EPUB",
            Format::Fb2 => "FB2",
            Format::Pdf => "PDF",
            Format::Djvu => "DjVu",
        }
    }

    /// Whether the terminal reader shows it: the formats made of text.
    #[cfg(feature = "tui")]
    pub fn is_text(self) -> bool {
        matches!(self, Format::Epub | Format::Fb2)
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
        assert_eq!((named_format(Path::new("unnamed")), named_format(Path::new("notes.txt"))), (None, None));
        assert_eq!(named_format(Path::new("/b/x.Epub")), Some(Format::Epub));
        assert_eq!(title_of(Path::new("/b/Hume_David-An_Enquiry.epub")), "Hume David An Enquiry");
    }
}
