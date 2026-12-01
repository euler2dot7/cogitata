//! From positioned pieces of text to paragraphs.
//!
//! A PDF knows where every word is and nothing about what the words are
//! part of. This module recovers that: pieces on one baseline are a
//! line, lines that follow each other closely are a paragraph, larger
//! type is a heading, a word cut with a hyphen at the end of a line is
//! one word, and what repeats at the top or bottom of every page is not
//! part of the text at all. The rules are those a reader applies without
//! thinking; they are heuristics, and written to fail softly: a wrong
//! guess costs a paragraph break, never text.

use std::collections::HashMap;

use cogitata_model::{
    Align, Baseline, Block, BlockStyle, Chapter, FontFamily, ImageRef, Inline, Paragraph, TextRun, TextStyle,
};

use crate::content::{PageContent, Picture, Span};

/// Text sharing one look within a line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
    /// Raised and small: a footnote mark, an exponent.
    pub raised: bool,
}

/// A line of text, positioned from the top-left corner of its page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub left: f32,
    pub right: f32,
    /// The baseline's distance from the top of the page.
    pub baseline: f32,
    /// The size of most of its text.
    pub size: f32,
    pub runs: Vec<Run>,
}

impl Line {
    fn text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    Line(Line),
    Picture(Picture),
}

/// What a page holds, in reading order.
#[derive(Debug, Default)]
pub(crate) struct PageText {
    pub items: Vec<Item>,
    pub width: f32,
    pub height: f32,
}

/// Pieces whose baselines differ by less than this share of their size
/// are on one line.
const SAME_LINE: f32 = 0.35;
/// A gap wider than this share of the font size separates words.
const WORD_GAP: f32 = 0.18;
/// Between pieces in different fonts, a narrower gap already does.
const STYLE_GAP: f32 = 0.08;
/// Text this much smaller than its line, and above its baseline, is raised.
const RAISED_SIZE: f32 = 0.8;
/// Small text at most this far (in font sizes) below a line's baseline
/// is lowered text of that line; further down it is a raised mark of the
/// line below, which is by far the commoner case.
const LOWERED: f32 = 0.33;
/// A gap this many font sizes wide, in the same place on most lines, is
/// the gutter between two columns.
const GUTTER: f32 = 1.5;
/// Pictures smaller than this share of the page (in each direction) are
/// ornaments, not illustrations.
const MIN_PICTURE: f32 = 0.12;

/// Put a page's pieces into lines, and those into reading order.
/// `bounds`: the page's left, bottom, right and top in PDF coordinates.
pub(crate) fn read_page(content: PageContent, bounds: [f32; 4]) -> PageText {
    let [left, bottom, right, top] = bounds;
    let (width, height) = ((right - left).max(1.0), (top - bottom).max(1.0));
    // Work from the top-left corner, like reading.
    let mut spans: Vec<Span> = content.spans;
    spans.retain(|span| span.x >= left - 1.0 && span.x <= right && span.y >= bottom && span.y <= top + 1.0);
    for span in &mut spans {
        span.x -= left;
        span.end -= left;
        span.y = top - span.y;
    }
    let mut items: Vec<Item> = Vec::new();
    for column in split_columns(spans, width) {
        items.extend(lines_of(column).into_iter().map(Item::Line));
    }
    // Pictures go where their top edge falls among the lines.
    for picture in content.pictures {
        if picture.width < width * MIN_PICTURE || picture.height < height * MIN_PICTURE {
            continue;
        }
        let picture = Picture { x: picture.x - left, y: top - picture.y, ..picture };
        let position = |item: &Item| match item {
            Item::Line(line) => line.baseline,
            Item::Picture(other) => other.y,
        };
        // In a single column this is exact; with two, the picture goes
        // before the first line below it, which is close enough.
        let at = items.iter().position(|item| position(item) > picture.y).unwrap_or(items.len());
        items.insert(at, Item::Picture(picture));
    }
    PageText { items, width, height }
}

