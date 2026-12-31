//! Paragraph shaping and line breaking.

use cogitata_fonts::{FontKey, FontMetrics};
use cogitata_model::{Baseline, Inline, LinkId, Paragraph, TextRun};

use crate::{font_key, Hyphenator, ImageSizes, LayoutConfig};

/// CSS pixels per em at the default size; images scale with the font size.
const CSS_PX_PER_EM: f32 = 16.0;
/// Superscripts are raised, subscripts lowered, by this share of their size.
const SUPERSCRIPT_SHIFT: f32 = 0.45;
const SUBSCRIPT_SHIFT: f32 = -0.2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Content {
    /// `inlines[inline].text[start..end]`; empty for a blank line.
    Text {
        inline: u32,
        start: u32,
        end: u32,
    },
    Image {
        inline: u32,
    },
}

/// The smallest unit of line breaking: a word, a word fragment or an image.
/// A line may only be broken *between* atoms.
#[derive(Debug, Clone)]
pub(crate) struct Atom {
    pub content: Content,
    pub width: f32,
    /// Width of the space separating this atom from the previous one;
    /// zero if they are glued together.
    pub space: f32,
    /// A line may be broken before this atom.
    pub breakable: bool,
    /// A line *must* be broken before this atom.
    pub forced: bool,
    /// Show a hyphen if the line is broken after this atom.
    pub soft_hyphen: bool,
    pub px: f32,
    pub font: FontKey,
    pub ascent: f32,
    pub descent: f32,
    /// Baseline shift, positive upwards.
    pub shift: f32,
    pub line_height: f32,
    pub underline: bool,
    pub link: Option<LinkId>,
}

/// A measured paragraph, ready for line breaking.
pub(crate) struct Shaped<'a> {
    pub atoms: Vec<Atom>,
    /// Anchors, each with the index of the atom that follows it.
    pub anchors: Vec<(usize, &'a str)>,
}

/// One line: the atoms `start..end`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LineSpan {
    pub start: usize,
    pub end: usize,
    /// Ends the paragraph or precedes a forced break: never justified.
    pub last: bool,
    pub hyphen: bool,
}

struct Shaper<'a, 'p> {
    config: &'a LayoutConfig,
    fonts: &'a dyn FontMetrics,
    max_width: f32,
    out: Shaped<'p>,
    /// Whitespace seen since the last atom.
    space_pending: bool,
    /// A break opportunity without whitespace (after a hyphen, CJK).
    break_pending: bool,
    /// The next atom starts a new line.
    force_next: bool,
}

/// Split a paragraph into measured atoms.
pub(crate) fn shape<'p>(
    paragraph: &'p Paragraph,
    config: &LayoutConfig,
    fonts: &dyn FontMetrics,
    images: &dyn ImageSizes,
    max_width: f32,
) -> Shaped<'p> {
    let mut shaper = Shaper {
        config,
        fonts,
        max_width,
        out: Shaped { atoms: Vec::new(), anchors: Vec::new() },
        space_pending: false,
        break_pending: false,
        force_next: false,
    };
    for (index, inline) in paragraph.inlines.iter().enumerate() {
        let index = index as u32;
        match inline {
            Inline::Text(run) => shaper.text(index, run),
            Inline::Image(image) => {
                if let Some(size) = images.size(&image.src) {
                    shaper.image(index, size, image.link);
                }
            }
            Inline::Anchor(id) => shaper.out.anchors.push((shaper.out.atoms.len(), id)),
            Inline::LineBreak => shaper.line_break(index),
        }
    }
    shaper.out
}

impl Shaper<'_, '_> {
    fn text(&mut self, inline: u32, run: &TextRun) {
        let px = run.style.size * self.config.base_px;
        let font = font_key(&run.style);
        let metrics = self.fonts.v_metrics(font, px);
        let template = Atom {
            content: Content::Text { inline, start: 0, end: 0 },
            width: 0.0,
            space: 0.0,
            breakable: false,
            forced: false,
            soft_hyphen: false,
            px,
            font,
            ascent: metrics.ascent,
            descent: metrics.descent,
            shift: match run.style.baseline {
                Baseline::Normal => 0.0,
                Baseline::Superscript => px * SUPERSCRIPT_SHIFT,
                Baseline::Subscript => px * SUBSCRIPT_SHIFT,
            },
            line_height: px * self.config.line_height,
            underline: run.style.underline,
            link: run.link,
        };
        let space_width = self.fonts.advance(font, px, ' ');
        let text = run.text.as_str();

        let mut word: Option<usize> = None;
        for (at, ch) in text.char_indices() {
            let next = at + ch.len_utf8();
            match ch {
                ' ' => {
                    self.word(&template, text, word.take(), at, space_width);
                    self.space_pending = true;
                }
                '\u{ad}' => {
                    self.word(&template, text, word.take(), at, space_width);
                    if let Some(last) = self.out.atoms.last_mut() {
                        last.soft_hyphen = true;
                    }
                    self.break_pending = true;
                }
                _ if is_ideograph(ch) => {
                    // Ideographic text may break between any two characters.
                    self.word(&template, text, word.take(), at, space_width);
                    self.break_pending = true;
                    self.word(&template, text, Some(at), next, space_width);
                    self.break_pending = true;
                }
                '-' | '\u{2010}' | '\u{2013}' | '\u{2014}' if word.is_some_and(|start| start < at) => {
                    // Break allowed after a hyphen or dash inside a word.
                    self.word(&template, text, word.take(), next, space_width);
                    self.break_pending = true;
                }
                _ => {
                    word.get_or_insert(at);
                }
            }
        }
        self.word(&template, text, word, text.len(), space_width);
    }

