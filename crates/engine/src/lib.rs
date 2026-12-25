//! The reading session - everything a reader does, with no UI attached.
//!
//! [`Session`] is a facade over the lower crates: it owns an open book, the
//! current chapter and its layout, and exposes reader-level operations
//! (turn the page, follow a link, go back, change the font size, paint).
//! A front end only translates input events into these calls and shows the
//! pixels, so a GTK, Qt, terminal or test front end can reuse it unchanged.
//!
//! The session is format-agnostic: it sees books only through
//! [`cogitata_model::BookSource`].

mod contents;
mod export;
mod help;
mod images;
mod marker;
mod note;
mod outline;
mod pagemap;
mod search;
mod session;
mod settings;
mod stretch;
mod trouble;

pub use cogitata_layout::{Hyphenator, NoHyphenation};
pub use help::{HelpSection, Press};
pub use note::Excerpt;
pub use outline::Outline;
pub use pagemap::BookPages;
pub use search::{words_around, Found};
pub use session::{Activation, NoSuchPlace, PageInfo, Session};
pub use settings::{PageMode, ViewSettings};
pub use stretch::Stretch;
pub use trouble::explain;

#[cfg(test)]
mod tests;
