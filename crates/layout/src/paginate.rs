//! Stacks lines into pages.

use std::collections::HashMap;

use cogitata_fonts::FontMetrics;
use cogitata_model::{Align, Block, Chapter, Inline, Paragraph, Position};

use crate::paragraph::{break_lines, shape, Atom, Content, LineSpan};
use crate::{ChapterLayout, Hyphenator, ImageItem, ImageSizes, LayoutConfig, LinkArea, Page, Rect, TextItem};

/// Side margins from the book may take at most this share of the page each.
const MAX_SIDE_MARGIN: f32 = 0.3;
/// Do not justify a line if that would stretch its spaces by more than
/// this: a hole of that width is worse than a line that ends early. (It
/// is rare: at half of this, one line in twenty of a book on a phone
/// ended early, and looked like the end of a paragraph.)
const MAX_JUSTIFY_STRETCH_EM: f32 = 1.5;
/// A centred line of no more letters than this, before a paragraph that
/// is not centred, is taken for a heading that the book does not call one.
const HEADING_LETTERS: usize = 60;
/// A block that must stay with the next one moves to a new page unless
/// this many lines still fit below its top.
const KEEP_WITH_NEXT_LINES: f32 = 4.0;
/// Vertical space around a horizontal rule, in em.
const RULE_SPACING_EM: f32 = 0.8;

pub(crate) fn run(
    chapter: &Chapter,
    config: &LayoutConfig,
    fonts: &dyn FontMetrics,
    images: &dyn ImageSizes,
    hyphenator: &dyn Hyphenator,
) -> ChapterLayout {
    let mut paginator = Paginator {
        config,
        pages: Vec::new(),
        page: Page::default(),
        page_used: false,
        break_at: config.break_at,
        y: 0.0,
        margin_below: 0.0,
        gap: 0.0,
        anchors: HashMap::new(),
        pending_anchors: Vec::new(),
    };
    let mut index = 0;
    while let Some(block) = chapter.blocks.get(index) {
        // The paragraphs of a table are laid out together.
        let cells = crate::table::cells_from(&chapter.blocks[index..], index as u32);
        if !cells.is_empty() {
            index += cells.len();
            paginator.table(&cells, fonts, images, hyphenator);
            continue;
        }
        match block {
            Block::Paragraph(paragraph) => {
                let leads = leads(paragraph, chapter.blocks.get(index + 1));
                paginator.paragraph(index as u32, paragraph, leads, fonts, images, hyphenator)
            }
            Block::Rule => paginator.rule(index as u32),
        }
        index += 1;
    }
    paginator.finish()
}

/// Whether a paragraph is not to be left alone at the foot of a page: a
/// heading, or what looks like one - a short centred line before a
/// paragraph that is not centred.
fn leads(paragraph: &Paragraph, next: Option<&Block>) -> bool {
    if paragraph.style.keep_with_next {
        return true;
    }
    let Some(Block::Paragraph(next)) = next else { return false };
    if paragraph.style.align != Align::Center || next.style.align == Align::Center {
        return false;
    }
    let mut letters = 0;
    for inline in &paragraph.inlines {
        match inline {
            Inline::Text(run) => letters += run.text.chars().take(HEADING_LETTERS + 1).count(),
            Inline::Image(_) => return false,
            _ => {}
        }
    }
    (1..=HEADING_LETTERS).contains(&letters)
}

pub(crate) struct Paginator<'a> {
    pub(crate) config: &'a LayoutConfig,
    pub(crate) pages: Vec<Page>,
    /// The page being filled.
    pub(crate) page: Page,
    pub(crate) page_used: bool,
    /// A page break still to be made; see [`LayoutConfig::break_at`].
    break_at: Option<Position>,
    /// Top of the next line on the current page.
    pub(crate) y: f32,
    /// Bottom margin of the previous block, in pixels.
    pub(crate) margin_below: f32,
    /// The gap that belongs above the next line: that between the blocks
    /// it stands between, or nothing within a block. A page that begins
    /// with that line has no such gap, and remembers it.
    gap: f32,
    anchors: HashMap<Box<str>, u32>,
    /// Anchors waiting for the next line to learn their page.
    pub(crate) pending_anchors: Vec<Box<str>>,
}

