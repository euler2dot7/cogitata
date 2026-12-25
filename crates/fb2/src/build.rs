//! From the XML of an FB2 file to chapters and a table of contents.
//!
//! The builder is given the document piece by piece, as trees - the
//! cover, then for each body its sections and what lies between them -
//! and gives finished chapters back as it goes ([`Builder::drain`]), so
//! that neither the whole document nor the whole book is ever held.
//!
//! FB2 nests `<section>`s to any depth and has no notion of a "file per
//! chapter" the way EPUB has, so this module decides where chapters begin:
//! at every section of the first two levels (parts and their chapters).
//! Deeper sections stay inside their chapter under smaller headings. A
//! section's own heading travels with its first sub-section, so that a
//! part title does not sit alone on a page.
//!
//! FB2 also has no stylesheets. The looks chosen here follow the
//! conventions of printed fiction: justified paragraphs with a first-line
//! indent, centred headings, inset epigraphs, quotations and verse.

use std::collections::HashMap;

use cogitata_markup::NodeRef;
use cogitata_model::{
    Align, Baseline, Block, BlockStyle, CellPlacer, Chapter, FontFamily, ImageRef, Inline, LinkId,
    LinkTarget, Paragraph, Target, TextRun, TextStyle, TocEntry,
};

/// Sections above this depth start a chapter of their own.
const SPLIT_DEPTH: usize = 2;
/// A section's text before its first sub-section goes into that
/// sub-section's chapter if it is shorter than this many bytes (a title,
/// an epigraph); a longer introduction is a chapter of its own.
const CARRY_LIMIT: u64 = 2000;
/// Heading size by nesting level, as a multiple of the body size.
const HEADING_SIZES: [f32; 4] = [1.7, 1.45, 1.25, 1.1];
/// The chapter of a link whose target is not known when the link is
/// built (it may lie further on in the book): the book fills it in
/// when the chapter is handed out.
pub(crate) const UNRESOLVED: usize = usize::MAX;

/// The formatting in force at a point of the document.
#[derive(Debug, Clone, Copy)]
struct Flow {
    text: TextStyle,
    block: BlockStyle,
}

impl Flow {
    /// Ordinary body text.
    fn body() -> Self {
        let block = BlockStyle { align: Align::Justify, text_indent: 1.5, ..BlockStyle::default() };
        Self { text: TextStyle::default(), block }
    }

    fn inset(mut self, left: f32, right: f32) -> Self {
        self.block.margin_left += left;
        self.block.margin_right += right;
        self
    }

    /// Lines that are not prose: no indent, no justification.
    fn lines(mut self) -> Self {
        self.block.text_indent = 0.0;
        self.block.align = Align::Left;
        self
    }

    fn italic(mut self) -> Self {
        self.text.italic = true;
        self
    }

    fn aligned(mut self, align: Align) -> Self {
        self.block.text_indent = 0.0;
        self.block.align = align;
        self
    }
}

/// A paragraph being assembled.
#[derive(Default)]
struct Line {
    inlines: Vec<Inline>,
    /// The text so far ends with a space, so further whitespace adds
    /// nothing: runs of whitespace collapse to one space even when they
    /// are spread over several elements.
    trailing_space: bool,
    /// Something visible has been added.
    content: bool,
}

/// What is left when every piece has been built and every chapter
/// drained.
pub(crate) struct Built {
    pub toc: Vec<TocEntry>,
    /// The chapters that begin a body of notes.
    pub notes: Vec<usize>,
    /// The chapter of every element id, for resolving links.
    pub ids: HashMap<String, usize>,
}

/// The body being built.
struct Body {
    /// A notes body: one chapter that footnote links point into.
    notes: bool,
    /// The chapter it begins.
    chapter: usize,
    title: String,
    toc: Vec<TocEntry>,
}

#[derive(Default)]
pub(crate) struct Builder {
    /// Chapters finished and not yet drained, each with its weight.
    finished: Vec<(Chapter, u64)>,
    /// How many chapters were finished: the number of the one in hand.
    count: usize,
    body: Option<Body>,
    toc: Vec<TocEntry>,
    /// The chapters that begin a body of notes.
    notes_bodies: Vec<usize>,
    /// Chapter of every element id, for resolving links.
    ids: HashMap<String, usize>,
    // The chapter being built.
    blocks: Vec<Block>,
    links: Vec<LinkTarget>,
    /// Bytes of text in it.
    weight: u64,
    /// Anchors waiting for the next paragraph to carry them.
    anchors: Vec<Box<str>>,
    /// Extra space owed above the next block.
    gap: f32,
    /// The next section continues the current chapter instead of
    /// starting one.
    carry: bool,
    /// Inside a notes body: headings are small labels, not titles.
    notes: bool,
    bodies: usize,
    generated_anchors: usize,
}

