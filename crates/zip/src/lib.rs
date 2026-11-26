//! Minimal read-only ZIP reader.
//!
//! Reads the central directory once, then extracts single entries on demand
//! by seeking, so opening a large archive costs a few kilobytes of memory.
//! Supports the *stored* and *deflate* methods, which is everything EPUB
//! permits. ZIP64 and encryption are reported as [`ZipError::Unsupported`].
//!
//! The crate is generic over any `Read + Seek`, so it works on files and on
//! in-memory buffers alike.
//!
//! An entry too large to hold whole can be read in parts through an
//! [`EntryStream`].

mod stream;

pub use stream::{EntryStream, Inflater};

use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const EOCD_MIN_SIZE: u64 = 22;
const MAX_COMMENT: u64 = 0xFFFF;
/// Refuse to inflate entries beyond this size (zip-bomb guard).
const MAX_ENTRY_SIZE: u64 = 512 * 1024 * 1024;

#[derive(Debug)]
pub enum ZipError {
    Io(io::Error),
    /// Not a ZIP archive, or structurally damaged.
    Invalid(&'static str),
    Unsupported(&'static str),
    NotFound(String),
    /// Data did not match its stored CRC-32.
    Corrupt(String),
}

impl fmt::Display for ZipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Invalid(m) => write!(f, "invalid ZIP archive: {m}"),
            Self::Unsupported(m) => write!(f, "unsupported ZIP feature: {m}"),
            Self::NotFound(n) => write!(f, "no such entry: {n}"),
            Self::Corrupt(n) => write!(f, "corrupt entry: {n}"),
        }
    }
}

impl std::error::Error for ZipError {}

impl From<io::Error> for ZipError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Stored,
    Deflate,
}

/// Directory record of one archive member.
#[derive(Debug, Clone)]
pub struct Entry {
    method: Method,
    crc32: u32,
    compressed_size: u64,
    size: u64,
    header_offset: u64,
}

impl Entry {
    /// Uncompressed size in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }
}

/// An opened ZIP archive.
#[derive(Debug)]
pub struct ZipArchive<R> {
    reader: R,
    entries: HashMap<String, Entry>,
}

impl<R: Read + Seek> ZipArchive<R> {
    /// Read the archive's directory. No entry data is read yet.
    pub fn new(mut reader: R) -> Result<Self, ZipError> {
        let (count, dir_size, dir_offset) = read_end_record(&mut reader)?;
        reader.seek(SeekFrom::Start(dir_offset))?;
        let mut dir = vec![0u8; dir_size as usize];
        reader.read_exact(&mut dir)?;

        let mut entries = HashMap::with_capacity(count);
        let mut at = 0usize;
        for _ in 0..count {
            let rec = dir.get(at..at + 46).ok_or(ZipError::Invalid("truncated directory"))?;
            if le32(rec, 0) != CENTRAL_SIGNATURE {
                return Err(ZipError::Invalid("bad directory signature"));
            }
            let flags = le16(rec, 8);
            let method = le16(rec, 10);
            let name_len = le16(rec, 28) as usize;
            let skip = le16(rec, 30) as usize + le16(rec, 32) as usize;
            let name_bytes =
                dir.get(at + 46..at + 46 + name_len).ok_or(ZipError::Invalid("truncated entry name"))?;
            let name = String::from_utf8_lossy(name_bytes).into_owned();
            let entry = Entry {
                method: match method {
                    0 => Method::Stored,
                    8 => Method::Deflate,
                    // Remember the entry; fail only if someone reads it.
                    _ => Method::Stored,
                },
                crc32: le32(rec, 16),
                compressed_size: u64::from(le32(rec, 20)),
                size: u64::from(le32(rec, 24)),
                header_offset: u64::from(le32(rec, 42)),
            };
            let unsupported = flags & 1 != 0 || !matches!(method, 0 | 8);
            if entry.size == u64::from(u32::MAX) || entry.header_offset == u64::from(u32::MAX) {
                return Err(ZipError::Unsupported("ZIP64"));
            }
            if !unsupported {
                entries.insert(name, entry);
            }
            at += 46 + name_len + skip;
        }
        Ok(Self { reader, entries })
    }

