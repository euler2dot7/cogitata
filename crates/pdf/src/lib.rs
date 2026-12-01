//! PDF backend: draws the pages of a PDF, or reads its text.
//!
//! A PDF describes pages: every glyph, line and picture has its place
//! on a sheet. There are two ways to read one, and both are here.
//!
//! **As pages** ([`PdfPages`], drawn by [`Native`]): the renderer in
//! `render/` runs each page's drawing program and paints what it says -
//! text in the file's own fonts (TrueType, CFF, Type 1, Type 3),
//! vector graphics, pictures (raw, JPEG through a decoder lent by the
//! application, and the two encodings scans come in: fax and JBIG2),
//! colours, clips, opacity, and the highlights and stamps added on top.
//! It is written for books and papers; what it leaves out for now is
//! listed in `render/page.rs` (shadings, patterns, soft masks, JPEG 2000
//! pictures).
//!
//! **As text** ([`PdfBook`]): the text is taken out of the pages and
//! handed to the reader as ordinary paragraphs, so that font size, line
//! width, highlights and notes work as for any other book. The look of
//! the pages is then gone, and a scan without a text layer has nothing
//! to read.
//!
//! Both share the reading of the file itself:
//!
//! * `object.rs` - PDF's data types and their syntax.
//! * `source.rs` - the file's bytes, read from disk only as needed.
//! * `file.rs` - where the objects are (cross-reference tables and
//!   streams, object streams), with repair of damaged files.
//! * `filter.rs` - stream encodings (Flate, LZW, ASCII85...).
//! * `font.rs`, `cmap.rs`, `glyphs.rs` - what character codes mean.
//! * `colour.rs`, `matrix.rs` - colour spaces; transformations.
//! * `content.rs`, `text.rs` - a page's text, in reading order.
//! * `image.rs`, `language.rs` - pictures and language for the text view.
//! * `book.rs` - pages, bookmarks, chapters: the [`PdfBook`].
//! * `pages.rs` - the page view: [`PdfPages`] and [`PageRenderer`].
//! * `render/` - the renderer: [`Native`].

mod book;
mod cmap;
mod colour;
mod content;
mod crypt;
mod file;
mod filter;
mod font;
mod glyphs;
mod image;
mod language;
mod matrix;
mod object;
mod pages;
mod recent;
mod render;
mod security;
mod source;
mod text;

pub use book::PdfBook;
pub use pages::{PageRenderer, PdfPages};
#[doc(hidden)]
pub use render::decode_jbig2;
pub use render::{FontRequest, JpegDecoder, Native, Pixels, SubstituteFonts};
