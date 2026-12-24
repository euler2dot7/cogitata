//! Highlights, notes and bookmarks.
//!
//! Three layers, each replaceable on its own:
//!
//! * [`Annotation`] - plain data: a range of text in a chapter, a colour,
//!   the quoted text and an optional note. A bookmark is the same data
//!   with an empty range: a marked place rather than a marked passage.
//! * [`Annotations`] - the collection for one book, kept in reading order,
//!   with the operations a reader needs. Every change is written through
//!   to its store.
//! * [`AnnotationStore`] - where they are kept. [`FileStore`] writes a
//!   small text file; [`MemoryStore`] keeps nothing (tests, read-only use).
//!   A sync service or a database would be another implementation.
//!
//! [`to_markdown`] makes a document of them to read outside the program;
//! an [`Exporter`] puts it somewhere.
//!
//! The crate knows nothing about pixels, pages or windows.

mod collection;
mod export;
mod store;

pub use collection::Annotations;
pub use export::{place_of_export, to_markdown, Entry, Exporter};
pub use store::{AnnotationStore, FileStore, MemoryStore};

use cogitata_model::Position;

/// Stable identity of an annotation within its book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnnotationId(pub u64);

/// Highlighter colours. The actual shades belong to the display theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HighlightColor {
    #[default]
    Yellow,
    Green,
    Blue,
    Pink,
}

impl HighlightColor {
    pub const ALL: [HighlightColor; 4] = [Self::Yellow, Self::Green, Self::Blue, Self::Pink];

    /// Position in [`HighlightColor::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The next colour, cycling.
    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Pink => "pink",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.name() == name)
    }
}

/// A highlighted passage, optionally with a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Annotation {
    pub id: AnnotationId,
    /// Index of the chapter in reading order.
    pub chapter: usize,
    /// First highlighted position.
    pub start: Position,
    /// Position just after the highlighted text.
    pub end: Position,
    pub color: HighlightColor,
    /// The highlighted text itself. Besides being useful in lists and
    /// exports, it allows re-finding the passage should positions ever
    /// stop matching (a new edition of the book).
    pub quote: String,
    /// The reader's note; empty if there is none.
    pub note: String,
    /// Creation time, seconds since the Unix epoch.
    pub created: u64,
}

impl Annotation {
    /// A bookmark marks a place, not a passage: its range is empty and
    /// its quote holds the first words found there.
    pub fn is_bookmark(&self) -> bool {
        self.start == self.end
    }

    pub fn has_note(&self) -> bool {
        !self.note.trim().is_empty()
    }

    /// Whether the annotation covers a position of its chapter.
    pub fn contains(&self, position: Position) -> bool {
        self.start <= position && position < self.end
    }
}