impl Builder {
    /// The cover image as a page of its own at the front.
    pub fn cover(&mut self, image: NodeRef<'_>) {
        self.image_block(image);
        self.finish_chapter();
    }

    /// A `<body>` begins: the book itself, or (any later one, or one
    /// with a name) its notes, which become a single chapter that
    /// footnote links point into.
    pub fn begin_body(&mut self, named: bool) {
        self.end_body();
        self.finish_chapter();
        let notes = self.bodies > 0 || named;
        self.bodies += 1;
        self.body = Some(Body { notes, chapter: self.count, title: String::new(), toc: Vec::new() });
    }

    /// A top-level `<section>` of the body in hand.
    pub fn body_section(&mut self, section: NodeRef<'_>) {
        let Some(mut body) = self.body.take() else { return };
        if body.notes {
            self.notes = true;
            self.section(section, SPLIT_DEPTH, &mut Vec::new());
            self.notes = false;
        } else {
            self.section(section, 0, &mut body.toc);
        }
        self.body = Some(body);
    }

    /// Any other element of the body in hand: its title, an epigraph...
    pub fn body_block(&mut self, node: NodeRef<'_>) {
        let Some(mut body) = self.body.take() else { return };
        match (body.notes, node.local_name()) {
            (_, "section") => {
                self.body = Some(body);
                return self.body_section(node);
            }
            (true, "title") => body.title = self.title(node, 0),
            (true, _) => self.block(node, Flow::body(), SPLIT_DEPTH),
            (false, _) => self.block(node, Flow::body(), 0),
        }
        self.body = Some(body);
    }

    /// The body in hand has ended.
    pub fn end_body(&mut self) {
        let Some(mut body) = self.body.take() else { return };
        if !body.notes {
            self.toc.append(&mut body.toc);
        } else if !self.blocks.is_empty() {
            // Without a title of its own the reader names it: it is told
            // that these are notes, not what to call them.
            self.notes_bodies.push(body.chapter);
            let target = Target { chapter: body.chapter, anchor: None };
            self.toc.push(TocEntry { title: body.title, target, children: Vec::new() });
        }
        self.finish_chapter();
    }

