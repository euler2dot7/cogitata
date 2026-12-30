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
#[cfg(feature = "fixed-pages")]
mod paged;
mod pagemap;
#[cfg(feature = "fixed-pages")]
mod pageview;
mod progress;
#[cfg(feature = "fixed-pages")]
mod results;
mod search;
mod session;
mod settings;
mod stretch;
mod trouble;

pub use cogitata_layout::{Hyphenator, NoHyphenation};
pub use help::{HelpSection, Press};
pub use note::Excerpt;
pub use outline::Outline;
#[cfg(feature = "fixed-pages")]
pub use paged::{fold, Ahead, PageText, Paged};
pub use pagemap::BookPages;
#[cfg(feature = "fixed-pages")]
pub use pageview::{Arrangement, Finished, Frame, Limits, Margins, PageView, Trimming, Wanted, Zoom};
pub use progress::{marks as progress_marks, read as progress_read, Mark, ProgressLine};
#[cfg(feature = "fixed-pages")]
pub use results::{Place, Results};
pub use search::{words_around, Found};
pub use session::{Activation, NoSuchPlace, PageInfo, Session};
pub use settings::{PageMode, ViewSettings};
pub use stretch::Stretch;
pub use trouble::explain;

#[cfg(test)]
mod tests;
