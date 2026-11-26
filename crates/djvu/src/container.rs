//! The outside of a DjVu file: a list of labelled chunks (the IFF
//! layout), and for a book of many pages a directory of its parts.
//!
//! A one-page file is a single form `DJVU`. A book is a form `DJVM`
//! whose first chunk, `DIRM`, lists the forms that follow: the pages
//! (`DJVU`), and what pages share (`DJVI`: a dictionary of letter
//! shapes used by several pages, which include it by name).

use crate::bzz;
use crate::source::Source;

/// A chunk: its four-letter name and its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chunk {
    pub name: [u8; 4],
    pub data: Vec<u8>,
}

/// Cut the inside of a form into its chunks. Damaged ends are dropped.
pub(crate) fn chunks(mut data: &[u8]) -> Vec<Chunk> {
    let mut found = Vec::new();
    while data.len() >= 8 {
        let name = [data[0], data[1], data[2], data[3]];
        let length = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
        let end = (8 + length).min(data.len());
        found.push(Chunk { name, data: data[8..end].to_vec() });
        // Chunks start at even places.
        data = data.get(8 + length + length % 2..).unwrap_or(&[]);
    }
    found
}

/// What a part of a book is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Page,
    /// Shared by pages that include it.
    Shared,
    Other,
}

/// One part of a book, as its directory lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    /// The name pages include it by.
    pub id: String,
    pub role: Role,
    /// Where its form starts in the file, and how long it is.
    pub offset: usize,
    pub size: usize,
}

/// The parts of a file. `None` if it is not a DjVu file this reads
/// (among them the old "indirect" books, kept as one file per page).
pub(crate) fn parts(source: &Source) -> Option<Vec<Part>> {
    let head = source.read(0, 16);
    if head.get(..8)? != b"AT&TFORM" {
        return None;
    }
    let length = u32::from_be_bytes(head.get(8..12)?.try_into().ok()?) as usize;
    match head.get(12..16)? {
        // A single page: the whole file is the one part.
        b"DJVU" => Some(vec![Part { id: String::new(), role: Role::Page, offset: 4, size: length + 8 }]),
        b"DJVM" => {
            // The directory comes first.
            let chunk = source.read(16, 8);
            if chunk.get(..4)? != b"DIRM" {
                return None;
            }
            let size = u32::from_be_bytes(chunk.get(4..8)?.try_into().ok()?) as usize;
            directory(&source.read(24, size.min(64 * 1024 * 1024)))
        }
        _ => None,
    }
}

fn directory(data: &[u8]) -> Option<Vec<Part>> {
    let bundled = data.first()? & 0x80 != 0;
    let count = usize::from(u16::from_be_bytes([*data.get(1)?, *data.get(2)?]));
    if !bundled {
        return None;
    }
    let offset = |index: usize| {
        let at = 3 + index * 4;
        data.get(at..at + 4)
            .map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
    };
    // The rest is compressed: sizes, kinds, then names.
    let rest = bzz::decode(data.get(3 + count * 4..)?);
    let size = |index: usize| {
        rest.get(index * 3..index * 3 + 3)
            .map(|b| usize::from(b[0]) << 16 | usize::from(b[1]) << 8 | usize::from(b[2]))
    };
    let mut names = rest.get(count * 4..)?.split(|&byte| byte == 0);
    let mut parts = Vec::with_capacity(count);
    for index in 0..count {
        let flags = *rest.get(count * 3 + index)?;
        let id = String::from_utf8_lossy(names.next()?).into_owned();
        // A part may also have a file name and a title; not used here.
        for has in [0x80, 0x40] {
            if flags & has != 0 {
                names.next();
            }
        }
        let role = match flags & 0x3f {
            1 => Role::Page,
            0 => Role::Shared,
            _ => Role::Other,
        };
        parts.push(Part { id, role, offset: offset(index)?, size: size(index)? });
    }
    Some(parts)
}

/// The chunks of a part: its form's kind ("DJVU", "DJVI") and contents.
pub(crate) fn read_part(source: &Source, part: &Part) -> Option<([u8; 4], Vec<Chunk>)> {
    let data = source.read(part.offset, part.size.max(12));
    if data.get(..4)? != b"FORM" {
        return None;
    }
    let length = u32::from_be_bytes(data.get(4..8)?.try_into().ok()?) as usize;
    let kind: [u8; 4] = data.get(8..12)?.try_into().ok()?;
    // The directory's size is not always right; the form's own is.
    let data = if length + 8 > data.len() { source.read(part.offset, length + 8) } else { data };
    Some((kind, chunks(data.get(12..(length + 8).min(data.len()))?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_forms_into_chunks() {
        // An odd-sized chunk is followed by a byte of padding.
        let data = b"INFO\0\0\0\x03abc\0Sjbz\0\0\0\x02xyTXTz\0\0\0\x09cut";
        let found = chunks(data);
        let names: Vec<&[u8]> = found.iter().map(|chunk| &chunk.name[..]).collect();
        assert_eq!(names, [b"INFO", b"Sjbz", b"TXTz"]);
        assert_eq!(
            (&found[0].data[..], &found[1].data[..], &found[2].data[..]),
            (&b"abc"[..], &b"xy"[..], &b"cut"[..])
        );
        assert!(chunks(b"INF").is_empty());
    }

    #[test]
    fn a_single_page_is_one_part() {
        let mut file = b"AT&TFORM\0\0\0\x10DJVUINFO\0\0\0\x04abcd".to_vec();
        let source = Source::Memory(file.clone());
        let found = parts(&source).unwrap();
        assert_eq!((found.len(), found[0].role, found[0].offset), (1, Role::Page, 4));
        let (kind, inside) = read_part(&source, &found[0]).unwrap();
        assert_eq!((&kind, inside.len(), &inside[0].name), (b"DJVU", 1, b"INFO"));
        file[0] = b'X';
        assert!(parts(&Source::Memory(file)).is_none());
    }
}