    /// The chapters finished since the last call, in order, each with
    /// its weight. Links to places by id have [`UNRESOLVED`] for their
    /// chapter until the whole book is known ([`Built::ids`]).
    pub fn drain(&mut self) -> impl Iterator<Item = (Chapter, u64)> + '_ {
        self.finished.drain(..)
    }

    /// Every piece has been given: close what is open, so that the last
    /// chapters can be drained.
    pub fn end(&mut self) {
        self.end_body();
        self.finish_chapter();
    }

    /// What remains once the chapters are drained.
    pub fn finish(self) -> Built {
        Built { toc: self.toc, notes: self.notes_bodies, ids: self.ids }
    }

    fn finish_chapter(&mut self) {
        self.carry = false;
        self.gap = 0.0;
        if self.blocks.is_empty() {
            // Nothing was written: waiting anchors go to the next chapter,
            // which gets the same index.
            return;
        }
        self.anchors.clear();
        let blocks = std::mem::take(&mut self.blocks);
        let chapter = Chapter { blocks, links: std::mem::take(&mut self.links) };
        self.finished.push((chapter, std::mem::take(&mut self.weight).max(1)));
        self.count += 1;
    }

    /// Remember where an element id is and anchor the next paragraph to it.
    fn mark(&mut self, id: &str) {
        self.ids.insert(id.to_owned(), self.count);
        self.anchors.push(id.into());
    }

    fn section(&mut self, node: NodeRef<'_>, depth: usize, toc: &mut Vec<TocEntry>) {
        if depth < SPLIT_DEPTH && !self.carry {
            self.finish_chapter();
        }
        self.carry = false;
        let chapter = self.count;
        // A section that opens its chapter is found by the chapter alone;
        // one further down needs an anchor, its own id or a made-up one.
        let opens_chapter = self.blocks.is_empty();
        let mut anchor = node.attr("id").map(str::to_owned);
        if let Some(id) = &anchor {
            self.mark(id);
        } else if !opens_chapter {
            self.generated_anchors += 1;
            let name = format!("cogitata-section-{}", self.generated_anchors);
            self.anchors.push(name.as_str().into());
            anchor = Some(name);
        }

        let mut title: Option<String> = None;
        let mut children = Vec::new();
        let mut before_subsections = true;
        for child in node.elements() {
            match child.local_name() {
                "title" => {
                    let text = self.title(child, depth + 1);
                    title.get_or_insert(text);
                }
                "section" => {
                    if std::mem::take(&mut before_subsections) {
                        self.carry = self.weight < CARRY_LIMIT;
                    }
                    self.section(child, depth + 1, &mut children);
                }
                _ => self.block(child, Flow::body(), depth + 1),
            }
        }
        match title.filter(|title| !title.is_empty()) {
            Some(title) => {
                let anchor = anchor.filter(|_| !opens_chapter);
                toc.push(TocEntry { title, target: Target { chapter, anchor }, children });
            }
            // An untitled section cannot be listed; its sub-sections move up.
            None => toc.append(&mut children),
        }
    }

    /// A `<title>`: one heading paragraph per `<p>`. Returns its text.
    fn title(&mut self, node: NodeRef<'_>, level: usize) -> String {
        let mut text = String::new();
        let mut first = true;
        for line in node.elements().filter(|e| e.local_name() == "p") {
            for word in line.text().split_whitespace() {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(word);
            }
            let mut flow = Flow::body().aligned(Align::Left);
            flow.text.bold = true;
            flow.block.keep_with_next = true;
            if self.notes {
                // The number of a note, not a heading.
                self.gap = self.gap.max(0.7);
            } else {
                flow.text.size = HEADING_SIZES[level.min(HEADING_SIZES.len() - 1)];
                flow.block.align = Align::Center;
                flow.block.margin_bottom = 0.2;
                self.gap = self.gap.max(if first { 1.2 } else { 0.0 });
            }
            first = false;
            self.paragraph(line, flow);
        }
        self.gap = if self.notes { 0.0 } else { 0.7 };
        text
    }

    /// Any block-level element.
    fn block(&mut self, node: NodeRef<'_>, flow: Flow, depth: usize) {
        match node.local_name() {
            "empty-line" => self.gap += 1.0,
            "title" => {
                self.title(node, depth);
            }
            "subtitle" => {
                let mut heading = flow.aligned(Align::Center);
                heading.text.bold = true;
                heading.block.keep_with_next = true;
                self.gap = self.gap.max(0.8);
                self.paragraph(node, heading);
                self.gap = 0.4;
            }
            "epigraph" => self.group(node, flow.inset(4.0, 0.0).lines().italic(), depth),
            "cite" => self.group(node, flow.inset(2.0, 2.0), depth),
            "annotation" => self.group(node, flow.italic(), depth),
            "poem" => self.group(node, flow.inset(3.0, 0.0).lines(), depth),
            "stanza" => self.group(node, flow, depth),
            "text-author" | "date" => self.paragraph(node, flow.aligned(Align::Right).italic()),
            "image" => self.image_block(node),
            "table" => self.table(node, flow.lines()),
            // A section in an unexpected place: keep its text where it is.
            "section" => self.section(node, depth.max(SPLIT_DEPTH), &mut Vec::new()),
            _ => self.paragraph(node, flow),
        }
    }

    /// A container of blocks (a quotation, a poem...), set off by space.
    fn group(&mut self, node: NodeRef<'_>, flow: Flow, depth: usize) {
        self.gap = self.gap.max(0.8);
        if let Some(id) = node.attr("id") {
            self.mark(id);
        }
        for child in node.elements() {
            self.block(child, flow, depth);
        }
        self.gap = self.gap.max(0.8);
    }

    fn paragraph(&mut self, node: NodeRef<'_>, flow: Flow) {
        if let Some(id) = node.attr("id") {
            self.mark(id);
        }
        let mut line = Line::default();
        self.inlines(node, flow.text, None, &mut line);
        self.push_line(line, flow.block);
    }

    /// A table: each cell is a paragraph that says where in the table
    /// it stands. The layout makes a grid of them.
    fn table(&mut self, node: NodeRef<'_>, flow: Flow) {
        if let Some(id) = node.attr("id") {
            self.mark(id);
        }
        let mut placer = CellPlacer::default();
        for row in node.descendants().filter(|e| e.local_name() == "tr") {
            placer.next_row();
            for cell in row.elements().filter(|e| matches!(e.local_name(), "td" | "th")) {
                let number = |name: &str| cell.attr(name).and_then(|value| value.trim().parse().ok());
                let header = cell.local_name() == "th";
                let place =
                    placer.place(number("colspan").unwrap_or(1), number("rowspan").unwrap_or(1), header);
                let mut style = flow.text;
                style.bold |= header;
                let mut block = flow.block;
                block.cell = Some(place);
                block.align = match cell.attr("align") {
                    Some("right") => Align::Right,
                    Some("center") => Align::Center,
                    _ => Align::Left,
                };
                if let Some(id) = cell.attr("id") {
                    self.mark(id);
                }
                let mut line = Line::default();
                self.inlines(cell, style, None, &mut line);
                self.push_line(line, block);
            }
        }
        self.gap = self.gap.max(0.4);
    }

    fn image_block(&mut self, node: NodeRef<'_>) {
        let Some(src) = node.attr("href").map(|href| href.trim_start_matches('#')) else {
            return;
        };
        if let Some(id) = node.attr("id") {
            self.mark(id);
        }
        let mut line = Line::default();
        line.inlines.push(Inline::Image(ImageRef { src: src.into(), link: None }));
        line.content = true;
        let style =
            BlockStyle { align: Align::Center, margin_top: 0.5, margin_bottom: 0.5, ..BlockStyle::default() };
        self.push_line(line, style);
    }

    /// Add an assembled paragraph to the chapter, unless it is empty.
    fn push_line(&mut self, mut line: Line, mut style: BlockStyle) {
        // No space at the end of a paragraph.
        if line.trailing_space {
            if let Some(Inline::Text(last)) = line.inlines.last_mut() {
                last.text.pop();
                if last.text.is_empty() {
                    line.inlines.pop();
                }
            }
        }
        if !line.content {
            // Anchors inside it wait for a paragraph that will be shown.
            self.anchors.extend(line.inlines.into_iter().filter_map(|inline| match inline {
                Inline::Anchor(id) => Some(id),
                _ => None,
            }));
            return;
        }
        style.margin_top += std::mem::take(&mut self.gap);
        let mut inlines: Vec<Inline> = self.anchors.drain(..).map(Inline::Anchor).collect();
        inlines.extend(line.inlines);
        self.blocks.push(Block::Paragraph(Paragraph { style, inlines }));
    }

    /// The inline content of an element.
    fn inlines(&mut self, node: NodeRef<'_>, style: TextStyle, link: Option<LinkId>, line: &mut Line) {
        for child in node.children() {
            if let Some(text) = child.as_text() {
                self.text(text, style, link, line);
                continue;
            }
            if !child.is_element() {
                continue;
            }
            let (mut style, mut link) = (style, link);
            let raise = |style: &mut TextStyle, baseline| {
                style.baseline = baseline;
                style.size *= 0.75;
            };
            match child.local_name() {
                "strong" => style.bold = true,
                "emphasis" => style.italic = true,
                "code" => style.family = FontFamily::Mono,
                "sup" => raise(&mut style, Baseline::Superscript),
                "sub" => raise(&mut style, Baseline::Subscript),
                "a" => {
                    if let Some(href) = child.attr("href") {
                        link = Some(self.link(href));
                    }
                    // Footnote references are shown raised and small.
                    let is_note = child.attr("type") == Some("note");
                    if is_note && style.baseline == Baseline::Normal && child.find("sup").is_none() {
                        raise(&mut style, Baseline::Superscript);
                    }
                }
                "image" => {
                    if let Some(src) = child.attr("href").map(|href| href.trim_start_matches('#')) {
                        line.inlines.push(Inline::Image(ImageRef { src: src.into(), link }));
                        line.content = true;
                        line.trailing_space = false;
                    }
                    continue;
                }
                _ => {}
            }
            if let Some(id) = child.attr("id") {
                self.ids.insert(id.to_owned(), self.count);
                line.inlines.push(Inline::Anchor(id.into()));
            }
            self.inlines(child, style, link, line);
        }
    }

    /// Add text to a paragraph, collapsing runs of whitespace to one space.
    fn text(&mut self, text: &str, style: TextStyle, link: Option<LinkId>, line: &mut Line) {
        let mut run = String::with_capacity(text.len());
        for ch in text.chars() {
            // A no-break space is content, not collapsible whitespace.
            if ch.is_whitespace() && ch != '\u{a0}' {
                // The space keeps the style of the place it was written
                // in; none is needed at the start of a paragraph.
                if line.content && !line.trailing_space {
                    run.push(' ');
                    line.trailing_space = true;
                }
                continue;
            }
            line.content = true;
            line.trailing_space = false;
            run.push(ch);
        }
        if !run.is_empty() {
            self.weight += run.len() as u64;
            line.inlines.push(Inline::Text(TextRun { text: run, style, link }));
        }
    }

    fn link(&mut self, href: &str) -> LinkId {
        let target = match href.strip_prefix('#') {
            Some(id) => LinkTarget::Internal(Target { chapter: UNRESOLVED, anchor: Some(id.to_owned()) }),
            None => LinkTarget::External(href.to_owned()),
        };
        self.links.push(target);
        LinkId(self.links.len() as u32 - 1)
    }
}
