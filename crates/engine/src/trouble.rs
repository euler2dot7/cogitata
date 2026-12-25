//! What went wrong with a book, for people.

use cogitata_locale::{say, trouble};
use cogitata_model::BookError;

/// Why a book, or a part of it, cannot be shown, in the language spoken.
/// The details a format gives are technical and stay as they are.
pub fn explain(error: &BookError) -> String {
    match error {
        BookError::Io(error) => trouble(error),
        BookError::Format(detail) | BookError::NotFound(detail) => say::book_damaged(detail),
        BookError::Unsupported(detail) => say::book_unsupported(detail),
        BookError::Locked { tried: false } => say::BOOK_LOCKED.into(),
        BookError::Locked { tried: true } => say::BOOK_WRONG_PASSWORD.into(),
    }
}
