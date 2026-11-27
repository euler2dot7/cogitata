//! JPEG photographs decoded small.
//!
//! A page shown at the size of a window needs a photograph of perhaps a
//! million pixels; a scanner or a camera stored fifteen. A JPEG file
//! holds its picture as blocks of 8 x 8 pixels, each written as its
//! average and then ever finer detail - so a picture a half, a quarter
//! or an eighth of the size can be put together from the coarse part of
//! each block alone, without ever making the large one. That is all
//! this crate does: [`decode_at_least`].
//!
//! It reads the ordinary kind of JPEG - baseline, Huffman coded, grey or
//! colour (which is what scanners, cameras and nearly every PDF hold) -
//! and says `None` to anything else (progressive files, four inks,
//! twelve bits): the caller then decodes the file whole, with a decoder
//! that knows them all.
//!
//! The parts, each behind what the next needs of it and no more:
//!
//! * `frame` - the file's headers, read into what the picture is (its
//!   size, its components, its tables): the data the rest works from.
//! * `bits`, `huffman` - the compressed data as a run of bits, and the
//!   codes in it.
//! * `block` - a block's coarse part made into pixels.
//! * `scan` - the picture's blocks, in order, into a plane of samples
//!   for each component.
//! * `colour` - the planes into the pixels of the picture.

mod bits;
mod block;
mod colour;
mod frame;
mod huffman;
mod scan;

/// A picture decoded: its pixels row by row from the top, one byte each
/// (grey) or three (red, green, blue).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Bytes per pixel: 1 or 3.
    pub channels: u8,
    pub data: Vec<u8>,
}

/// Pictures with more pixels than this are not decoded (a guard against
/// files made to take memory).
const MAX_PIXELS: usize = 100_000_000;

/// The picture made smaller as it is decoded: to an eighth, a quarter
/// or a half of its size each way (rounded up) - the smallest of these
/// that is still at least `width` x `height`.
///
/// `None` if the file is not of the kind this crate reads, is damaged
/// beyond reading, or would not be made smaller at all: decode it whole
/// then.
pub fn decode_at_least(jpeg: &[u8], width: u32, height: u32) -> Option<Picture> {
    let frame = frame::Frame::parse(jpeg)?;
    if frame.width.checked_mul(frame.height)? > MAX_PIXELS {
        return None;
    }
    let reduction = [8usize, 4, 2].into_iter().find(|&by| {
        frame.width.div_ceil(by) >= width as usize && frame.height.div_ceil(by) >= height as usize
    })?;
    let layout = scan::Layout::new(&frame, reduction);
    let planes = scan::decode(jpeg, &frame, &layout)?;
    Some(colour::assemble(&frame, &planes, &layout))
}

/// The size of the picture in a JPEG file, whatever its kind.
pub fn size(jpeg: &[u8]) -> Option<(u32, u32)> {
    frame::size(jpeg).map(|(width, height)| (width as u32, height as u32))
}