/// If the page is set in two columns, its pieces column by column;
/// otherwise all of them together.
fn split_columns(spans: Vec<Span>, width: f32) -> Vec<Vec<Span>> {
    // Count, for narrow strips across the middle of the page, how many
    // lines have text there. A gutter is a strip that nearly none do.
    const STRIPS: usize = 40;
    let (from, to) = (width * 0.3, width * 0.7);
    let strip = (to - from) / STRIPS as f32;
    let mut baselines: HashMap<i32, [bool; STRIPS]> = HashMap::new();
    for span in &spans {
        let covered = baselines.entry((span.y / 2.0) as i32).or_insert([false; STRIPS]);
        for (index, slot) in covered.iter_mut().enumerate() {
            let (a, b) = (from + index as f32 * strip, from + (index + 1) as f32 * strip);
            *slot |= span.x < b && span.end > a;
        }
    }
    let lines = baselines.len();
    if lines < 12 {
        return vec![spans];
    }
    let crossing = |index: usize| baselines.values().filter(|covered| covered[index]).count();
    let Some((gutter, crossed)) =
        (0..STRIPS).map(|index| (index, crossing(index))).min_by_key(|&(_, count)| count)
    else {
        return vec![spans];
    };
    let middle = from + (gutter as f32 + 0.5) * strip;
    let size = spans.iter().map(|span| span.size).fold(0.0, f32::max).max(1.0);
    let (left_side, right_side): (Vec<Span>, Vec<Span>) =
        spans.iter().cloned().partition(|span| span.x < middle);
    // Both sides must hold real text, and few lines may cross the gutter
    // (headings across both columns do).
    let substantial = |side: &[Span]| side.len() * 5 >= spans.len();
    let clear = crossed * 8 <= lines && strip * 2.0 >= GUTTER.min(strip * 2.0 / size);
    if clear && substantial(&left_side) && substantial(&right_side) {
        vec![left_side, right_side]
    } else {
        vec![spans]
    }
}

/// Group pieces into lines by baseline and order them top to bottom.
fn lines_of(mut spans: Vec<Span>) -> Vec<Line> {
    spans.retain(|span| !span.text.is_empty());
    spans.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    // Rows of pieces that share a baseline, still unordered within.
    let mut rows: Vec<Vec<Span>> = Vec::new();
    for span in spans {
        match rows.last_mut() {
            Some(row) if (span.y - row[0].y).abs() <= SAME_LINE * span.size.max(row[0].size) => {
                row.push(span)
            }
            _ => rows.push(vec![span]),
        }
    }
    // A row of small type just above a row of larger type is its raised
    // marks (footnote numbers); one just below, its lowered ones.
    let mut merged: Vec<(Vec<Span>, f32, f32)> = Vec::new();
    for row in rows {
        let size = dominant_size(&row);
        let baseline = row[0].y;
        match merged.last_mut() {
            Some((previous, previous_size, previous_baseline))
                if size >= *previous_size / RAISED_SIZE && baseline - *previous_baseline < size * 0.7 =>
            {
                // The previous row was raised marks of this one.
                let mut marks = std::mem::take(previous);
                marks.extend(row);
                (*previous, *previous_size, *previous_baseline) = (marks, size, baseline);
            }
            Some((previous, previous_size, previous_baseline))
                if size <= *previous_size * RAISED_SIZE
                    && baseline - *previous_baseline < *previous_size * LOWERED =>
            {
                previous.extend(row);
            }
            _ => merged.push((row, size, baseline)),
        }
    }
    merged.into_iter().filter_map(|(row, size, baseline)| line_of(row, size, baseline)).collect()
}

/// The size most of a row's characters are set in.
fn dominant_size(row: &[Span]) -> f32 {
    let mut by_size: Vec<(f32, usize)> = Vec::new();
    for span in row {
        let weight = span.text.chars().filter(|ch| !ch.is_whitespace()).count();
        match by_size.iter_mut().find(|(size, _)| (*size - span.size).abs() < 0.3) {
            Some((_, count)) => *count += weight,
            None => by_size.push((span.size, weight)),
        }
    }
    by_size.into_iter().max_by_key(|&(_, count)| count).map_or(1.0, |(size, _)| size)
}

