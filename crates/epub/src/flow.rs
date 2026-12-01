//! Turns a styled XHTML tree into the flat [`Chapter`] model.
//!
//! The builder walks the tree once. Block elements open and close
//! paragraphs; inline content is appended to the paragraph that is open.
//! Along the way it collapses whitespace, collapses vertical margins,
//! accumulates horizontal margins of nested blocks, numbers list items and
//! records anchors and links.

use std::rc::Rc;

use cogitata_css::{cascade, parse_declarations, Element, Stylesheet};
use cogitata_markup::NodeRef;
use cogitata_model::{
    Baseline, Block, BlockStyle, Cell, CellPlacer, Chapter, ImageRef, Inline, LinkId, LinkTarget, Paragraph,
    TextRun, TextStyle,
};

use crate::style::{Display, Style};

/// How the builder turns references in content into model values. Keeps
/// this module free of any knowledge about containers and spines.
pub(crate) trait Resolver {
    /// Destination of `<a href>`; `None` if it points nowhere useful.
    fn link(&self, href: &str) -> Option<LinkTarget>;
    /// Resource key for an image `src`; `None` if it cannot be loaded.
    fn image(&self, src: &str) -> Option<String>;
}

/// Sheets are applied in order; later sheets win ties.
pub(crate) fn build_chapter(
    root: NodeRef<'_>,
    sheets: &[Rc<Stylesheet>],
    resolver: &dyn Resolver,
) -> Chapter {
    let mut builder = Builder {
        sheets,
        resolver,
        chapter: Chapter::default(),
        frames: vec![Frame::default()],
        paragraph: None,
        at_line_start: true,
        pending_space: false,
        pending_margin: 0.0,
        pending_break: false,
        pending_anchors: Vec::new(),
        table: None,
    };
    let body = root.find("body").unwrap_or(root);
    let base = Style::root();
    if body.is_element() {
        // Let the book style <html> and <body>, minus their page margins.
        let html = body.parent_element().map(|html| builder.style_of(html, &base).without_spacing());
        let style = builder.style_of(body, html.as_ref().unwrap_or(&base)).without_spacing();
        builder.frames[0] = Frame { align: style.align, text_indent: style.text_indent, ..Frame::default() };
        builder.children(body, &style, Inherited::default());
    } else {
        builder.children(body, &base, Inherited::default());
    }
    builder.close_paragraph();
    // Anchors after the last content still need a home.
    if !builder.pending_anchors.is_empty() {
        let inlines = builder.pending_anchors.drain(..).map(Inline::Anchor).collect();
        builder.chapter.blocks.push(Block::Paragraph(Paragraph { style: BlockStyle::default(), inlines }));
    }
    builder.chapter
}

/// Adapter that lets the CSS matcher walk the markup tree.
struct Node<'a>(NodeRef<'a>);

impl Element for Node<'_> {
    fn tag(&self) -> &str {
        self.0.local_name()
    }
    fn id(&self) -> Option<&str> {
        self.0.attr("id")
    }
    fn has_class(&self, class: &str) -> bool {
        self.0.attr("class").is_some_and(|c| c.split_ascii_whitespace().any(|c| c == class))
    }
    fn parent(&self) -> Option<Self> {
        self.0.parent_element().map(Node)
    }
}

/// Block formatting context: what a paragraph opened here looks like.
#[derive(Debug, Clone, Copy, Default)]
struct Frame {
    align: cogitata_model::Align,
    text_indent: f32,
    margin_left: f32,
    margin_right: f32,
    keep_with_next: bool,
    /// The cell of a table that the paragraphs are in.
    cell: Option<Cell>,
}