    /// Emit the atom `text[start..end]`, if there is one.
    fn word(&mut self, template: &Atom, text: &str, start: Option<usize>, end: usize, space_width: f32) {
        let Some(start) = start.filter(|&start| start < end) else {
            return;
        };
        let Content::Text { inline, .. } = template.content else {
            return;
        };
        let atom = Atom {
            content: Content::Text { inline, start: start as u32, end: end as u32 },
            width: self.fonts.text_width(template.font, template.px, &text[start..end]),
            ..template.clone()
        };
        self.push(atom, space_width);
    }

    fn image(&mut self, inline: u32, (width, height): (u32, u32), link: Option<LinkId>) {
        if width == 0 || height == 0 {
            return;
        }
        // Natural size at the current zoom, shrunk to fit the page.
        let zoom = self.config.base_px / CSS_PX_PER_EM;
        let (width, height) = (width as f32 * zoom, height as f32 * zoom);
        let fit = (self.max_width / width).min(self.config.height / height).min(1.0);
        let (width, height) = (width * fit, height * fit);
        let px = self.config.base_px;
        let atom = Atom {
            content: Content::Image { inline },
            width,
            space: 0.0,
            breakable: true,
            forced: false,
            soft_hyphen: false,
            px,
            font: FontKey::regular(cogitata_fonts::Family::Serif),
            ascent: height,
            descent: 0.0,
            shift: 0.0,
            line_height: height,
            underline: false,
            link,
        };
        self.break_pending = true;
        self.push(atom, self.fonts.advance(atom_font(), px, ' '));
        self.break_pending = true;
    }

    fn line_break(&mut self, inline: u32) {
        if self.force_next || self.out.atoms.is_empty() {
            // Two breaks in a row: the line between them is blank but
            // still takes up space.
            let px = self.config.base_px;
            let font = atom_font();
            let metrics = self.fonts.v_metrics(font, px);
            self.out.atoms.push(Atom {
                content: Content::Text { inline, start: 0, end: 0 },
                width: 0.0,
                space: 0.0,
                breakable: true,
                forced: true,
                soft_hyphen: false,
                px,
                font,
                ascent: metrics.ascent,
                descent: metrics.descent,
                shift: 0.0,
                line_height: px * self.config.line_height,
                underline: false,
                link: None,
            });
        }
        self.force_next = true;
        self.space_pending = false;
        self.break_pending = false;
    }

    fn push(&mut self, mut atom: Atom, space_width: f32) {
        let first_on_line = self.out.atoms.is_empty() || self.force_next;
        atom.forced = std::mem::take(&mut self.force_next) && !self.out.atoms.is_empty();
        let space = std::mem::take(&mut self.space_pending) && !first_on_line;
        atom.space = if space { space_width } else { 0.0 };
        atom.breakable = space || std::mem::take(&mut self.break_pending);
        self.break_pending = false;
        self.out.atoms.push(atom);
    }
}

fn atom_font() -> FontKey {
    FontKey::regular(cogitata_fonts::Family::Serif)
}

/// Scripts written without spaces between words.
fn is_ideograph(ch: char) -> bool {
    matches!(ch as u32,
        0x2E80..=0x303F | 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FA1F)
}

/// Group atoms into lines no wider than the available width.
///
/// Greedy first-fit: fast, single pass, and what readers expect from a
/// screen reader. `text_of(inline)` returns a run's text; it is needed only
/// to split words that are wider than a whole line.
pub(crate) fn break_lines<'t>(
    shaped: &mut Shaped<'_>,
    fonts: &dyn FontMetrics,
    hyphenator: &dyn Hyphenator,
    text_of: impl Fn(u32) -> &'t str,
    first_width: f32,
    width: f32,
) -> Vec<LineSpan> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < shaped.atoms.len() {
        let available = if lines.is_empty() { first_width } else { width };
        if shaped.atoms[start].width > available {
            split_atom(shaped, fonts, &text_of, start, available);
        }
        let mut used = shaped.atoms[start].width;
        let mut end = start + 1;
        let mut last_break = None;
        let mut forced = false;
        while end < shaped.atoms.len() {
            let atom = &shaped.atoms[end];
            if atom.forced {
                forced = true;
                break;
            }
            if atom.breakable {
                last_break = Some(end);
            }
            if used + atom.space + atom.width > available {
                // The word does not fit. Put as much of it on this line
                // as hyphenation allows; the rest starts the next line.
                let room = available - used - atom.space;
                if hyphenate_atom(shaped, fonts, hyphenator, &text_of, end, room) {
                    end += 1;
                    break;
                }
                // Back up to the last place a break is allowed. If there is
                // none, the line is one glued sequence: break right here.
                end = last_break.unwrap_or(end);
                break;
            }
            used += atom.space + atom.width;
            end += 1;
        }
        let atoms = &shaped.atoms;
        let last = forced || end == atoms.len();
        lines.push(LineSpan { start, end, last, hyphen: !last && atoms[end - 1].soft_hyphen });
        start = end;
    }
    lines
}