fn line_of(mut row: Vec<Span>, size: f32, baseline: f32) -> Option<Line> {
    row.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut runs: Vec<Run> = Vec::new();
    let (mut left, mut right) = (f32::MAX, f32::MIN);
    let mut previous: Option<&Span> = None;
    for span in &row {
        // The same text printed twice in the same place is how some
        // programs fake bold: keep it once.
        if previous.is_some_and(|p| p.text == span.text && (p.x - span.x).abs() < 0.15 * size) {
            continue;
        }
        let raised = span.size < size * RAISED_SIZE && span.y < baseline - size * 0.15;
        let look = (span.bold, span.italic, span.monospace, raised);
        let gap = previous.map_or(0.0, |p| span.x - p.end);
        // Letters of one font are sometimes spread apart; a change of
        // font (into italics, say) with any real gap is a new word.
        let same_font = previous
            .is_some_and(|p| (p.bold, p.italic, p.monospace) == (span.bold, span.italic, span.monospace));
        let word_gap = if same_font || raised { WORD_GAP } else { STYLE_GAP };
        let needs_space = gap > word_gap * size
            && !span.text.starts_with(' ')
            && runs.last().is_some_and(|run| !run.text.ends_with(' '));
        match runs.last_mut() {
            Some(run) if (run.bold, run.italic, run.monospace, run.raised) == look => {
                if needs_space {
                    run.text.push(' ');
                }
                run.text.push_str(&span.text);
            }
            _ => {
                let text = if needs_space { format!(" {}", span.text) } else { span.text.clone() };
                runs.push(Run {
                    text,
                    bold: span.bold,
                    italic: span.italic,
                    monospace: span.monospace,
                    raised,
                });
            }
        }
        left = left.min(span.x);
        right = right.max(span.end);
        previous = Some(span);
    }
    settle_marks(&mut runs);
    for run in &mut runs {
        // Many files write every space as a no-break space (or another
        // of Unicode's spaces). Kept, a line could only be broken where
        // the PDF broke it; in reflowed text they are ordinary spaces.
        if run.text.contains(ODD_SPACES) {
            run.text = run.text.replace(ODD_SPACES, " ");
        }
        if run.text.contains(SPACING_ACCENTS) {
            run.text = compose_accents(&run.text);
        }
    }
    // Lines of nothing but spaces carry no text.
    let blank = runs.iter().all(|run| run.text.trim().is_empty());
    (!blank).then_some(Line { left, right, baseline, size, runs })
}

/// Spaces that are not the ordinary one: no-break, en, em, thin...
const ODD_SPACES: [char; 8] =
    ['\u{a0}', '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2009}', '\u{200a}', '\u{202f}'];

/// A raised mark (a footnote number) belongs after a word, but it is
/// often placed over the word's last letters and so sorts into the
/// middle of it: "wor¹d". Move the rest of the word in front of the mark.
fn settle_marks(runs: &mut [Run]) {
    for index in 1..runs.len().saturating_sub(1) {
        let (before, rest) = runs.split_at_mut(index);
        let (mark, after) = rest.split_at_mut(1);
        let (before, mark, after) = (&mut before[index - 1], &mark[0], &mut after[0]);
        let inside_word = mark.raised
            && !before.raised
            && !after.raised
            && before.text.ends_with(char::is_alphanumeric)
            && after.text.starts_with(char::is_alphabetic);
        if inside_word {
            let end = after.text.find(|ch: char| !ch.is_alphanumeric()).unwrap_or(after.text.len());
            let tail: String = after.text.drain(..end).collect();
            before.text.push_str(&tail);
        }
    }
}

/// Accents written as characters of their own, before the letter they
/// belong on - how TeX and some old fonts set "ü" as "¨u".
const SPACING_ACCENTS: [char; 8] = ['¨', '´', '`', 'ˆ', '˜', 'ˇ', '˚', '¸'];

/// Join each such accent to the letter after it.
fn compose_accents(text: &str) -> String {
    let name = |accent: char| match accent {
        '¨' => "dieresis",
        '´' => "acute",
        '`' => "grave",
        'ˆ' => "circumflex",
        '˜' => "tilde",
        'ˇ' => "caron",
        '˚' => "ring",
        _ => "cedilla",
    };
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let composed = SPACING_ACCENTS
            .contains(&ch)
            .then(|| chars.peek())
            .flatten()
            .and_then(|&letter| crate::glyphs::glyph_char(&format!("{letter}{}", name(ch))));
        match composed {
            Some(letter) => {
                out.push(letter);
                chars.next();
            }
            None => out.push(ch),
        }
    }
    out
}

/// A character that can end a sentence or a clause before a line break.
fn ends_sentence(text: &str) -> bool {
    text.trim_end().ends_with(['.', '!', '?', '…', ':', ';', '»', '”', '"', ')'])
}

/// What a line would be if it were only a page number: "12", "— 12 —",
/// "xiv", "Page 3".
fn is_page_number(text: &str) -> bool {
    let text = text.trim().trim_matches(['—', '–', '-', '·', '•', '[', ']', ' ']);
    let text = text.strip_prefix("Page ").or(text.strip_prefix("page ")).unwrap_or(text);
    let digits = !text.is_empty() && text.len() <= 5 && text.chars().all(|ch| ch.is_ascii_digit());
    digits || is_small_roman(text)
}

