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
//! * `encoding.rs` - the file's bytes to text (UTF-8, UTF-16,
//!   windows-1251, KOI8-R, windows-1252).
//! * `build.rs` - the XML tree to chapters and a table of contents.
//! * `base64.rs` - the images.

mod base64;
mod book;
mod build;
mod encoding;

pub use book::Fb2Book;