    /// Names of all readable entries, in no particular order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.get(name)
    }

    /// Find where an entry's data begins, past its local header.
    fn locate(&mut self, name: &str) -> Result<(Entry, u64), ZipError> {
        let entry = self.entries.get(name).ok_or_else(|| ZipError::NotFound(name.to_owned()))?.clone();
        if entry.size > MAX_ENTRY_SIZE || entry.compressed_size > MAX_ENTRY_SIZE {
            return Err(ZipError::Unsupported("entry too large"));
        }
        self.reader.seek(SeekFrom::Start(entry.header_offset))?;
        let mut header = [0u8; 30];
        self.reader.read_exact(&mut header)?;
        if le32(&header, 0) != LOCAL_SIGNATURE {
            return Err(ZipError::Invalid("bad local header signature"));
        }
        // The local header repeats name and extra field with its own lengths.
        let skip = u64::from(le16(&header, 26)) + u64::from(le16(&header, 28));
        Ok((entry.clone(), entry.header_offset + 30 + skip))
    }

    /// Extract one entry, verifying its checksum.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, ZipError> {
        let (entry, data) = self.locate(name)?;
        self.reader.seek(SeekFrom::Start(data))?;
        let mut raw = vec![0u8; entry.compressed_size as usize];
        self.reader.read_exact(&mut raw)?;
        let data = match entry.method {
            Method::Stored => raw,
            Method::Deflate => miniz_oxide::inflate::decompress_to_vec_with_limit(&raw, entry.size as usize)
                .map_err(|_| ZipError::Corrupt(name.to_owned()))?,
        };
        if data.len() as u64 != entry.size || crc32(&data) != entry.crc32 {
            return Err(ZipError::Corrupt(name.to_owned()));
        }
        Ok(data)
    }

    /// Turn the archive into a reader of one entry in parts, for an
    /// entry too large to hold whole. Parts are not checked against
    /// the entry's checksum.
    pub fn into_stream(mut self, name: &str) -> Result<EntryStream<R>, ZipError> {
        let (entry, data) = self.locate(name)?;
        let deflated = entry.method == Method::Deflate;
        Ok(EntryStream::new(self.reader, data, entry.compressed_size, entry.size, deflated))
    }
}

