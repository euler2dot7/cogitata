use std::fmt;

/// Result alias used by every [`crate::BookSource`] operation.
pub type Result<T> = std::result::Result<T, BookError>;

/// What can go wrong while reading a book, independent of its format.
#[derive(Debug)]
pub enum BookError {
    /// The underlying file could not be read.
    Io(std::io::Error),
    /// The file is not a valid book of the expected format.
    Format(String),
    /// A chapter or resource that the book refers to does not exist.
    NotFound(String),
    /// The book uses a feature this backend does not implement.
    Unsupported(String),
    /// The book is locked with a password, and none was given or, if one
    /// was `tried`, it does not open the book.
    Locked { tried: bool },
    /// The chapter is pictures of its pages, a scan, and was asked for as
    /// text: there is none to give.
    NoText,
}

impl fmt::Display for BookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Format(m) => write!(f, "malformed book: {m}"),
            Self::NotFound(m) => write!(f, "not found: {m}"),
            Self::Unsupported(m) => write!(f, "unsupported: {m}"),
            Self::Locked { tried: false } => f.write_str("the book is locked with a password"),
            Self::Locked { tried: true } => f.write_str("the password does not open the book"),
            Self::NoText => f.write_str("the pages are scanned pictures without text"),
        }
    }
}

impl std::error::Error for BookError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for BookError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