/// A lower-case Roman numeral up to a hundred, as prefaces are numbered.
/// (Upper-case ones are left alone: "I" and "II" head chapters.)
fn is_small_roman(text: &str) -> bool {
    let digit = |ch: char| match ch {
        'i' => Some(1),
        'v' => Some(5),
        'x' => Some(10),
        'l' => Some(50),
        'c' => Some(100),
        _ => None,
    };
    let Some(digits) = text.chars().map(digit).collect::<Option<Vec<u32>>>() else {
        return false;
    };
    // Write the value back as a numeral: only a real one comes out the same.
    let mut rest = roman_value(&digits);
    let mut written = String::new();
    for (amount, letters) in
        [(100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")]
    {
        while rest >= amount {
            written.push_str(letters);
            rest -= amount;
        }
    }
    !text.is_empty() && roman_value(&digits) <= 100 && written == text
}

/// The value of Roman digits: a smaller one before a larger is taken off.
fn roman_value(digits: &[u32]) -> u32 {
    let mut total = 0i64;
    for (index, &digit) in digits.iter().enumerate() {
        let smaller = digits.get(index + 1).is_some_and(|&next| next > digit);
        total += if smaller { -i64::from(digit) } else { i64::from(digit) };
    }
    total.max(0) as u32
}

/// A line's text with its digits blanked, for telling that "Chapter 3 ·
/// 41" and "Chapter 3 · 42" are the same running head.
fn head_key(text: &str) -> String {
    text.trim().chars().map(|ch| if ch.is_ascii_digit() { '#' } else { ch.to_ascii_lowercase() }).collect()
}

/// Lines within this share of the page's height from its top or bottom
/// may be running heads.
const HEAD_ZONE: f32 = 0.12;

/// Drop running heads, running feet and page numbers: the first and last
/// lines of pages that are page numbers or repeat from page to page.
fn drop_page_furniture(pages: &mut [(usize, PageText)]) {
    let edge_lines = |page: &PageText| {
        let lines: Vec<(usize, &Line)> = page
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| if let Item::Line(l) = item { Some((i, l)) } else { None })
            .collect();
        let top = lines
            .first()
            .filter(|(_, line)| line.baseline < page.height * HEAD_ZONE)
            .map(|&(i, line)| (i, line.text()));
        let bottom = lines
            .last()
            .filter(|(_, line)| line.baseline > page.height * (1.0 - HEAD_ZONE))
            .map(|&(i, line)| (i, line.text()));
        [top, bottom]
    };
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (_, page) in pages.iter() {
        for (_, text) in edge_lines(page).into_iter().flatten() {
            *seen.entry(head_key(&text)).or_default() += 1;
        }
    }
    let repeated = (pages.len() / 3).max(3);
    for (_, page) in pages.iter_mut() {
        let mut doomed: Vec<usize> = edge_lines(page)
            .into_iter()
            .flatten()
            .filter(|(_, text)| {
                is_page_number(text) || seen.get(&head_key(text)).is_some_and(|&count| count >= repeated)
            })
            .map(|(index, _)| index)
            .collect();
        doomed.sort_unstable();
        doomed.dedup();
        for index in doomed.into_iter().rev() {
            page.items.remove(index);
        }
    }
}

/// What kind of block a run of lines is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    Body,
    /// Larger than the body by this ratio.
    Heading(f32),
    /// Smaller than the body: notes.
    Small,
}

/// A paragraph being put together.
struct Open {
    inlines: Vec<Inline>,
    look: Look,
    /// All of it is monospace: code, kept line by line.
    monospace: bool,
    centred: bool,
    lines: usize,
    /// Geometry of its last line, for deciding whether the next belongs.
    last: Line,
    last_page_width: f32,
}

/// Heading sizes relative to the body, and no larger than this.
const MAX_HEADING: f32 = 1.9;