/// State passed down through inline nesting.
#[derive(Debug, Clone, Copy, Default)]
struct Inherited {
    link: Option<LinkId>,
    list: ListKind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum ListKind {
    #[default]
    Unordered,
    Ordered,
}

struct Builder<'a> {
    sheets: &'a [Rc<Stylesheet>],
    resolver: &'a dyn Resolver,
    chapter: Chapter,
    /// Enclosing block elements; never empty.
    frames: Vec<Frame>,
    paragraph: Option<Paragraph>,
    /// No visible content on the current line yet: leading spaces are dropped.
    at_line_start: bool,
    /// Whitespace was seen and will become one space before the next text.
    pending_space: bool,
    /// Collapsed vertical margin waiting for the next paragraph.
    pending_margin: f32,
    pending_break: bool,
    /// Anchors seen while no paragraph was open.
    pending_anchors: Vec<Box<str>>,
    /// The table being read: where its next cell goes. A table inside a
    /// cell is not a grid of its own; its text is text of that cell.
    table: Option<CellPlacer>,
}

impl<'a> Builder<'a> {
    fn style_of(&self, node: NodeRef<'_>, parent: &Style) -> Style {
        let mut matched = Vec::new();
        for (index, sheet) in self.sheets.iter().enumerate() {
            sheet.collect(&Node(node), index as u32 * 1_000_000, &mut matched);
        }
        cascade(&mut matched);
        let inline = node.attr("style").map(parse_declarations).unwrap_or_default();
        parent.derive(node.local_name(), matched.iter().map(|m| m.declaration).chain(inline.iter()))
    }

    fn children(&mut self, node: NodeRef<'_>, style: &Style, inherited: Inherited) {
        let mut ordinal = node.attr("start").and_then(|s| s.parse().ok()).unwrap_or(1u32);
        for child in node.children() {
            match child.as_text() {
                Some(text) => self.text(text, style, inherited.link),
                None => self.element(child, style, inherited, &mut ordinal),
            }
        }
    }

    fn element(&mut self, node: NodeRef<'_>, parent: &Style, mut inherited: Inherited, ordinal: &mut u32) {
        let mut style = self.style_of(node, parent);
        if style.display == Display::None {
            return;
        }
        let tag = node.local_name();
        // Footnote references marked up semantically but not styled:
        // show them the conventional way, raised and small.
        let is_noteref = tag == "a"
            && (node.attr("type").is_some_and(|t| t.split_whitespace().any(|t| t == "noteref"))
                || node.attr("role") == Some("doc-noteref"));
        if is_noteref && style.baseline == Baseline::Normal && node.find("sup").is_none() {
            style.baseline = Baseline::Superscript;
            style.size *= 0.75;
        }
        match tag {
            "br" => return self.line_break(),
            "hr" => {
                self.close_paragraph();
                self.chapter.blocks.push(Block::Rule);
                return;
            }
            "img" => return self.image(node.attr("src"), inherited.link),
            // Only raster images inside SVG wrappers (typical cover pages).
            "svg" => {
                for image in node.descendants().filter(|n| n.local_name() == "image") {
                    self.image(image.attr("href"), inherited.link);
                }
                return;
            }
            "a" => {
                if let Some(target) = node.attr("href").and_then(|href| self.resolver.link(href)) {
                    inherited.link = Some(LinkId(self.chapter.links.len() as u32));
                    self.chapter.links.push(target);
                }
            }
            "ol" => inherited.list = ListKind::Ordered,
            "ul" => inherited.list = ListKind::Unordered,
            _ => {}
        }

        let anchor = node.attr("id").or_else(|| node.attr("name").filter(|_| tag == "a"));
        if style.display == Display::Inline {
            if let Some(id) = anchor {
                self.anchor(id);
            }
            self.children(node, &style, inherited);
            return;
        }

        // Block-level element.
        self.close_paragraph();
        self.pending_break |= style.break_before;
        self.pending_margin = self.pending_margin.max(style.space_top());
        if let Some(id) = anchor {
            self.pending_anchors.push(id.into());
        }
        let outer = *self.frames.last().expect("frames is never empty");
        let mut frame = Frame {
            align: style.align,
            text_indent: style.text_indent,
            margin_left: outer.margin_left + style.space_left(),
            margin_right: outer.margin_right + style.space_right(),
            keep_with_next: style.keep_with_next,
            cell: outer.cell,
        };
        let blocks_before = self.chapter.blocks.len();
        // A table, when not inside a cell of another.
        let table = tag == "table" && outer.cell.is_none() && self.table.is_none();
        if table {
            self.table = Some(CellPlacer::default());
        }
        if let (Some(placer), None) = (self.table.as_mut(), outer.cell) {
            let number = |name: &str| node.attr(name).and_then(|value| value.trim().parse().ok());
            match tag {
                "tr" => placer.next_row(),
                "td" | "th" => {
                    let (across, down) = (number("colspan").unwrap_or(1), number("rowspan").unwrap_or(1));
                    frame.cell = Some(placer.place(across, down, tag == "th"));
                    frame.text_indent = 0.0;
                }
                _ => {}
            }
        }
        self.frames.push(frame);

        if style.display == Display::ListItem {
            let marker = match inherited.list {
                ListKind::Ordered => format!("{ordinal}.\u{a0}"),
                ListKind::Unordered => "•\u{a0}".to_owned(),
            };
            *ordinal += 1;
            self.push_text(&marker, &style, None);
            self.at_line_start = true;
        }
        self.children(node, &style, inherited);
        self.close_paragraph();
        self.frames.pop();
        if table {
            self.table = None;
            self.settle_table(blocks_before);
        }

        // Bottom margin: attach to the last paragraph this element produced,
        // or carry it forward if the element produced nothing.
        let bottom = style.space_bottom();
        let produced = self.chapter.blocks.len() > blocks_before;
        match self.chapter.blocks.last_mut() {
            Some(Block::Paragraph(last)) if produced => {
                last.style.margin_bottom = last.style.margin_bottom.max(bottom);
            }
            _ => self.pending_margin = self.pending_margin.max(bottom),
        }
        self.pending_break |= style.break_after;
    }

