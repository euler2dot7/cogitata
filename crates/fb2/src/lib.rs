//! FictionBook 2 (`.fb2`, `.fb2.zip`, `.fbz`) backend.
//!
//! An FB2 book is a single XML file: a `<description>` with the metadata,
//! one or more `<body>` elements holding nested `<section>`s, and the
//! images as base64 text in `<binary>` elements. The format is described
//! by a published XML schema (FictionBook 2.0 to 2.2); it has no
//! stylesheets, so how a title or a poem looks is decided here.
//!
//! [`Fb2Book`] implements [`cogitata_model::BookSource`], so the rest of the
//! reader does not know or care that the book is not an EPUB.
//!
//! The file is not held whole (but for the rare one in UTF-16, which is
//! turned into UTF-8 in memory and read from there). Reading is layered,
//! each layer behind its own small interface:
//!
//! * `source.rs` - where the XML's bytes come from: a file, memory, or
//!   an entry of a ZIP archive inflated as it is read.
//! * `encoding.rs` - bytes to text, as they arrive (UTF-8,
//!   windows-1251, KOI8-R, windows-1252; UTF-16 is read whole).
//! * `scan.rs` - the text cut into whole pieces: the description, the
//!   sections of each body.
//! * `build.rs` - a piece (as an XML tree) to chapters and a table of
//!   contents.
//! * `binaries.rs`, `base64.rs` - the pictures, read from the file
//!   when one is shown.
//! * `book.rs` - [`Fb2Book`], which puts these together.

mod base64;
mod binaries;
mod book;
mod build;
mod encoding;
mod scan;
mod source;

pub use book::Fb2Book;
