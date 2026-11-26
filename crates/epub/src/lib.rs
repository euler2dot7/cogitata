//! EPUB 2 / EPUB 3 backend.
//!
//! [`EpubBook`] implements [`cogitata_model::BookSource`]. Opening a book reads
//! only the package file and the table of contents; each chapter is parsed
//! when asked for and handed to the caller, so memory use is bounded by one
//! chapter rather than by the size of the book.
//!
//! Internally the crate is a pipeline of small, separately testable steps:
//!
//! ```text
//! Container ──► package (OPF) ──► toc (nav / NCX)
//!     │
//!     └─► chapter XHTML ──► markup tree ──► style cascade ──► flow builder ──► Chapter
//! ```
//!
//! Storage is abstracted behind [`Container`], so a book can come from a
//! `.epub` file ([`ZipContainer`]), an unpacked directory ([`DirContainer`])
//! or anything else that can return bytes for a path.

mod book;
mod container;
mod flow;
mod package;
mod path;
mod style;
mod toc;

pub use book::EpubBook;
pub use container::{Container, DirContainer, ZipContainer};
