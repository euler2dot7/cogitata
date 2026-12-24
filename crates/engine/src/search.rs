//! Looking for words in the text of a book.
//!
//! What is looked through is a chapter at a time, and in it a paragraph
//! at a time, whatever looks its words are set in. A front end that has
//! text of its own (the text on fixed pages) shares only how a place is
//! shown in a list: [`words_around`].

use cogitata_model::{Block, Chapter, Inline, Locator, Paragraph, Position};

/// A place in a book where the words looked for stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub start: Locator,
    /// Where they end, in the same chapter.
    pub end: Position,
    /// The words with some of the text around them.
    pub context: String,
}

/// About how many letters of the text before and after are shown. Few
/// before: the words themselves are to be seen in the first line.
const BEFORE: usize = 24;
const AFTER: usize = 72;

/// Words found, with a little of the text around them, cut between
/// words, on one line.
pub fn words_around(before: &str, words: &str, after: &str) -> String {
    let start = before.char_indices().rev().nth(BEFORE).map(|(at, _)| at);
    let before = match start {
        // From the next word on; a word longer than that is left out.
        Some(at) => before[at..].split_once(char::is_whitespace).map_or("", |(_, rest)| rest),
        None => before,
    };
    let end = after.char_indices().nth(AFTER).map(|(at, _)| at);
    let after = match end {
        Some(at) => after[..at].rsplit_once(char::is_whitespace).map_or("", |(rest, _)| rest),
        None => after,
    };
    let (open, close) = (if start.is_some() { "…" } else { "" }, if end.is_some() { "…" } else { "" });
    let text = format!("{open}{before}{words}{after}{close}");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of a paragraph in one piece, as it is searched: in lower
/// case, whatever looks its words are set in.
struct Searched<'a> {
    text: String,
    /// The runs it is made of: where each begins in `text`, its number
    /// among the inlines, and the run as it is written.
    runs: Vec<(usize, u32, &'a str)>,
}

impl<'a> Searched<'a> {
    fn new(paragraph: &'a Paragraph) -> Self {
        let (mut text, mut runs) = (String::new(), Vec::new());
        for (inline, piece) in paragraph.inlines.iter().enumerate() {
            match piece {
                Inline::Text(run) => {
                    runs.push((text.len(), inline as u32, run.text.as_str()));
                    // In lower case, where that leaves every letter in
                    // its place; otherwise as written.
                    let lower = run.text.to_lowercase();
                    text.push_str(if lower.len() == run.text.len() { &lower } else { &run.text });
                }
                // Words on two lines are apart, as if by a space.
                Inline::LineBreak => text.push(' '),
                // Nothing is found across a picture.
                Inline::Image(_) => text.push('\u{fffc}'),
                Inline::Anchor(_) => {}
            }
        }
        Self { text, runs }
    }

    /// The place in the chapter of a byte of the text. Between two runs
    /// it is the start of the second, or for the end of a range
    /// (`is_end`) the end of the first.
    fn place(&self, block: u32, at: usize, is_end: bool) -> Option<Position> {
        let after = self.runs.partition_point(|&(from, ..)| if is_end { from < at } else { from <= at });
        let &(from, inline, written) = self.runs.get(after.checked_sub(1)?)?;
        let byte = at - from;
        (written.is_char_boundary(byte)).then_some(Position { block, inline, byte: byte as u32 })
    }

    /// The text as it is written, each letter where it is in `text`.
    fn written(&self) -> String {
        let mut out = String::with_capacity(self.text.len());
        for &(from, _, run) in &self.runs {
            out.push_str(&self.text[out.len()..from]);
            out.push_str(run);
        }
        out.push_str(&self.text[out.len()..]);
        out.replace('\u{fffc}', "   ")
    }
}

/// Every place of `needle` (in lower case) in a paragraph, in order: its
/// range in the paragraph's text, and in the chapter.
fn places<'a>(
    searched: &'a Searched<'_>,
    block: usize,
    needle: &'a str,
) -> impl Iterator<Item = (usize, Position, Position)> + 'a {
    searched.text.match_indices(needle).filter_map(move |(at, _)| {
        let start = searched.place(block as u32, at, false)?;
        Some((at, start, searched.place(block as u32, at + needle.len(), true)?))
    })
}

/// The first place in a chapter where `needle` (in lower case) stands,
/// at or after `bound` - or the last before it, going backwards.
pub(crate) fn find_in(
    chapter: &Chapter,
    needle: &str,
    bound: Option<Position>,
    forward: bool,
) -> Option<(Position, Position)> {
    let mut best: Option<(Position, Position)> = None;
    for (block, content) in chapter.blocks.iter().enumerate() {
        let Block::Paragraph(paragraph) = content else { continue };
        let searched = Searched::new(paragraph);
        for (_, start, end) in places(&searched, block, needle) {
            match (forward, bound) {
                (true, Some(bound)) if start < bound => {}
                (true, _) => return Some((start, end)),
                (false, Some(bound)) if start >= bound => return best,
                (false, _) => best = Some((start, end)),
            }
        }
    }
    best
}

/// The places in a chapter where `needle` (in lower case, not empty)
/// stands, in reading order: the first `most` of them.
pub(crate) fn find_all(chapter: &Chapter, index: usize, needle: &str, most: usize) -> Vec<Found> {
    let mut all = Vec::new();
    for (block, content) in chapter.blocks.iter().enumerate() {
        let Block::Paragraph(paragraph) = content else { continue };
        let searched = Searched::new(paragraph);
        let mut written = None;
        for (at, start, end) in places(&searched, block, needle) {
            if all.len() == most {
                return all;
            }
            let text = written.get_or_insert_with(|| searched.written());
            // (A picture before it takes the same three bytes.)
            let context = words_around(&text[..at], &text[at..at + needle.len()], &text[at + needle.len()..]);
            all.push(Found { start: Locator { chapter: index, position: start }, end, context });
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_shown_with_some_of_the_text_around_them() {
        assert_eq!(words_around("The ", "fox", " runs."), "The fox runs.");
        let long =
            "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen ";
        let shown = words_around(long, "here", &format!(" {long}"));
        assert!(shown.starts_with('…') && shown.ends_with('…'), "{shown}");
        assert!(shown.contains("fifteen here one two") && !shown.contains("thirte "), "{shown}");
        assert!(shown.find("here").unwrap() < 32, "{shown}");
        // Letters of several bytes; a long word without a gap.
        assert_eq!(words_around(&"ы".repeat(90), "я", &"ю".repeat(90)), "…я…");
        assert_eq!(words_around("a\n b ", "c", "\t d"), "a b c d");
    }
}