impl Paginator<'_> {
    pub(crate) fn new_page(&mut self) {
        if self.page_used {
            self.pages.push(std::mem::take(&mut self.page));
            self.page_used = false;
        }
        self.y = 0.0;
        self.margin_below = 0.0;
    }

    /// Vertical gap before a block: margins of adjacent blocks collapse to
    /// the larger one, and there is no gap at the top of a page.
    pub(crate) fn block_gap(&mut self, margin_top_px: f32) {
        self.gap = self.margin_below.max(margin_top_px);
        if self.page_used {
            self.y += self.gap;
        }
        self.margin_below = 0.0;
    }

    /// Claim vertical space for a line and return its top. Starts a new
    /// page when the line does not fit.
    pub(crate) fn reserve(&mut self, height: f32, start: Position) -> f32 {
        // Half a pixel of tolerance so rounding never orphans a line.
        let requested = self.break_at.is_some_and(|at| start >= at);
        if requested {
            self.break_at = None;
        }
        if self.page_used && (requested || self.y + height > self.config.height + 0.5) {
            self.new_page();
        }
        if !self.page_used {
            self.page.start = start;
            self.page.gap_above = self.gap;
            self.page_used = true;
        }
        self.gap = 0.0;
        let page = self.pages.len() as u32;
        for id in self.pending_anchors.drain(..) {
            self.anchors.entry(id).or_insert(page);
        }
        self.page.line_starts.push(start);
        let top = self.y;
        self.page.line_tops.push(top);
        self.y += height;
        // (Not the gap after it: that belongs to what follows, if it follows on this page.)
        self.page.height = self.y;
        top
    }

    fn rule(&mut self, block: u32) {
        let spacing = RULE_SPACING_EM * self.config.base_px;
        self.block_gap(spacing);
        let top = self.reserve(1.0, Position { block, inline: 0, byte: 0 });
        let inset = self.config.width * 0.2;
        self.page.rules.push(Rect { x: inset, y: top, w: self.config.width - 2.0 * inset, h: 1.0 });
        self.margin_below = spacing;
    }

    pub(crate) fn paragraph(
        &mut self,
        block: u32,
        paragraph: &Paragraph,
        leads: bool,
        fonts: &dyn FontMetrics,
        images: &dyn ImageSizes,
        hyphenator: &dyn Hyphenator,
    ) {
        let config = self.config;
        let em = config.base_px;
        let style = &paragraph.style;
        let max_side = config.width * MAX_SIDE_MARGIN;
        let left = (style.margin_left * em).clamp(0.0, max_side);
        let right = (style.margin_right * em).clamp(0.0, max_side);
        let width = config.width - left - right;
        // A hanging indent may reach back into the left margin, no further.
        let indent = (style.text_indent * em).clamp(-left, width * 0.5);

        let mut shaped = shape(paragraph, config, fonts, images, width);
        let text_of = |inline: u32| match &paragraph.inlines[inline as usize] {
            Inline::Text(run) => run.text.as_str(),
            _ => "",
        };
        let lines = break_lines(&mut shaped, fonts, hyphenator, text_of, width - indent, width);

        if style.break_before {
            self.new_page();
        }
        if leads && self.page_used {
            let needed = KEEP_WITH_NEXT_LINES * em * config.line_height;
            if self.y + self.margin_below.max(style.margin_top * em) + needed > config.height {
                self.new_page();
            }
        }
        self.block_gap(style.margin_top * em);

        let mut anchors = shaped.anchors.iter().peekable();
        for (number, line) in lines.iter().enumerate() {
            while let Some((_, id)) = anchors.next_if(|(atom, _)| *atom < line.end) {
                self.pending_anchors.push((*id).into());
            }
            let (x, available) = if number == 0 { (left + indent, width - indent) } else { (left, width) };
            self.line(block, &shaped.atoms, *line, x, available, style.align);
        }
        // Anchors at the very end of the paragraph belong to whatever
        // comes next.
        self.pending_anchors.extend(anchors.map(|(_, id)| Box::from(*id)));
        self.margin_below = style.margin_bottom * em;
    }

    /// Position the atoms of one line and add them to the current page,
    /// below what is there.
    fn line(&mut self, block: u32, atoms: &[Atom], span: LineSpan, x: f32, available: f32, align: Align) {
        let height = line_height(&atoms[span.start..span.end]);
        let start = match atoms[span.start].content {
            Content::Text { inline, start, .. } => Position { block, inline, byte: start },
            Content::Image { inline } => Position { block, inline, byte: 0 },
        };
        let top = self.reserve(height, start);
        self.line_at(block, atoms, span, (x, top), available, align);
    }

    /// Position the atoms of one line with its top left corner at
    /// `corner`, and add them to the current page.
    pub(crate) fn line_at(
        &mut self,
        block: u32,
        atoms: &[Atom],
        span: LineSpan,
        (x, top): (f32, f32),
        available: f32,
        align: Align,
    ) {
        let atoms = &atoms[span.start..span.end];
        let mut natural = 0.0;
        let mut gaps = 0u32;
        let (mut ascent, mut descent) = (0.0f32, 0.0f32);
        for (index, atom) in atoms.iter().enumerate() {
            if index > 0 {
                natural += atom.space;
                gaps += u32::from(atom.space > 0.0);
            }
            natural += atom.width;
            ascent = ascent.max(atom.ascent + atom.shift);
            descent = descent.max(atom.descent - atom.shift);
        }
        let height = line_height(atoms);
        // Centre the text's ascent+descent box within the line box.
        let baseline = top + (height - ascent - descent) / 2.0 + ascent;

        let extra = (available - natural).max(0.0);
        let (offset, stretch) = match align {
            Align::Left => (0.0, 0.0),
            Align::Right => (extra, 0.0),
            Align::Center => (extra / 2.0, 0.0),
            Align::Justify => {
                let stretch = if gaps > 0 { extra / gaps as f32 } else { 0.0 };
                let acceptable = stretch <= MAX_JUSTIFY_STRETCH_EM * self.config.base_px;
                (0.0, if !span.last && acceptable { stretch } else { 0.0 })
            }
        };

        let first_text = self.page.texts.len();
        let mut x = x + offset;
        for (index, atom) in atoms.iter().enumerate() {
            if index > 0 && atom.space > 0.0 {
                x += atom.space + stretch;
            }
            match atom.content {
                Content::Text { start, end, .. } if start == end => {}
                Content::Text { inline, start, end } => {
                    // Words of one run separated by ordinary spaces form a
                    // single item: fewer items to store and to draw.
                    let glued = match self.page.texts.last() {
                        Some(last) if self.page.texts.len() > first_text && index > 0 && stretch == 0.0 => {
                            // Bytes between the two pieces: a space, an unused
                            // (invisible) soft hyphen, or nothing.
                            let gap = start.wrapping_sub(last.end);
                            let soft = '\u{ad}'.len_utf8() as u32;
                            let joined = match atom.space > 0.0 {
                                true => gap == 1,
                                false => gap == 0 || (atoms[index - 1].soft_hyphen && gap == soft),
                            };
                            last.inline == inline && joined
                        }
                        _ => false,
                    };
                    if glued {
                        self.page.texts.last_mut().expect("checked above").end = end;
                        if atom.link.is_some() {
                            if let Some(area) = self.page.links.last_mut() {
                                area.rect.w = x + atom.width - area.rect.x;
                            }
                        }
                    } else {
                        self.page.texts.push(TextItem {
                            x,
                            baseline: baseline - atom.shift,
                            top,
                            height,
                            px: atom.px,
                            font: atom.font,
                            block,
                            inline,
                            start,
                            end,
                            underline: atom.underline,
                            link: atom.link.is_some(),
                            hyphen: false,
                        });
                        if let Some(link) = atom.link {
                            self.page
                                .links
                                .push(LinkArea { rect: Rect { x, y: top, w: atom.width, h: height }, link });
                        }
                    }
                }
                Content::Image { inline } => {
                    let rect = Rect { x, y: baseline - atom.ascent, w: atom.width, h: atom.ascent };
                    if let Some(link) = atom.link {
                        self.page.links.push(LinkArea { rect, link });
                    }
                    self.page.images.push(ImageItem { rect, block, inline });
                }
            }
            x += atom.width;
        }
        if span.hyphen {
            if let Some(last) = self.page.texts.last_mut() {
                last.hyphen = true;
            }
        }
    }

    fn finish(mut self) -> ChapterLayout {
        if self.page_used || self.pages.is_empty() {
            self.pages.push(std::mem::take(&mut self.page));
        }
        let last = self.pages.len() as u32 - 1;
        for id in self.pending_anchors.drain(..) {
            self.anchors.entry(id).or_insert(last);
        }
        ChapterLayout { pages: self.pages, anchors: self.anchors }
    }
}

/// How much room down the page a line of these atoms takes.
pub(crate) fn line_height(atoms: &[Atom]) -> f32 {
    let (mut ascent, mut descent, mut line_height) = (0.0f32, 0.0f32, 0.0f32);
    for atom in atoms {
        ascent = ascent.max(atom.ascent + atom.shift);
        descent = descent.max(atom.descent - atom.shift);
        line_height = line_height.max(atom.line_height);
    }
    line_height.max(ascent + descent)
}
