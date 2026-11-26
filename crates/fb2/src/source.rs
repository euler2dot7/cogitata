//! Where the XML of a book is read from.
//!
//! An FB2 book is one XML file, on its own or inside a ZIP archive.
//! The rest of the backend does not care which: it asks a [`Source`]
//! for bytes of the XML from some offset on. That is all it needs to
//! read the text once from the start, and to come back later for a
//! picture near the end, without the file ever being held whole.

use std::io::{Read, Seek, SeekFrom};

use cogitata_model::{BookError, Result};
use cogitata_zip::EntryStream;

/// The bytes of a book's XML, readable from any offset.
pub(crate) trait Source {
    /// Append to `out` bytes from offset `at` on: at least one, unless
    /// `at` is at or past the end, and at most `max`. Returns how many.
    /// Reading on from where the last call ended is cheap; going back
    /// may not be.
    fn read_at(&mut self, at: u64, out: &mut Vec<u8>, max: usize) -> Result<usize>;
}

/// An XML file as it is: on disk, or in memory.
pub(crate) struct Plain<R>(pub R);

impl<R: Read + Seek> Source for Plain<R> {
    fn read_at(&mut self, at: u64, out: &mut Vec<u8>, max: usize) -> Result<usize> {
        self.0.seek(SeekFrom::Start(at))?;
        let from = out.len();
        out.resize(from + max, 0);
        let mut count = 0;
        // A read may give less than asked; none at all is the end.
        while count < max {
            match self.0.read(&mut out[from + count..])? {
                0 => break,
                read => count += read,
            }
        }
        out.truncate(from + count);
        Ok(count)
    }
}

/// An XML file inside a ZIP archive, inflated as it is read.
impl<R: Read + Seek> Source for EntryStream<R> {
    fn read_at(&mut self, at: u64, out: &mut Vec<u8>, max: usize) -> Result<usize> {
        EntryStream::read_at(self, at, out, max).map_err(|error| BookError::Format(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn a_plain_file_is_read_from_any_offset() {
        let mut source = Plain(Cursor::new(b"0123456789".to_vec()));
        let mut out = b"x".to_vec();
        assert_eq!(source.read_at(7, &mut out, 100).unwrap(), 3);
        assert_eq!(out, b"x789");
        assert_eq!(source.read_at(2, &mut out, 2).unwrap(), 2);
        assert_eq!(out, b"x78923");
        assert_eq!(source.read_at(10, &mut out, 5).unwrap(), 0);
        assert_eq!(source.read_at(99, &mut out, 5).unwrap(), 0);
    }
}