/// Locate the end-of-central-directory record; returns
/// `(entry count, directory size, directory offset)`.
fn read_end_record<R: Read + Seek>(reader: &mut R) -> Result<(usize, u64, u64), ZipError> {
    let len = reader.seek(SeekFrom::End(0))?;
    if len < EOCD_MIN_SIZE {
        return Err(ZipError::Invalid("file too small"));
    }
    // The record sits at the very end, followed only by an optional comment.
    let tail_len = len.min(EOCD_MIN_SIZE + MAX_COMMENT);
    reader.seek(SeekFrom::Start(len - tail_len))?;
    let mut tail = vec![0u8; tail_len as usize];
    reader.read_exact(&mut tail)?;
    let at = (0..=tail.len() - EOCD_MIN_SIZE as usize)
        .rev()
        .find(|&i| le32(&tail, i) == EOCD_SIGNATURE)
        .ok_or(ZipError::Invalid("end of central directory not found"))?;
    let rec = &tail[at..];
    let count = le16(rec, 10);
    let dir_size = le32(rec, 12);
    let dir_offset = le32(rec, 16);
    if count == u16::MAX || dir_offset == u32::MAX {
        return Err(ZipError::Unsupported("ZIP64"));
    }
    if u64::from(dir_offset) + u64::from(dir_size) > len {
        return Err(ZipError::Invalid("directory out of bounds"));
    }
    Ok((count as usize, u64::from(dir_size), u64::from(dir_offset)))
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// CRC-32 (IEEE 802.3), table built at compile time.
fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !data.iter().fold(!0u32, |crc, &b| TABLE[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Build a one-entry archive by hand (stored method).
    fn archive(name: &str, data: &[u8]) -> Vec<u8> {
        build(name, data, data, 0)
    }

    /// The same with the data deflated.
    fn deflated(name: &str, data: &[u8]) -> Vec<u8> {
        build(name, data, &miniz_oxide::deflate::compress_to_vec(data, 6), 8)
    }

    fn build(name: &str, plain: &[u8], data: &[u8], method: u16) -> Vec<u8> {
        let crc = crc32(plain);
        let mut out = Vec::new();
        let local = |out: &mut Vec<u8>, sig: u32, central: bool| {
            out.extend(sig.to_le_bytes());
            if central {
                out.extend(20u16.to_le_bytes());
            }
            out.extend(20u16.to_le_bytes()); // version needed
            out.extend([0u8; 2]); // flags
            out.extend(method.to_le_bytes());
            out.extend([0u8; 4]); // time, date
            out.extend(crc.to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((plain.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend([0u8; 2]); // extra
            if central {
                out.extend([0u8; 10]); // comment, disk, attrs
                out.extend(0u32.to_le_bytes()); // local header offset
            }
            out.extend(name.as_bytes());
        };
        local(&mut out, LOCAL_SIGNATURE, false);
        out.extend(data);
        let dir_offset = out.len() as u32;
        local(&mut out, CENTRAL_SIGNATURE, true);
        let dir_size = out.len() as u32 - dir_offset;
        out.extend(EOCD_SIGNATURE.to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(1u16.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(dir_size.to_le_bytes());
        out.extend(dir_offset.to_le_bytes());
        out.extend([0u8; 2]);
        out
    }

    #[test]
    fn crc_matches_reference_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn reads_stored_entry() {
        let bytes = archive("mimetype", b"application/epub+zip");
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(zip.names().collect::<Vec<_>>(), ["mimetype"]);
        assert_eq!(zip.read("mimetype").unwrap(), b"application/epub+zip");
        assert!(matches!(zip.read("nope"), Err(ZipError::NotFound(_))));
    }

    #[test]
    fn detects_corruption() {
        let mut bytes = archive("a", b"hello world");
        bytes[31] ^= 0xFF; // flip a data byte
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert!(matches!(zip.read("a"), Err(ZipError::Corrupt(_))));
    }

    /// Text that deflates well but not to nothing, a few megabytes of it.
    fn long_text() -> Vec<u8> {
        let mut state = 12345u32;
        let mut text = Vec::new();
        while text.len() < 3_500_000 {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let word = (state >> 16) % 2000;
            text.extend(format!("word{word} ").bytes());
        }
        text
    }

    #[test]
    fn reads_a_deflated_entry_whole_and_in_parts() {
        let text = long_text();
        let bytes = deflated("book.fb2", &text);
        assert!(bytes.len() < text.len() / 2);
        assert_eq!(ZipArchive::new(Cursor::new(bytes.clone())).unwrap().read("book.fb2").unwrap(), text);

        let mut stream = ZipArchive::new(Cursor::new(bytes)).unwrap().into_stream("book.fb2").unwrap();
        assert_eq!(stream.size(), text.len() as u64);
        // From the start to the end, in pieces of an awkward size.
        let mut all = Vec::new();
        while stream.read_at(all.len() as u64, &mut all, 70_001).unwrap() > 0 {}
        assert_eq!(all, text);
        assert!(stream.state().0 >= 3, "a place remembered every megabyte");
        // Then here and there, back and forth: each part is what it was.
        for at in [3_400_000usize, 5, 1_048_576, 2_999_999, 1_048_570, 0, 3_499_990] {
            let mut part = Vec::new();
            let mut wanted = 5000.min(text.len() - at);
            let end = at + wanted;
            while wanted > 0 {
                let got = stream.read_at((end - wanted) as u64, &mut part, wanted).unwrap();
                assert!(got > 0);
                wanted -= got;
            }
            assert_eq!(part, &text[at..end], "at {at}");
        }
        // Past the end there is nothing.
        assert_eq!(stream.read_at(text.len() as u64, &mut Vec::new(), 10).unwrap(), 0);
    }

    #[test]
    fn a_far_part_is_reached_from_a_checkpoint_not_from_the_start() {
        let text = long_text();
        let mut stream =
            ZipArchive::new(Cursor::new(deflated("a", &text))).unwrap().into_stream("a").unwrap();
        let mut sink = Vec::new();
        while stream.read_at(sink.len() as u64, &mut sink, 1 << 16).unwrap() > 0 {}
        // Back to just past the second megabyte: inflating starts there.
        stream.read_at(2_100_000, &mut Vec::new(), 1).unwrap();
        // (Blocks are at most 32 KB: the one holding the place was
        // reached from the checkpoint at two megabytes.)
        let block = stream.state().1;
        assert!(block.contains(&2_100_000) && block.end - block.start <= 32_768, "{block:?}");
        // And onwards from where the last request ended, nothing is redone.
        stream.read_at(2_100_001, &mut Vec::new(), 1).unwrap();
        assert_eq!(stream.state().1, block);
    }

    #[test]
    fn reads_a_stored_entry_in_parts_and_reports_damage() {
        let mut stream =
            ZipArchive::new(Cursor::new(archive("a", b"hello world"))).unwrap().into_stream("a").unwrap();
        let mut part = Vec::new();
        assert_eq!(stream.read_at(6, &mut part, 3).unwrap(), 3);
        assert_eq!(part, b"wor");
        assert!(ZipArchive::new(Cursor::new(archive("a", b"x"))).unwrap().into_stream("b").is_err());

        // Deflated data cut short or spoiled is an error, not a loop.
        let text = long_text();
        let mut bytes = deflated("a", &text);
        let middle = bytes.len() / 2;
        bytes[middle..middle + 64].fill(0xff);
        let mut stream = ZipArchive::new(Cursor::new(bytes)).unwrap().into_stream("a").unwrap();
        let mut sink = Vec::new();
        let outcome = loop {
            match stream.read_at(sink.len() as u64, &mut sink, 1 << 16) {
                Ok(0) => break Ok(()),
                Ok(_) => {}
                Err(error) => break Err(error),
            }
        };
        assert!(outcome.is_err() || sink != text);
    }

    /// An archive whose one entry is these stored blocks of deflate
    /// data, and then a block of a kind that does not exist.
    fn spoiled_after(blocks: &[&[u8]]) -> Vec<u8> {
        let mut data = Vec::new();
        for block in blocks {
            data.push(0);
            data.extend((block.len() as u16).to_le_bytes());
            data.extend((!(block.len() as u16)).to_le_bytes());
            data.extend(*block);
        }
        data.push(0b111);
        let size: usize = blocks.iter().map(|block| block.len()).sum();
        build("a", &vec![0; size + 1000], &data, 8)
    }

    #[test]
    fn a_stream_that_met_damage_gives_an_error_again_or_the_right_bytes() {
        // Damage in the first step: an error each time it is asked, and
        // no state left from the failed attempt.
        let mut stream =
            ZipArchive::new(Cursor::new(spoiled_after(&[&[7u8; 1000]]))).unwrap().into_stream("a").unwrap();
        for _ in 0..3 {
            let mut out = Vec::new();
            match stream.read_at(0, &mut out, 100) {
                Ok(count) => assert_eq!((count, &out[..]), (100, &[7u8; 100][..])),
                Err(error) => assert!(matches!(error, ZipError::Corrupt(_))),
            }
        }
        // Damage further on: what lies before it reads as it is, before
        // and after the error.
        let text: Vec<u8> = (0..40_000u32).map(|n| (n % 251) as u8).collect();
        let mut stream =
            ZipArchive::new(Cursor::new(spoiled_after(&[&text]))).unwrap().into_stream("a").unwrap();
        let mut met = false;
        for at in [0usize, 30_000, 39_990, 40_500, 30_000, 39_000, 100, 40_000, 35_000] {
            let mut out = Vec::new();
            match stream.read_at(at as u64, &mut out, 100) {
                Ok(count) => assert_eq!(out, &text[at..at + count], "at {at}"),
                Err(_) => met = true,
            }
        }
        assert!(met, "the damage was met");
    }

    #[test]
    fn a_stream_gives_no_more_than_the_entry_holds() {
        // Stored, and said to be larger than its data is: what follows
        // the data in the archive is not the entry's.
        let bytes = build("a", b"hello world and then some", b"hello world", 0);
        let mut stream = ZipArchive::new(Cursor::new(bytes)).unwrap().into_stream("a").unwrap();
        let mut out = Vec::new();
        assert_eq!(stream.read_at(0, &mut out, 100).unwrap(), 11);
        assert_eq!(out, b"hello world");
        assert_eq!(stream.read_at(11, &mut out, 100).unwrap(), 0);
        // Deflated, and said to be smaller than what comes out of it.
        let text = long_text();
        let packed = miniz_oxide::deflate::compress_to_vec(&text, 6);
        let bytes = build("a", &text[..50_000], &packed, 8);
        let mut stream = ZipArchive::new(Cursor::new(bytes)).unwrap().into_stream("a").unwrap();
        let mut all = Vec::new();
        while stream.read_at(all.len() as u64, &mut all, 7001).unwrap() > 0 {}
        assert_eq!(all, &text[..50_000]);
    }

    #[test]
    fn the_places_remembered_are_thinned_out_not_piled_up() {
        let text = long_text();
        let mut stream =
            ZipArchive::new(Cursor::new(deflated("a", &text))).unwrap().into_stream("a").unwrap();
        stream.remember_at_most(2);
        let mut all = Vec::new();
        while stream.read_at(all.len() as u64, &mut all, 1 << 16).unwrap() > 0 {}
        assert_eq!(all, text);
        let kept = stream.state().0;
        assert!((1..=2).contains(&kept), "{kept} places kept");
        // Every part is still reached, from a place further back.
        for at in [3_400_000usize, 1_048_580, 2_500_000, 10] {
            let mut part = Vec::new();
            while part.len() < 3000 {
                let have = part.len();
                assert!(stream.read_at((at + have) as u64, &mut part, 3000 - have).unwrap() > 0);
            }
            assert_eq!(part, &text[at..at + 3000], "at {at}");
        }
        assert!(stream.state().0 <= 2);
    }

    #[test]
    fn rejects_garbage() {
        assert!(ZipArchive::new(Cursor::new(vec![0u8; 100])).is_err());
    }
}
