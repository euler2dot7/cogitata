//! The hidden text of a page (from character recognition) and the
//! book's bookmarks: both stored BZZ-compressed, both simple lists.

use crate::bzz;

/// A word of a page's text with the box it occupies, in the page's own
/// pixels, from the top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Word {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub text: String,
}

/// The kinds of zones the text is divided into, outermost first.
const WORD: u8 = 6;
const LINE: u8 = 5;

struct Zone {
    kind: u8,
    /// Left, bottom (from the page's bottom), width, height.
    rect: [i32; 4],
    start: usize,
    length: usize,
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bytes(&mut self, count: usize) -> Option<usize> {
        let bytes = self.data.get(self.at..self.at + count)?;
        self.at += count;
        Some(bytes.iter().fold(0, |value, &byte| value << 8 | usize::from(byte)))
    }

    /// A 16-bit number stored with 0x8000 added, so that it may be
    /// negative.
    fn offset(&mut self) -> Option<i32> {
        Some(self.bytes(2)? as i32 - 0x8000)
    }
}

/// The words of a page from its `TXTz` chunk; `page_height` in pixels.
/// A page whose text is not divided into words gives its lines.
pub(crate) fn words(chunk: &[u8], page_height: i32) -> Vec<Word> {
    let data = bzz::decode(chunk);
    let mut reader = Reader { data: &data, at: 0 };
    let Some(length) = reader.bytes(3) else {
        return Vec::new();
    };
    let Some(text) = data.get(3..3 + length) else {
        return Vec::new();
    };
    // After the text: a version byte, then the zones.
    reader.at = 3 + length + 1;
    let mut zones = Vec::new();
    if read_zone(&mut reader, None, None, &mut zones, 0).is_none() && zones.is_empty() {
        return Vec::new();
    }
    let finest = if zones.iter().any(|zone| zone.kind == WORD) { WORD } else { LINE };
    let word = |zone: &Zone| {
        let bytes = text.get(zone.start..(zone.start + zone.length).min(text.len()))?;
        let text = String::from_utf8_lossy(bytes).trim().to_owned();
        let [x, bottom, width, height] = zone.rect;
        (!text.is_empty() && width > 0 && height > 0).then(|| Word {
            x,
            y: page_height - bottom - height,
            width,
            height,
            text,
        })
    };
    zones.iter().filter(|zone| zone.kind == finest).filter_map(word).collect()
}

/// Read a zone and those inside it. Positions are stored relative to
/// the zone before (`previous`) or, for a first child, to the zone
/// around it (`parent`): (rect, text start, text length) of each.
#[allow(clippy::type_complexity)]
fn read_zone(
    reader: &mut Reader<'_>,
    parent: Option<([i32; 4], usize)>,
    previous: Option<(u8, [i32; 4], usize, usize)>,
    zones: &mut Vec<Zone>,
    depth: u32,
) -> Option<(u8, [i32; 4], usize, usize)> {
    if depth > 8 || zones.len() > 200_000 {
        return None;
    }
    let kind = *reader.data.get(reader.at)?;
    reader.at += 1;
    let (mut x, mut y, width, height) =
        (reader.offset()?, reader.offset()?, reader.offset()?, reader.offset()?);
    let mut start = i64::from(reader.offset()?);
    let length = reader.bytes(3)?;
    match (previous, parent) {
        (Some((_, rect, before, before_length)), _) => {
            // Pages, paragraphs and lines follow each other downwards;
            // columns, regions, words and characters, to the right.
            if matches!(kind, 1 | 4 | 5) {
                x += rect[0];
                y = rect[1] - (y + height);
            } else {
                x += rect[0] + rect[2];
                y += rect[1];
            }
            start += (before + before_length) as i64;
        }
        (None, Some((rect, parent_start))) => {
            x += rect[0];
            y = rect[1] + rect[3] - (y + height);
            start += parent_start as i64;
        }
        (None, None) => {}
    }
    let start = usize::try_from(start).ok()?;
    let rect = [x, y, width, height];
    let children = reader.bytes(3)?;
    zones.push(Zone { kind, rect, start, length });
    let mut last = None;
    for _ in 0..children {
        last = Some(read_zone(reader, Some((rect, start)), last, zones, depth + 1)?);
    }
    Some((kind, rect, start, length))
}

/// A bookmark: its title, where it leads (as the file writes it: "#12"
/// for the page of that number, or "#name" for a part's name), and how
/// many of the bookmarks after it are inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Bookmark {
    pub title: String,
    pub target: String,
    pub children: usize,
}

/// The bookmarks of a book from its `NAVM` chunk, in order, each
/// followed by its children.
pub(crate) fn bookmarks(chunk: &[u8]) -> Vec<Bookmark> {
    let data = bzz::decode(chunk);
    let mut reader = Reader { data: &data, at: 0 };
    let count = reader.bytes(2).unwrap_or(0);
    let mut found = Vec::with_capacity(count.min(10_000));
    for _ in 0..count.min(100_000) {
        let text = |reader: &mut Reader<'_>| -> Option<String> {
            let length = reader.bytes(3)?;
            let bytes = reader.data.get(reader.at..reader.at + length)?;
            reader.at += length;
            Some(String::from_utf8_lossy(bytes).into_owned())
        };
        let Some(children) = reader.bytes(1) else { break };
        let (Some(title), Some(target)) = (text(&mut reader), text(&mut reader)) else { break };
        found.push(Bookmark { title, target, children });
    }
    found
}
