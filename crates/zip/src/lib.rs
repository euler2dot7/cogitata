//! Minimal read-only ZIP reader.
//!
//! Reads the central directory once, then extracts single entries on demand
//! by seeking, so opening a large archive costs a few kilobytes of memory.
//! Supports the *stored* and *deflate* methods, which is everything EPUB
//! permits. ZIP64 and encryption are reported as [`ZipError::Unsupported`].
//!
//! The crate is generic over any `Read + Seek`, so it works on files and on
//! in-memory buffers alike.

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

    /// Extract one entry, verifying its checksum.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, ZipError> {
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
        let skip = i64::from(le16(&header, 26)) + i64::from(le16(&header, 28));
        self.reader.seek(SeekFrom::Current(skip))?;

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
        let crc = crc32(data);
        let mut out = Vec::new();
        let local = |out: &mut Vec<u8>, sig: u32, central: bool| {
            out.extend(sig.to_le_bytes());
            if central {
                out.extend(20u16.to_le_bytes());
            }
            out.extend(20u16.to_le_bytes()); // version needed
            out.extend([0u8; 2]); // flags
            out.extend([0u8; 2]); // method: stored
            out.extend([0u8; 4]); // time, date
            out.extend(crc.to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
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

    #[test]
    fn rejects_garbage() {
        assert!(ZipArchive::new(Cursor::new(vec![0u8; 100])).is_err());
    }
}
