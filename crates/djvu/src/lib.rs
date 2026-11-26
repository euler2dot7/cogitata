//! DjVu backend: decodes the pages of scanned books.
//!
//! DjVu is a format made for scans. A page is not one picture but
//! layers, each compressed the way that suits it:
//!
//! * the **mask** - the print, black-and-white at full resolution. Its
//!   letter shapes are stored once and placed many times (`jb2.rs`);
//! * a **background** and the **colour of the ink** - pictures at a
//!   lower resolution, stored as wavelets (`iw44.rs`);
//! * the **text** a machine read off the page, with the place of every
//!   word, and the book's bookmarks (`text.rs`).
//!
//! Everything is coded with one arithmetic coder (`zp.rs`), on which a
//! general-purpose compression is built as well (`bzz.rs`). The file
//! itself is a list of labelled chunks (`container.rs`), read from disk
//! as they are wanted (`source.rs`).
//!
//! `document.rs` finds a page's layers and decodes them, `render.rs`
//! puts them together at the size asked for, and `book.rs` presents
//! the whole as a [`cogitata_model::BookSource`] of fixed pages
//! ([`cogitata_model::PageSource`]): [`DjvuBook`]. The reader shows it
//! with the same page view it has for PDF - zoom, trimming, night
//! colours, search and selection all come from there.
//!
//! Written from the published description of the format (the DjVu 3
//! specification). Not read: files kept as one file per page
//! ("indirect"), pages stored turned, and the annotations.

mod book;
mod bzz;
mod container;
mod document;
mod iw44;
mod jb2;
mod render;
mod source;
mod text;
mod zp;

pub use book::DjvuBook;
