//! CPU renderer.
//!
//! Paints into a plain `&mut [u32]` of `0x00RRGGBB` pixels, the format
//! window systems hand out for software presentation. No GPU, no retained
//! scene: a page is a few hundred glyph blits, which takes well under a
//! millisecond and keeps the process small.
//!
//! * [`Canvas`] - the pixel buffer and its primitive operations.
//! * [`draw_text`] - one line of text; reusable for any UI chrome.
//! * [`paint_page`] - a laid-out [`cogitata_layout::Page`].
//! * [`Bitmap`] and the `decode_*` functions - images (with the `images`
//!   feature, which is on by default).

mod bitmap;
mod canvas;
mod page;
mod png;
mod printed;
mod text;
mod theme;

#[cfg(feature = "images")]
pub use bitmap::{decode_jpeg, decode_jpeg_at_least, decode_scaled, decode_size};
pub use bitmap::{encode_png, Bitmap};
pub use canvas::{Canvas, PixelOrder};
pub use page::{paint_page, ImageProvider};
pub use png::encode_png_plain;
pub use printed::empty_margins;
pub use text::draw_text;
pub use theme::{Color, Theme};