/// Split a text atom that is wider than a line into a fitting head and the
/// remainder (which is inserted as the next atom).
fn split_atom<'t>(
    shaped: &mut Shaped<'_>,
    fonts: &dyn FontMetrics,
    text_of: &impl Fn(u32) -> &'t str,
    index: usize,
    available: f32,
) {
    let atom = &shaped.atoms[index];
    let Content::Text { inline, start, end } = atom.content else {
        return;
    };
    let text = &text_of(inline)[start as usize..end as usize];
    let mut width = 0.0;
    let mut cut = 0;
    for (at, ch) in text.char_indices() {
        let advance = fonts.advance(atom.font, atom.px, ch);
        if at > 0 && width + advance > available {
            cut = at;
            break;
        }
        width += advance;
    }
    if cut == 0 {
        return; // A single character, or it fits after all.
    }
    let middle = start + cut as u32;
    let mut tail = atom.clone();
    tail.content = Content::Text { inline, start: middle, end };
    tail.width = fonts.text_width(atom.font, atom.px, &text[cut..]);
    tail.space = 0.0;
    tail.breakable = true;
    tail.forced = false;

    let head = &mut shaped.atoms[index];
    head.content = Content::Text { inline, start, end: middle };
    head.width = width;
    head.soft_hyphen = false;
    shaped.atoms.insert(index + 1, tail);
    for (position, _) in &mut shaped.anchors {
        if *position > index {
            *position += 1;
        }
    }
}

/// Words shorter than this many letters are never hyphenated.
const MIN_HYPHENATED_WORD: usize = 5;

/// Try to split the text atom at `index` so that its first part, plus a
/// hyphen, fits into `room` pixels. On success the atom is replaced by the
/// two parts and `true` is returned.
fn hyphenate_atom<'t>(
    shaped: &mut Shaped<'_>,
    fonts: &dyn FontMetrics,
    hyphenator: &dyn Hyphenator,
    text_of: &impl Fn(u32) -> &'t str,
    index: usize,
    room: f32,
) -> bool {
    let atom = &shaped.atoms[index];
    let Content::Text { inline, start, end } = atom.content else { return false };
    if atom.forced || atom.soft_hyphen || room < atom.px {
        return false;
    }
    let Some(text) = text_of(inline).get(start as usize..end as usize) else { return false };
    // The word proper: the atom without surrounding punctuation.
    let Some(first) = text.find(char::is_alphabetic) else { return false };
    let Some((last, last_char)) = text.char_indices().rfind(|(_, ch)| ch.is_alphabetic()) else {
        return false;
    };
    let word = &text[first..last + last_char.len_utf8()];
    // What is written together with an apostrophe ("senz'altro",
    // "aujourd'hui") is words of their own: the longest of them is broken.
    let part = word.split(['\'', '\u{2019}']).max_by_key(|part| part.len()).unwrap_or(word);
    let first = first + (part.as_ptr() as usize - word.as_ptr() as usize);
    let word = part;
    if word.chars().count() < MIN_HYPHENATED_WORD || !word.chars().all(char::is_alphabetic) {
        return false;
    }
    let mut breaks = Vec::new();
    hyphenator.hyphenate(word, &mut breaks);
    let hyphen = fonts.advance(atom.font, atom.px, '-');
    // Longest head that fits.
    let fitting = breaks.iter().rev().find_map(|&offset| {
        let cut = first + offset;
        let head = text.get(..cut).filter(|_| offset > 0 && offset < word.len())?;
        let width = fonts.text_width(atom.font, atom.px, head);
        (width + hyphen <= room).then_some((cut, width))
    });
    let Some((cut, head_width)) = fitting else { return false };

    let middle = start + cut as u32;
    let mut tail = atom.clone();
    tail.content = Content::Text { inline, start: middle, end };
    tail.width = fonts.text_width(atom.font, atom.px, &text[cut..]);
    tail.space = 0.0;
    tail.breakable = true;

    let head = &mut shaped.atoms[index];
    head.content = Content::Text { inline, start, end: middle };
    // The hyphen is part of the line: count it, so justification keeps it
    // inside the margin.
    head.width = head_width + hyphen;
    head.soft_hyphen = true;
    shaped.atoms.insert(index + 1, tail);
    for (position, _) in &mut shaped.anchors {
        if *position > index {
            *position += 1;
        }
    }
    true
}