    /// A table has been read; its paragraphs are the blocks from
    /// `first` on. One with a single column is not shown as a grid: such
    /// tables are a way to put a frame or a picture on a page, and their
    /// text reads best as text.
    fn settle_table(&mut self, first: usize) {
        let cells = self.chapter.blocks[first..].iter_mut().filter_map(|block| match block {
            Block::Paragraph(paragraph) => Some(&mut paragraph.style.cell),
            Block::Rule => None,
        });
        let mut cells: Vec<&mut Option<Cell>> = cells.collect();
        let columns = cells.iter().filter_map(|cell| cell.map(|cell| cell.column + cell.span)).max();
        if columns.is_some_and(|columns| columns < 2) {
            cells.iter_mut().for_each(|cell| **cell = None);
        }
    }

    fn text(&mut self, text: &str, style: &Style, link: Option<LinkId>) {
        if style.preformatted {
            // Whitespace collapsed before this run still separates it from
            // the text in front (`see <code>x</code>`).
            if std::mem::take(&mut self.pending_space) {
                self.push_text(" ", style, link);
            }
            for (index, line) in text.split('\n').enumerate() {
                if index > 0 {
                    self.line_break();
                }
                let line = line.trim_end_matches('\r');
                if !line.is_empty() {
                    // Non-breaking spaces keep the indentation of code.
                    self.push_text(
                        &line.replace(' ', "\u{a0}").replace('\t', "\u{a0}\u{a0}\u{a0}\u{a0}"),
                        style,
                        link,
                    );
                }
            }
            return;
        }
        // Collapse whitespace across element boundaries: a run of spaces,
        // tabs and newlines becomes one space, emitted lazily so that
        // trailing whitespace never reaches the model.
        let mut chunk = String::with_capacity(text.len());
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                self.pending_space = !self.at_line_start;
            } else {
                if std::mem::take(&mut self.pending_space) {
                    chunk.push(' ');
                }
                chunk.push(c);
                self.at_line_start = false;
            }
        }
        if !chunk.is_empty() {
            self.push_text(&chunk, style, link);
        }
    }

    /// Append text to the open paragraph, merging with the previous run
    /// when the formatting is identical.
    fn push_text(&mut self, text: &str, style: &Style, link: Option<LinkId>) {
        let text_style = TextStyle {
            size: style.size,
            family: style.family,
            bold: style.bold,
            italic: style.italic,
            underline: style.underline,
            baseline: style.baseline,
        };
        let paragraph = self.open_paragraph();
        match paragraph.inlines.last_mut() {
            Some(Inline::Text(run)) if run.style == text_style && run.link == link => run.text.push_str(text),
            _ => paragraph.inlines.push(Inline::Text(TextRun {
                text: text.to_owned(),
                style: text_style,
                link,
            })),
        }
        self.at_line_start = false;
    }

    fn image(&mut self, src: Option<&str>, link: Option<LinkId>) {
        let Some(src) = src.and_then(|src| self.resolver.image(src)) else {
            return;
        };
        if std::mem::take(&mut self.pending_space) {
            // Keep the space between text and an inline image.
            if let Some(Inline::Text(run)) = self.paragraph.as_mut().and_then(|p| p.inlines.last_mut()) {
                run.text.push(' ');
            }
        }
        self.open_paragraph().inlines.push(Inline::Image(ImageRef { src: src.into(), link }));
        self.at_line_start = false;
    }

    fn anchor(&mut self, id: &str) {
        match &mut self.paragraph {
            Some(paragraph) => paragraph.inlines.push(Inline::Anchor(id.into())),
            None => self.pending_anchors.push(id.into()),
        }
    }

    fn line_break(&mut self) {
        match &mut self.paragraph {
            Some(paragraph) => paragraph.inlines.push(Inline::LineBreak),
            // A break between blocks is used as vertical space.
            None => self.pending_margin += 1.0,
        }
        self.at_line_start = true;
        self.pending_space = false;
    }

    fn open_paragraph(&mut self) -> &mut Paragraph {
        if self.paragraph.is_none() {
            let frame = *self.frames.last().expect("frames is never empty");
            let style = BlockStyle {
                align: frame.align,
                text_indent: frame.text_indent,
                margin_top: std::mem::take(&mut self.pending_margin),
                margin_bottom: 0.0,
                margin_left: frame.margin_left,
                margin_right: frame.margin_right,
                break_before: std::mem::take(&mut self.pending_break),
                keep_with_next: frame.keep_with_next,
                cell: frame.cell,
            };
            let inlines = self.pending_anchors.drain(..).map(Inline::Anchor).collect();
            // Whitespace state was reset when the previous paragraph was
            // closed; it must not be reset here, or the space after the
            // paragraph's first words ("see <a>this</a>") would be lost.
            self.paragraph = Some(Paragraph { style, inlines });
        }
        self.paragraph.as_mut().expect("just ensured")
    }

    fn close_paragraph(&mut self) {
        self.at_line_start = true;
        self.pending_space = false;
        let Some(mut paragraph) = self.paragraph.take() else {
            return;
        };
        while matches!(paragraph.inlines.last(), Some(Inline::LineBreak)) {
            paragraph.inlines.pop();
        }
        let visible = paragraph.inlines.iter().any(|i| matches!(i, Inline::Text(_) | Inline::Image(_)));
        if visible {
            self.chapter.blocks.push(Block::Paragraph(paragraph));
        } else {
            // Nothing to show: hand its anchors and spacing to what follows.
            self.pending_margin = self.pending_margin.max(paragraph.style.margin_top);
            self.pending_break |= paragraph.style.break_before;
            for inline in paragraph.inlines {
                if let Inline::Anchor(id) = inline {
                    self.pending_anchors.push(id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cogitata_markup::{parse, Syntax};
    use cogitata_model::{Align, Target};

    struct TestResolver;
    impl Resolver for TestResolver {
        fn link(&self, href: &str) -> Option<LinkTarget> {
            Some(match href.strip_prefix('#') {
                Some(anchor) => LinkTarget::Internal(Target { chapter: 0, anchor: Some(anchor.into()) }),
                None => LinkTarget::External(href.into()),
            })
        }
        fn image(&self, src: &str) -> Option<String> {
            Some(format!("img/{src}"))
        }
    }

    fn build(html: &str, css: &str) -> Chapter {
        let doc = parse(html, Syntax::Html);
        build_chapter(doc.root(), &[Rc::new(Stylesheet::parse(css))], &TestResolver)
    }

    fn paragraphs(chapter: &Chapter) -> Vec<&Paragraph> {
        chapter
            .blocks
            .iter()
            .filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })
            .collect()
    }

    /// Render inlines compactly: `[b]` bold, `[i]` italic, `{id}` anchor,
    /// `<src>` image, `|` line break.
    fn show(paragraph: &Paragraph) -> String {
        paragraph
            .inlines
            .iter()
            .map(|inline| match inline {
                Inline::Text(run) => {
                    let mut s = String::new();
                    if run.style.bold {
                        s.push_str("[b]");
                    }
                    if run.style.italic {
                        s.push_str("[i]");
                    }
                    if run.link.is_some() {
                        s.push_str("[a]");
                    }
                    s + &run.text
                }
                Inline::Image(image) => format!("<{}>", image.src),
                Inline::Anchor(id) => format!("{{{id}}}"),
                Inline::LineBreak => "|".into(),
            })
            .collect()
    }

    #[test]
    fn keeps_the_space_after_the_first_words_of_a_paragraph() {
        let c =
            build("<body><p>visit <a href='http://x.org'>the site</a> today</p>plain <i>tail</i></body>", "");
        let p = paragraphs(&c);
        assert_eq!(show(p[0]), "visit[a] the site today");
        assert_eq!(show(p[1]), "plain[i] tail");
    }

    #[test]
    fn collapses_whitespace_across_inline_elements() {
        let c = build("<body><p>  Hello \n <b> big </b>\t<i>world</i> ! </p></body>", "");
        let p = paragraphs(&c);
        assert_eq!(p.len(), 1);
        assert_eq!(show(p[0]), "Hello[b] big[i] world !");
        // The run after </i> is plain again, with its leading space.
        assert_eq!(p[0].inlines.len(), 4);
    }

    #[test]
    fn blocks_split_paragraphs_and_collapse_margins() {
        let c = build(
            "<body><div class='box'>intro<p>one</p><p>two</p>outro</div><p></p><p>three</p></body>",
            ".box { margin: 3em 1em 2em 2em } p { margin: 1em 0; text-indent: 1.5em; text-align: justify }",
        );
        let p = paragraphs(&c);
        assert_eq!(p.iter().map(|p| show(p)).collect::<Vec<_>>(), ["intro", "one", "two", "outro", "three"]);
        assert_eq!(p[0].style.margin_top, 3.0);
        assert_eq!(p[0].style.margin_left, 2.0);
        assert_eq!(p[1].style.margin_top, 1.0);
        assert_eq!(p[1].style.text_indent, 1.5);
        assert_eq!(p[1].style.align, Align::Justify);
        assert_eq!(p[1].style.margin_left, 2.0);
        // The box's bottom margin lands on its last paragraph.
        assert_eq!(p[3].style.margin_bottom, 2.0);
        assert_eq!(p[4].style.margin_left, 0.0);
    }

    #[test]
    fn links_anchors_images_and_breaks() {
        let c = build(
            "<body><h2 id='top'>T</h2><p>see<a href='#n1' id='r1'><sup>1</sup></a> or <a href='http://x.org'>site</a>
             <br/>next <img src='a.png'/><br/></p><div id='end'></div></body>",
            "",
        );
        let p = paragraphs(&c);
        assert_eq!(show(p[0]), "{top}[b]T");
        assert!(p[0].style.keep_with_next);
        assert_eq!(show(p[1]), "see{r1}[a]1 or[a] site|next <img/a.png>");
        assert_eq!(c.links.len(), 2);
        assert!(matches!(&c.links[0], LinkTarget::Internal(t) if t.anchor.as_deref() == Some("n1")));
        assert!(matches!(&c.links[1], LinkTarget::External(u) if u == "http://x.org"));
        // The trailing empty div's anchor is preserved.
        assert_eq!(show(p[2]), "{end}");
    }

    #[test]
    fn lists_are_numbered_and_indented() {
        let c = build("<body><ol start='3'><li>a</li><li>b<ul><li>c</li></ul></li></ol></body>", "");
        let p = paragraphs(&c);
        assert_eq!(p.iter().map(|p| show(p)).collect::<Vec<_>>(), ["3.\u{a0}a", "4.\u{a0}b", "•\u{a0}c"]);
        assert_eq!(p[0].style.margin_left, 1.5);
        assert_eq!(p[2].style.margin_left, 3.0);
    }

    #[test]
    fn the_cells_of_a_table_say_where_they_stand() {
        let html = "<table><caption>Prices</caption><thead><tr><th>Thing</th><th colspan='2'>Price</th></tr></thead>\
            <tr><td rowspan='2'><p>Tea</p><p>green</p></td><td>1</td><td>2</td></tr>\
            <tr><td>3</td><td><table><tr><td>in</td><td>side</td></tr></table></td></tr></table><p>After</p>";
        let chapter = build(html, "");
        type Place = (u16, u16, u16, bool);
        let cells: Vec<(String, Option<Place>)> = paragraphs(&chapter)
            .iter()
            .map(|p| (show(p), p.style.cell.map(|cell| (cell.row, cell.column, cell.span, cell.header))))
            .collect();
        let cell = |text: &str, place| (text.to_string(), Some(place));
        assert_eq!(
            cells,
            [
                ("Prices".to_string(), None),
                cell("[b]Thing", (0, 0, 1, true)),
                cell("[b]Price", (0, 1, 2, true)),
                // Two paragraphs in one cell, which goes down two rows.
                cell("Tea", (1, 0, 1, false)),
                cell("green", (1, 0, 1, false)),
                cell("1", (1, 1, 1, false)),
                cell("2", (1, 2, 1, false)),
                // The next row begins beside it.
                cell("3", (2, 1, 1, false)),
                // A table in a cell is text of that cell.
                cell("in", (2, 2, 1, false)),
                cell("side", (2, 2, 1, false)),
                ("After".to_string(), None),
            ]
        );
        assert!(paragraphs(&chapter)[3].style.text_indent == 0.0);
        // A table of one column is a frame, not a grid: plain text.
        let framed = build("<table><tr><td><p>One</p></td></tr><tr><td>Two</td></tr></table>", "");
        assert!(paragraphs(&framed).iter().all(|p| p.style.cell.is_none()));
        assert_eq!(paragraphs(&framed).len(), 2);
    }

    #[test]
    fn hidden_and_preformatted_content() {
        let c = build(
            "<html><head><title>x</title><style>p{}</style></head><body><p class='h'>gone</p>\
             <pre>a  b\n  c</pre><hr/><svg><title>t</title><image xlink:href='c.jpg'/></svg></body></html>",
            ".h { display: none }",
        );
        let p = paragraphs(&c);
        assert_eq!(show(p[0]), "a\u{a0}\u{a0}b|\u{a0}\u{a0}c");
        assert!(matches!(c.blocks[1], Block::Rule));
        assert_eq!(show(p[1]), "<img/c.jpg>");
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn spaces_before_code_and_semantic_note_references() {
        let c = build(
            "<body><p>visit <code class='pre'>a b</code> now<a href='#n' epub:type='noteref'>7</a> \
             <a href='#m' role='doc-noteref'><sup>8</sup></a></p></body>",
            ".pre { white-space: pre-wrap }",
        );
        let p = paragraphs(&c);
        assert_eq!(show(p[0]), "visit a\u{a0}b now[a]7[a] 8");
        let styles: Vec<_> = p[0]
            .inlines
            .iter()
            .filter_map(|i| {
                if let Inline::Text(run) = i {
                    Some((run.style.baseline, run.style.size))
                } else {
                    None
                }
            })
            .collect();
        // The plain reference is raised; the one already using <sup> is
        // not shrunk twice.
        assert_eq!(styles[styles.len() - 2], (Baseline::Superscript, 0.75));
        assert_eq!(styles[styles.len() - 1], (Baseline::Superscript, 0.75));
    }
}