/// Turn the pages of a chapter into its paragraphs. Each page starts
/// with an anchor `page-N` (N counted from 1) for links and contents to
/// point at.
pub(crate) fn build_chapter(mut pages: Vec<(usize, PageText)>) -> Chapter {
    drop_page_furniture(&mut pages);

    // The body size: what most of the text is set in.
    let mut by_size: HashMap<i32, usize> = HashMap::new();
    let all_lines = pages.iter().flat_map(|(_, page)| &page.items).filter_map(|item| {
        if let Item::Line(l) = item {
            Some(l)
        } else {
            None
        }
    });
    for line in all_lines.clone() {
        *by_size.entry((line.size * 2.0).round() as i32).or_default() += line.text().chars().count();
    }
    let body =
        by_size.into_iter().max_by_key(|&(_, count)| count).map_or(10.0, |(size, _)| size as f32 / 2.0);
    let look_of = |size: f32| {
        if size >= body * 1.15 {
            Look::Heading((size / body).min(MAX_HEADING))
        } else if size <= body * 0.88 {
            Look::Small
        } else {
            Look::Body
        }
    };

    let mut blocks: Vec<Block> = Vec::new();
    let mut open: Option<Open> = None;
    let close = |open: &mut Option<Open>, blocks: &mut Vec<Block>| {
        let Some(mut paragraph) = open.take() else { return };
        // A few centred lines on their own are a heading whatever their
        // size (chapter titles are often small capitals).
        let length: usize = paragraph
            .inlines
            .iter()
            .map(|i| if let Inline::Text(run) = i { run.text.len() } else { 0 })
            .sum();
        let titled =
            paragraph.centred && paragraph.lines <= 3 && length < 240 && paragraph.look != Look::Small;
        if titled {
            for inline in &mut paragraph.inlines {
                if let Inline::Text(run) = inline {
                    run.style.bold = true;
                }
            }
        }
        let heading = titled || matches!(paragraph.look, Look::Heading(_));
        let style = BlockStyle {
            align: if paragraph.centred {
                Align::Center
            } else if heading || paragraph.monospace || paragraph.lines == 1 {
                Align::Left
            } else {
                Align::Justify
            },
            margin_top: if heading { 1.1 } else { 0.6 },
            margin_bottom: if heading { 0.3 } else { 0.0 },
            keep_with_next: heading,
            cell: None,
            ..BlockStyle::default()
        };
        blocks.push(Block::Paragraph(Paragraph { style, inlines: paragraph.inlines }));
    };

    for (number, page) in pages {
        // The body's left and right edges on this page.
        let body_lines: Vec<&Line> = page
            .items
            .iter()
            .filter_map(|item| if let Item::Line(l) = item { Some(l) } else { None })
            .filter(|l| look_of(l.size) == Look::Body)
            .collect();
        let page_left = body_lines.iter().map(|line| line.left).fold(f32::MAX, f32::min);
        let page_right = body_lines.iter().map(|line| line.right).fold(0.0, f32::max);
        let mut anchor = Some(Inline::Anchor(format!("page-{}", number + 1).into()));
        let mut first_on_page = true;

        for item in page.items {
            let line = match item {
                Item::Picture(picture) => {
                    close(&mut open, &mut blocks);
                    let mut inlines: Vec<Inline> = anchor.take().into_iter().collect();
                    inlines.push(Inline::Image(ImageRef {
                        src: format!("image-{}", picture.id).into(),
                        link: None,
                    }));
                    let style = BlockStyle {
                        align: Align::Center,
                        margin_top: 0.6,
                        margin_bottom: 0.6,
                        ..BlockStyle::default()
                    };
                    blocks.push(Block::Paragraph(Paragraph { style, inlines }));
                    continue;
                }
                Item::Line(line) => line,
            };
            let look = look_of(line.size);
            let text = line.text();
            let starts_lower = text.trim_start().chars().next().is_some_and(char::is_lowercase);
            let monospace = line.runs.iter().all(|run| run.monospace);
            let centre = (line.left + line.right) / 2.0;
            let centred = (centre - page.width / 2.0).abs() < page.width * 0.03
                && line.left - page_left > line.size * 2.0;

            // Does the line go on with the paragraph before it?
            let continues = open.as_ref().is_some_and(|paragraph| {
                let last = &paragraph.last;
                let previous_text = last.text();
                if paragraph.look != look || paragraph.monospace != monospace {
                    return false;
                }
                if first_on_page {
                    // Over a page break there is no spacing to go by: a
                    // sentence that has not ended goes on.
                    return look == Look::Body && (!ends_sentence(&previous_text) || starts_lower);
                }
                let gap = line.baseline - last.baseline;
                // Further apart than lines of a paragraph are, or out of order.
                if gap > last.size * 1.9 || gap < -last.size * 0.5 {
                    return false;
                }
                if matches!(look, Look::Heading(_)) {
                    return true;
                }
                // A first-line indent, or the line before ending short of
                // the margin, begins a new paragraph.
                let indented =
                    line.left - page_left > line.size * 0.9 && last.left - page_left < line.size * 0.5;
                let short_before =
                    page_right - last.right > last.size * 2.5 && paragraph.last_page_width == page.width;
                let listed = text.trim_start().starts_with(['•', '–', '—', '·', '▪', '◦']);
                !(indented || listed || (short_before && !starts_lower && ends_sentence(&previous_text)))
            });

            if !continues {
                close(&mut open, &mut blocks);
            }
            let paragraph = open.get_or_insert_with(|| Open {
                inlines: Vec::new(),
                look,
                monospace,
                centred,
                lines: 0,
                last: line.clone(),
                last_page_width: page.width,
            });
            paragraph.centred &= centred;

            // Join to what is there: a word cut by a hyphen is one word.
            if paragraph.lines > 0 {
                if paragraph.monospace {
                    paragraph.inlines.push(Inline::LineBreak);
                } else if let Some(Inline::Text(run)) =
                    paragraph.inlines.iter_mut().rev().find(|inline| matches!(inline, Inline::Text(_)))
                {
                    let trimmed = run.text.trim_end().len();
                    run.text.truncate(trimmed);
                    let mut letters = run.text.chars().rev();
                    let cut = matches!(letters.next(), Some('-' | '\u{2010}' | '\u{ad}'))
                        && letters.next().is_some_and(char::is_alphabetic);
                    if cut && starts_lower {
                        run.text.pop();
                    } else {
                        run.text.push(' ');
                    }
                }
            }
            paragraph.inlines.extend(anchor.take());
            let scale = match look {
                Look::Heading(ratio) => ratio,
                Look::Small => 0.9,
                Look::Body => 1.0,
            };
            for run in &line.runs {
                let style = TextStyle {
                    size: if run.raised { scale * 0.75 } else { scale },
                    family: if run.monospace { FontFamily::Mono } else { FontFamily::Serif },
                    bold: run.bold || matches!(look, Look::Heading(_)),
                    italic: run.italic,
                    underline: false,
                    baseline: if run.raised { Baseline::Superscript } else { Baseline::Normal },
                };
                // Runs of one look join, so that words are not cut where
                // the file happened to cut its strings.
                match paragraph.inlines.last_mut() {
                    Some(Inline::Text(last)) if last.style == style => last.text.push_str(&run.text),
                    _ => paragraph.inlines.push(Inline::Text(TextRun {
                        text: run.text.clone(),
                        style,
                        link: None,
                    })),
                }
            }
            paragraph.lines += 1;
            paragraph.last = line;
            paragraph.last_page_width = page.width;
            first_on_page = false;
        }
        // A page without anything on it still has its place.
        if let Some(anchor) = anchor {
            match &mut open {
                Some(paragraph) => paragraph.inlines.push(anchor),
                None => {
                    if let Some(Block::Paragraph(last)) = blocks.last_mut() {
                        last.inlines.push(anchor);
                    }
                }
            }
        }
    }
    close(&mut open, &mut blocks);
    // Spaces at the ends of paragraphs are leftovers of line ends.
    for block in &mut blocks {
        if let Block::Paragraph(paragraph) = block {
            if let Some(Inline::Text(run)) =
                paragraph.inlines.iter_mut().rev().find(|inline| matches!(inline, Inline::Text(_)))
            {
                let trimmed = run.text.trim_end().len();
                run.text.truncate(trimmed);
            }
        }
    }
    Chapter { blocks, links: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A piece of 10-point text; each character is 5 points wide.
    fn span(x: f32, y: f32, text: &str) -> Span {
        sized(x, y, 10.0, text)
    }

    fn sized(x: f32, y: f32, size: f32, text: &str) -> Span {
        let end = x + text.chars().count() as f32 * size / 2.0;
        Span {
            x,
            y,
            end,
            size,
            text: text.into(),
            marks: Vec::new(),
            bold: false,
            italic: false,
            monospace: false,
        }
    }

    /// A page 400 wide and 600 high.
    fn page(spans: Vec<Span>) -> PageText {
        read_page(PageContent { spans, pictures: Vec::new() }, [0.0, 0.0, 400.0, 600.0])
    }

    fn lines(page: &PageText) -> Vec<String> {
        page.items
            .iter()
            .filter_map(|item| if let Item::Line(line) = item { Some(line.text()) } else { None })
            .collect()
    }

    /// The paragraphs of a chapter as text; anchors as `{name}`.
    fn paragraphs(chapter: &Chapter) -> Vec<String> {
        let show = |block: &Block| {
            let Block::Paragraph(paragraph) = block else { return "---".to_owned() };
            paragraph
                .inlines
                .iter()
                .map(|inline| match inline {
                    Inline::Text(run) => run.text.clone(),
                    Inline::Anchor(name) => format!("{{{name}}}"),
                    Inline::Image(image) => format!("<{}>", image.src),
                    Inline::LineBreak => "/".to_owned(),
                })
                .collect()
        };
        chapter.blocks.iter().map(show).collect()
    }

    #[test]
    fn pieces_become_lines_in_reading_order() {
        // Given out of order, with a gap that is a space and one that is not.
        let read = page(vec![
            span(50.0, 480.0, "second line"),
            span(112.0, 500.0, "gap"),
            span(50.0, 500.0, "first"),
            span(75.0, 500.0, "word"),
        ]);
        assert_eq!(lines(&read), ["firstword gap", "second line"]);
        // Small raised text joins the line below it as a mark.
        let read =
            page(vec![span(50.0, 500.0, "text"), sized(70.0, 504.0, 6.0, "1"), span(76.0, 500.0, " more")]);
        let Item::Line(line) = &read.items[0] else { panic!() };
        assert_eq!(line.text(), "text1 more");
        assert_eq!(line.runs.iter().map(|run| run.raised).collect::<Vec<_>>(), [false, true, false]);
        // A mark between two lines is raised from the lower one, not
        // lowered from the upper.
        let read = page(vec![
            span(50.0, 500.0, "upper line"),
            sized(70.0, 494.5, 6.0, "9"),
            span(50.0, 489.0, "lowe"),
            span(70.0, 489.0, "r line"),
        ]);
        assert_eq!(lines(&read), ["upper line", "lower9 line"]);
        let read = page(vec![span(50.0, 500.0, "H"), sized(55.0, 497.5, 6.0, "2"), span(58.0, 500.0, "O")]);
        assert_eq!(lines(&read), ["H2O"], "a subscript stays in its line");
        // Faked bold (the same text twice) is kept once.
        assert_eq!(lines(&page(vec![span(50.0, 500.0, "bold"), span(50.3, 500.0, "bold")])), ["bold"]);
    }

    #[test]
    fn two_columns_are_read_one_after_the_other() {
        let mut spans = Vec::new();
        for row in 0..20 {
            let y = 550.0 - row as f32 * 14.0;
            spans.push(span(30.0, y, &format!("left {row:02} text here")));
            spans.push(span(215.0, y, &format!("right {row:02} text here")));
        }
        let read = lines(&page(spans));
        assert_eq!(read.len(), 40);
        assert!(read[..20].iter().all(|line| line.starts_with("left")), "{read:?}");
        assert!(read[20..].iter().all(|line| line.starts_with("right")));
        // One column with ragged lines stays one column.
        let single: Vec<Span> = (0..20)
            .map(|row| {
                span(30.0, 550.0 - row as f32 * 14.0, "a line across the whole width of the page, as usual")
            })
            .collect();
        assert_eq!(lines(&page(single)).len(), 20);
    }

    /// A full line of body text: 60 characters from the left margin.
    fn full(y: f32, text: &str) -> Span {
        span(50.0, y, &format!("{text:<60}"))
    }

    #[test]
    fn lines_become_paragraphs() {
        let read = page(vec![
            sized(50.0, 560.0, 16.0, "A Heading"),
            full(530.0, "The first paragraph runs over two lines and ends with a hy-"),
            span(50.0, 518.0, "phenated word."),
            // A new paragraph: the line before ended short.
            full(506.0, "Second paragraph, first line, which is a full line of text"),
            span(50.0, 494.0, "and its end."),
            // A new paragraph: further down.
            span(50.0, 460.0, "After a gap."),
            // A new paragraph: indented.
            full(448.0, "Then a full line with no gap and no short line before it x"),
            span(62.0, 436.0, "Indented start."),
        ]);
        let chapter = build_chapter(vec![(0, read)]);
        assert_eq!(
            paragraphs(&chapter),
            [
                "{page-1}A Heading",
                "The first paragraph runs over two lines and ends with a hyphenated word.",
                "Second paragraph, first line, which is a full line of text and its end.",
                "After a gap.",
                "Then a full line with no gap and no short line before it x",
                "Indented start.",
            ]
        );
        let Block::Paragraph(heading) = &chapter.blocks[0] else { panic!() };
        let Some(Inline::Text(title)) = heading.inlines.get(1) else { panic!() };
        assert!(title.style.bold && title.style.size > 1.5 && heading.style.keep_with_next);
        let Block::Paragraph(body) = &chapter.blocks[1] else { panic!() };
        assert_eq!(body.style.align, Align::Justify);
    }

    #[test]
    fn page_furniture_goes_and_sentences_cross_pages() {
        let make = |number: usize, first: &str, last: &str| {
            page(vec![
                span(150.0, 585.0, &format!("The Book Title {number}")),
                full(540.0, first),
                full(528.0, last),
                span(195.0, 20.0, &format!("{number}")),
            ])
        };
        let pages = vec![
            (
                0,
                make(
                    1,
                    "Page one starts here and its last sentence does not end on",
                    "this page but goes on over the",
                ),
            ),
            (
                1,
                make(
                    2,
                    "break onto the second page, where it ends properly at last.",
                    "Another sentence that ends here.",
                ),
            ),
            (2, make(3, "A new paragraph starts the third page of this little book.", "The end.")),
        ];
        let chapter = build_chapter(pages);
        let text = paragraphs(&chapter).join("\n");
        assert!(!text.contains("Book Title") && !text.contains(" 2 "), "{text}");
        assert!(text.contains("goes on over the {page-2}break onto the second page"), "{text}");
        assert!(text.contains("\n{page-3}A new paragraph starts the third page"), "{text}");
        assert!(is_page_number("— 12 —") && is_page_number("xiv") && is_page_number("Page 3"));
        for text in ["1984 was", "Civil", "civil", "mix", "II", "", "iiii", "123456"] {
            assert!(!is_page_number(text), "{text:?}");
        }
    }

    #[test]
    fn pictures_and_code_keep_their_place() {
        let mut content = PageContent {
            spans: vec![span(50.0, 550.0, "Before."), span(50.0, 200.0, "After.")],
            pictures: Vec::new(),
        };
        content.pictures.push(Picture { id: 9, x: 60.0, y: 500.0, width: 280.0, height: 250.0 });
        content.pictures.push(Picture { id: 10, x: 60.0, y: 100.0, width: 8.0, height: 8.0 });
        let chapter = build_chapter(vec![(4, read_page(content, [0.0, 0.0, 400.0, 600.0]))]);
        assert_eq!(
            paragraphs(&chapter),
            ["{page-5}Before.", "<image-9>", "After."],
            "the ornament is left out"
        );
        let code = |y: f32, text: &str| Span { monospace: true, ..span(50.0, y, text) };
        let chapter = build_chapter(vec![(0, page(vec![code(500.0, "fn main() {"), code(488.0, "}")]))]);
        assert_eq!(paragraphs(&chapter), ["{page-1}fn main() {/}"]);
        // A page with nothing on it still has an anchor to land on.
        let chapter = build_chapter(vec![
            (0, page(vec![span(50.0, 500.0, "Text.")])),
            (1, PageText { width: 400.0, height: 600.0, ..PageText::default() }),
        ]);
        assert_eq!(paragraphs(&chapter), ["{page-1}Text.{page-2}"]);
    }

    #[test]
    fn marks_fonts_and_accents_are_tidied() {
        // A footnote number placed over the end of its word.
        let read = page(vec![
            span(50.0, 500.0, "wor"),
            sized(64.0, 504.0, 6.0, "9"),
            span(65.0, 500.0, "d and more"),
        ]);
        assert_eq!(lines(&read), ["word9 and more"]);
        // Into italics with a small gap: a new word. Within one font the
        // same gap is letter spacing.
        let italic = |x: f32, text: &str| Span { italic: true, ..span(x, 500.0, text) };
        assert_eq!(
            lines(&page(vec![span(50.0, 500.0, "he chooses"), italic(101.0, "the simplest")])),
            ["he chooses the simplest"]
        );
        assert_eq!(lines(&page(vec![span(50.0, 500.0, "spa"), span(66.0, 500.0, "ced")])), ["spaced"]);
        assert_eq!(compose_accents("M¨unchen, caf´e, na¨ıve ¨"), "München, café, na¨ıve ¨");
        assert_eq!(lines(&page(vec![span(50.0, 500.0, "no\u{a0}break\u{2009}spaces")])), ["no break spaces"]);
        // A short centred line is a heading even in body size.
        let read = page(vec![
            span(150.0, 560.0, "CHAPTER THE SECOND"),
            full(520.0, "Body text that fills the line from margin to margin, here."),
            full(508.0, "And a second line of the same paragraph, just as long as it."),
        ]);
        let chapter = build_chapter(vec![(0, read)]);
        let Block::Paragraph(title) = &chapter.blocks[0] else { panic!() };
        let Some(Inline::Text(run)) = title.inlines.get(1) else { panic!() };
        assert!(run.style.bold && title.style.keep_with_next && title.style.align == Align::Center);
        let Block::Paragraph(body) = &chapter.blocks[1] else { panic!() };
        assert!(matches!(&body.inlines[0], Inline::Text(run) if !run.style.bold));
    }
}
