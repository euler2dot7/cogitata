use cogitata_fonts::{FontKey, FontMetrics, VMetrics};
use cogitata_model::{
    Align, Block, BlockStyle, Chapter, Inline, LinkId, Paragraph, Position, TextRun, TextStyle,
};

use crate::{layout_chapter, ChapterLayout, Hyphenator, ImageSizes, LayoutConfig, NoHyphenation, Page};

/// Every character is half an em wide: with a 10px font, 5px per character.
struct Fixed;

impl FontMetrics for Fixed {
    fn v_metrics(&self, _: FontKey, px: f32) -> VMetrics {
        VMetrics { ascent: px * 0.8, descent: px * 0.2 }
    }
    fn advance(&self, _: FontKey, px: f32, ch: char) -> f32 {
        if ch == '\u{ad}' {
            0.0
        } else {
            px * 0.5
        }
    }
    fn kerning(&self, _: FontKey, _: f32, _: char, _: char) -> f32 {
        0.0
    }
}

struct Images;

impl ImageSizes for Images {
    fn size(&self, src: &str) -> Option<(u32, u32)> {
        (src == "wide.png").then_some((800, 400))
    }
}

/// 20 characters per line, 5 lines per page.
const CONFIG: LayoutConfig =
    LayoutConfig { width: 100.0, height: 50.0, base_px: 10.0, line_height: 1.0, break_at: None };

fn text(s: &str) -> Inline {
    Inline::Text(TextRun { text: s.into(), style: TextStyle::default(), link: None })
}

fn paragraph(inlines: Vec<Inline>, style: BlockStyle) -> Block {
    Block::Paragraph(Paragraph { style, inlines })
}

fn chapter(blocks: Vec<Block>) -> Chapter {
    Chapter { blocks, links: Vec::new() }
}

fn layout(chapter: &Chapter) -> ChapterLayout {
    layout_chapter(chapter, &CONFIG, &Fixed, &Images, &NoHyphenation)
}

/// The text of every item on a page, with its x and baseline.
fn items(chapter: &Chapter, page: &Page) -> Vec<(String, f32, f32)> {
    page.texts
        .iter()
        .map(|item| {
            let Block::Paragraph(p) = &chapter.blocks[item.block as usize] else { panic!() };
            let Inline::Text(run) = &p.inlines[item.inline as usize] else { panic!() };
            let mut s = run.text[item.start as usize..item.end as usize].to_owned();
            if item.hyphen {
                s.push('-');
            }
            (s, item.x, item.baseline)
        })
        .collect()
}

fn strings(chapter: &Chapter, page: &Page) -> Vec<String> {
    items(chapter, page).into_iter().map(|(s, ..)| s).collect()
}

#[test]
fn wraps_words_greedily() {
    let c = chapter(vec![paragraph(vec![text("aaaa bbbb cccc dddd eeee ffff")], BlockStyle::default())]);
    let l = layout(&c);
    assert_eq!(l.pages.len(), 1);
    // Left-aligned lines collapse into one item each.
    assert_eq!(
        items(&c, &l.pages[0]),
        [("aaaa bbbb cccc dddd".into(), 0.0, 8.0), ("eeee ffff".into(), 0.0, 18.0)]
    );
}

#[test]
fn justifies_all_but_the_last_line() {
    let style = BlockStyle { align: Align::Justify, ..BlockStyle::default() };
    let c = chapter(vec![paragraph(vec![text("aaaa bbbb cccc ddd eeee")], style)]);
    let l = layout(&c);
    let got = items(&c, &l.pages[0]);
    // First line: 15 letters + 3 spaces = 90px, so 10px spread over 3 gaps.
    assert_eq!(got.len(), 5);
    let last_word = &got[3];
    assert_eq!(last_word.0, "ddd");
    assert!((last_word.1 + 15.0 - 100.0).abs() < 0.01, "line should end flush right");
    assert_eq!(got[4], ("eeee".into(), 0.0, 18.0));
}

#[test]
fn alignment_indent_and_margins() {
    let centered = BlockStyle { align: Align::Center, ..BlockStyle::default() };
    let indented =
        BlockStyle { text_indent: 2.0, margin_left: 1.0, margin_top: 1.5, ..BlockStyle::default() };
    let right =
        BlockStyle { align: Align::Right, margin_top: 0.5, margin_right: 1.0, ..BlockStyle::default() };
    let c = chapter(vec![
        paragraph(vec![text("abcd")], centered),
        paragraph(vec![text("aaaa bbbb cccc dddd")], indented),
        paragraph(vec![text("ab")], right),
    ]);
    let l = layout(&c);
    assert_eq!(
        items(&c, &l.pages[0]),
        [
            ("abcd".into(), 40.0, 8.0),
            // Margin 15px above; first line starts at margin + indent and
            // has only 70px, so the fourth word wraps.
            ("aaaa bbbb cccc".into(), 30.0, 33.0),
            ("dddd".into(), 10.0, 43.0),
        ]
    );
    // The third paragraph's line did not fit (45 + 5 + 10 > 50).
    assert_eq!(items(&c, &l.pages[1]), [("ab".into(), 80.0, 8.0)]);
}

#[test]
fn paginates_and_maps_positions_to_pages() {
    let blocks = (0..12).map(|i| paragraph(vec![text(&format!("line{i}"))], BlockStyle::default())).collect();
    let c = chapter(blocks);
    let l = layout(&c);
    assert_eq!(l.pages.iter().map(|p| p.texts.len()).collect::<Vec<_>>(), [5, 5, 2]);
    assert_eq!(l.pages[1].start, Position { block: 5, inline: 0, byte: 0 });
    let at = |block| l.page_at(Position { block, inline: 0, byte: 0 });
    assert_eq!((at(0), at(4), at(5), at(9), at(10), at(99)), (0, 0, 1, 1, 2, 2));
}

#[test]
fn position_survives_a_font_size_change() {
    let long = "word ".repeat(200);
    let c = chapter(vec![paragraph(vec![text(long.trim_end())], BlockStyle::default())]);
    let small = layout(&c);
    let reading = small.pages[3].start;
    let big = layout_chapter(&c, &LayoutConfig { base_px: 20.0, ..CONFIG }, &Fixed, &Images, &NoHyphenation);
    assert!(big.pages.len() > small.pages.len());
    let page = &big.pages[big.page_at(reading)];
    // The page we land on contains the position we were reading.
    assert!(page.start <= reading);
    let last = page.texts.last().unwrap();
    assert!(last.end > reading.byte);
}

#[test]
fn forced_breaks_blank_lines_and_long_words() {
    let c = chapter(vec![paragraph(
        vec![
            text("ab"),
            Inline::LineBreak,
            Inline::LineBreak,
            text("cd"),
            Inline::LineBreak,
            text(&"x".repeat(45)),
        ],
        BlockStyle::default(),
    )]);
    let l = layout(&c);
    let got = items(&c, &l.pages[0]);
    assert_eq!(
        got.iter().map(|(s, _, y)| (s.len(), *y)).collect::<Vec<_>>(),
        // "ab", blank line, "cd", then 45 x's split 20 + 20 + 5 (over two pages).
        [(2, 8.0), (2, 28.0), (20, 38.0), (20, 48.0)]
    );
    assert_eq!(strings(&c, &l.pages[1]), ["xxxxx"]);
}

#[test]
fn hyphens_and_soft_hyphens() {
    let c = chapter(vec![paragraph(
        vec![text("aaaaaaaa well-known-thing bbbbbbbbbbbbbb hyphen\u{ad}ation")],
        BlockStyle::default(),
    )]);
    let l = layout(&c);
    assert_eq!(
        strings(&c, &l.pages[0]),
        ["aaaaaaaa well-known-", "thing bbbbbbbbbbbbbb", "hyphen\u{ad}ation"],
        "a soft hyphen that is not needed stays invisible inside one item"
    );
    let narrow =
        chapter(vec![paragraph(vec![text("aaaaaaaaaaaaa hyphen\u{ad}ation")], BlockStyle::default())]);
    let l = layout(&narrow);
    assert_eq!(strings(&narrow, &l.pages[0]), ["aaaaaaaaaaaaa hyphen-", "ation"]);
}

#[test]
fn anchors_links_and_styled_runs() {
    let link =
        Inline::Text(TextRun { text: "note".into(), style: TextStyle::default(), link: Some(LinkId(7)) });
    let bold = Inline::Text(TextRun {
        text: "BOLD".into(),
        style: TextStyle { bold: true, size: 2.0, ..TextStyle::default() },
        link: None,
    });
    let mut blocks: Vec<Block> =
        (0..6).map(|i| paragraph(vec![text(&format!("p{i}"))], BlockStyle::default())).collect();
    blocks.push(paragraph(
        vec![Inline::Anchor("a1".into()), text("see "), link, text("mid"), bold],
        BlockStyle::default(),
    ));
    blocks.push(paragraph(vec![Inline::Anchor("end".into())], BlockStyle::default()));
    let c = chapter(blocks);
    let l = layout(&c);
    assert_eq!(l.page_of_anchor("a1"), Some(1));
    assert_eq!(l.page_of_anchor("end"), Some(1));
    assert_eq!(l.page_of_anchor("nope"), None);

    let page = &l.pages[1];
    // Line 1 of page 2 is "p5"; the mixed line follows and is 20px tall
    // because of the double-size run.
    let mixed: Vec<_> = items(&c, page).into_iter().skip(1).collect();
    assert_eq!(mixed.iter().map(|(s, ..)| s.as_str()).collect::<Vec<_>>(), ["see", "note", "mid", "BOLD"]);
    // "see" 15px, space 5px, "note" 20px glued to "mid" 15px, then "BOLD".
    assert_eq!(mixed.iter().map(|(_, x, _)| *x).collect::<Vec<_>>(), [0.0, 20.0, 40.0, 55.0]);
    // All share one baseline: 10 (line above) + 16 (ascent of the big run).
    assert!(mixed.iter().all(|(_, _, y)| *y == 26.0));
    assert_eq!(page.link_at(25.0, 15.0), Some(LinkId(7)));
    assert_eq!(page.link_at(5.0, 15.0), None);
    assert_eq!(page.link_at(25.0, 5.0), None);
}

#[test]
fn images_scale_to_fit_and_rules_take_space() {
    let image = |src: &str| Inline::Image(cogitata_model::ImageRef { src: src.into(), link: None });
    let c = chapter(vec![
        paragraph(vec![image("missing.png"), text("cap")], BlockStyle::default()),
        Block::Rule,
        paragraph(vec![image("wide.png")], BlockStyle { align: Align::Center, ..BlockStyle::default() }),
    ]);
    let l = layout(&c);
    assert_eq!(strings(&c, &l.pages[0]), ["cap"]);
    assert_eq!(l.pages[0].rules.len(), 1);
    assert_eq!(l.pages[0].rules[0].y, 18.0);
    // 800x400 at zoom 10/16 is 500x250: shrunk to the 100px page width,
    // 50px tall, which needs a page of its own.
    assert_eq!(l.pages.len(), 2);
    let rect = l.pages[1].images[0].rect;
    assert_eq!((rect.x, rect.y, rect.w, rect.h), (0.0, 0.0, 100.0, 50.0));
}

#[test]
fn empty_chapter_has_one_empty_page() {
    let l = layout(&chapter(Vec::new()));
    assert_eq!(l.pages.len(), 1);
    assert!(l.pages[0].texts.is_empty());
    assert_eq!(l.page_at(Position::default()), 0);
}

#[test]
fn page_breaks_and_keep_with_next() {
    let heading = BlockStyle { keep_with_next: true, ..BlockStyle::default() };
    let breaking = BlockStyle { break_before: true, ..BlockStyle::default() };
    let c = chapter(vec![
        paragraph(vec![text("one")], BlockStyle::default()),
        paragraph(vec![text("two")], BlockStyle::default()),
        // Only 3 lines left on a 5-line page: the heading moves on.
        paragraph(vec![text("Heading")], heading),
        paragraph(vec![text("body")], BlockStyle::default()),
        paragraph(vec![text("new")], breaking),
    ]);
    let l = layout(&c);
    let pages: Vec<_> = l.pages.iter().map(|p| strings(&c, p)).collect();
    assert_eq!(pages, [vec!["one", "two"], vec!["Heading", "body"], vec!["new"]]);
}

#[test]
fn a_centred_line_is_not_left_alone_at_the_foot_of_a_page() {
    let centred = BlockStyle { align: Align::Center, ..BlockStyle::default() };
    let page_of = |second: BlockStyle| {
        let plain = |words: &str| paragraph(vec![text(words)], BlockStyle::default());
        let c = chapter(vec![
            plain("one"),
            plain("two"),
            plain("three"),
            plain("four"),
            paragraph(vec![text("AXIOMATA")], centred),
            paragraph(vec![text("body")], second),
        ]);
        let l = layout(&c);
        l.pages.iter().map(|p| strings(&c, p).len()).collect::<Vec<_>>()
    };
    // It looks like a heading, and goes on with the text it is over...
    assert_eq!(page_of(BlockStyle::default()), [4, 2]);
    // ... but centred lines one after another are a poem, or a title page.
    assert_eq!(page_of(centred), [5, 1]);
}

#[test]
fn words_with_an_apostrophe_are_broken_after_it() {
    let c = chapter(vec![paragraph(vec![text("aaaaaaaaaaaa b'cccccccccc dddd")], BlockStyle::default())]);
    let l = layout_chapter(&c, &CONFIG, &Fixed, &Images, &EveryTwo);
    let words = strings(&c, &l.pages[0]);
    assert_eq!(words, ["aaaaaaaaaaaa b'cccc-", "cccccc dddd"]);
}

#[test]
fn points_map_to_positions_and_ranges_to_rectangles() {
    let justified = BlockStyle { align: Align::Justify, ..BlockStyle::default() };
    let c = chapter(vec![
        // Line 1 (justified, three items): "aaaa", "bbbb", "cccccccc";
        // line 2: "dd".
        paragraph(vec![text("aaaa bbbb cccccccc dd")], justified),
        paragraph(vec![text("second")], BlockStyle::default()),
    ]);
    let l = layout(&c);
    let page = &l.pages[0];
    let at = |x, y| page.position_at(x, y, &c, &Fixed).map(|p| (p.block, p.byte));

    // Characters are 5px wide; the boundary nearest to the point wins.
    assert_eq!(at(0.0, 5.0), Some((0, 0)));
    assert_eq!(at(7.0, 5.0), Some((0, 1)));
    assert_eq!(at(8.0, 5.0), Some((0, 2)));
    assert_eq!(at(-50.0, 5.0), Some((0, 0)), "left of the line");
    assert_eq!(at(500.0, 5.0), Some((0, 18)), "right of the line: its end");
    assert_eq!(at(22.0, 5.0), Some((0, 4)), "in a gap: end of the word before");
    assert_eq!(at(2.0, 15.0), Some((0, 19)), "second line");
    assert_eq!(at(11.0, 25.0), Some((1, 2)), "second paragraph");
    assert_eq!(at(11.0, 400.0), Some((1, 2)), "below everything: nearest line");

    let pos = |block, byte| Position { block, inline: 0, byte };
    let rects = |from, to| page.range_rects(from, to, &c, &Fixed);
    // Inside one word.
    assert_eq!(rects(pos(0, 1), pos(0, 3)), [crate::Rect { x: 5.0, y: 0.0, w: 10.0, h: 10.0 }]);
    // Across justified words: one rectangle that includes the gaps.
    let line = rects(pos(0, 2), pos(0, 18));
    assert_eq!(line.len(), 1);
    assert_eq!((line[0].x, line[0].x + line[0].w), (10.0, 100.0));
    // Across lines and paragraphs: one rectangle per line.
    let multi = rects(pos(0, 5), pos(1, 3));
    assert_eq!(multi.iter().map(|r| (r.y, r.w)).collect::<Vec<_>>().len(), 3);
    assert_eq!((multi[1].y, multi[1].w), (10.0, 10.0));
    assert_eq!((multi[2].y, multi[2].w), (20.0, 15.0));
    // Empty and off-page ranges.
    assert!(rects(pos(0, 3), pos(0, 3)).is_empty());
    assert!(rects(pos(5, 0), pos(6, 0)).is_empty());
}

/// Allows a break after every second letter.
struct EveryTwo;

impl Hyphenator for EveryTwo {
    fn hyphenate(&self, word: &str, breaks: &mut Vec<usize>) {
        breaks.extend((2..word.len()).step_by(2));
    }
}

#[test]
fn hyphenates_words_that_do_not_fit() {
    // 20 characters per line. "aaaaaaaaaaaa" leaves 7 columns: room for
    // "(bbbb" plus the hyphen.
    let c = chapter(vec![paragraph(vec![text("aaaaaaaaaaaa (bbbbbbbbbb), cc dddd")], BlockStyle::default())]);
    let l = layout_chapter(&c, &CONFIG, &Fixed, &Images, &EveryTwo);
    assert_eq!(strings(&c, &l.pages[0]), ["aaaaaaaaaaaa (bbbb-", "bbbbbb), cc dddd"]);
    // Without a hyphenator the whole word moves down.
    assert_eq!(strings(&c, &layout(&c).pages[0]), ["aaaaaaaaaaaa", "(bbbbbbbbbb), cc", "dddd"]);
    // Short words and words with digits are left alone.
    let c = chapter(vec![paragraph(vec![text("aaaaaaaaaaaaaaaa bbbb x86abcdef")], BlockStyle::default())]);
    let l = layout_chapter(&c, &CONFIG, &Fixed, &Images, &EveryTwo);
    assert_eq!(strings(&c, &l.pages[0]), ["aaaaaaaaaaaaaaaa", "bbbb x86abcdef"]);
}

#[test]
fn a_requested_break_puts_any_line_at_the_top_of_a_page() {
    let words = "aaaa bbbb cccc dddd eeee ffff gggg hhhh iiii jjjj kkkk llll ".repeat(6);
    let c = chapter(vec![paragraph(vec![text(words.trim())], BlockStyle::default())]);
    let natural = layout(&c);
    let per_page = natural.pages[0].line_starts.len();
    assert!(per_page >= 3 && natural.pages.len() >= 3);
    let third_line = natural.pages[0].line_starts[2];
    let config = LayoutConfig { break_at: Some(third_line), ..CONFIG };
    let l = layout_chapter(&c, &config, &Fixed, &Images, &NoHyphenation);
    assert_eq!(l.pages[0].line_starts.len(), 2, "the page before is cut short");
    assert_eq!(l.pages[1].start, third_line);
    assert_eq!(l.pages[1].line_starts.len(), per_page, "and full pages follow from the new top");
    assert_eq!(l.pages[2].start, natural.pages[1].line_starts[2]);
    assert_eq!(l.page_at(third_line), 1);
}

mod tables {
    use cogitata_model::Cell;

    use super::*;
    use crate::Rect;

    fn cell(row: u16, column: u16, text: &str) -> Block {
        spanning(row, column, 1, text)
    }

    fn spanning(row: u16, column: u16, span: u16, text: &str) -> Block {
        let style = BlockStyle {
            cell: Some(Cell { row, column, span, header: false }),
            align: Align::Justify,
            ..BlockStyle::default()
        };
        paragraph(vec![super::text(text)], style)
    }

    /// 40 characters to a line; a row of one line of text is 16 pixels
    /// and the line of the grid above it: 5 rows to a page.
    const WIDE: LayoutConfig =
        LayoutConfig { width: 200.0, height: 90.0, base_px: 10.0, line_height: 1.0, break_at: None };

    fn wide(chapter: &Chapter) -> ChapterLayout {
        layout_chapter(chapter, &WIDE, &Fixed, &Images, &NoHyphenation)
    }

    fn across(page: &Page) -> Vec<f32> {
        page.rules.iter().filter(|rule| rule.h == 1.0).map(|rule| rule.y).collect()
    }

    fn down(page: &Page) -> Vec<(f32, f32, f32)> {
        page.rules.iter().filter(|rule| rule.w == 1.0).map(|rule| (rule.x, rule.y, rule.h)).collect()
    }

    #[test]
    fn a_small_table_is_a_grid_in_the_middle_of_the_page() {
        let chapter = chapter(vec![
            paragraph(vec![text("before")], BlockStyle::default()),
            cell(0, 0, "a"),
            cell(0, 1, "bbbb"),
            cell(1, 0, "cc"),
            cell(1, 1, "d"),
            paragraph(vec![text("after")], BlockStyle::default()),
        ]);
        let layout = wide(&chapter);
        let page = &layout.pages[0];
        // The columns are as wide as their widest cells (10 and 20), each
        // with 5 at both sides and a line on the left; a last line on
        // the right: 53 in all, from 73. The table begins 8 below the
        // paragraph before it.
        assert_eq!(
            items(&chapter, page),
            [
                ("before".to_string(), 0.0, 8.0),
                ("a".to_string(), 79.0, 30.0),
                ("bbbb".to_string(), 100.0, 30.0),
                ("cc".to_string(), 79.0, 47.0),
                ("d".to_string(), 100.0, 47.0),
                ("after".to_string(), 0.0, 69.0),
            ]
        );
        // One line above each row and one below the last; the lines
        // between the columns, row by row.
        assert_eq!(across(page), [18.0, 35.0, 52.0]);
        assert!(page.rules.iter().filter(|rule| rule.h == 1.0).all(|rule| (rule.x, rule.w) == (73.0, 53.0)));
        let lines = [73.0, 94.0, 125.0];
        assert_eq!(down(page), [lines.map(|x| (x, 18.0, 18.0)), lines.map(|x| (x, 35.0, 18.0))].concat());
        // A row is one line for scrolling.
        assert_eq!(page.line_starts.iter().map(|start| start.block).collect::<Vec<_>>(), [0, 1, 3, 5]);
        assert_eq!(page.cells.len(), 4);
        assert_eq!(page.cells[1], Rect { x: 94.0, y: 18.0, w: 31.0, h: 17.0 });
    }

    #[test]
    fn a_wide_column_takes_the_room_that_is_left_and_its_text_wraps() {
        let chapter = chapter(vec![
            cell(0, 0, "ab"),
            cell(0, 1, "one two three four five six"),
            cell(1, 0, "c"),
            // Two paragraphs in one cell stand one below the other.
            cell(1, 1, "seven"),
            cell(1, 1, "eight"),
        ]);
        let tall = LayoutConfig { height: 90.0, ..CONFIG };
        let layout = layout_chapter(&chapter, &tall, &Fixed, &Images, &NoHyphenation);
        let page = &layout.pages[0];
        // The page is 100 wide: 77 for the text of the two columns. The
        // first has what it wants (10), the second the rest (67: 13
        // characters to a line).
        assert_eq!(
            items(&chapter, page),
            [
                ("ab".to_string(), 6.0, 12.0),
                ("one two three".to_string(), 27.0, 12.0),
                ("four five six".to_string(), 27.0, 22.0),
                ("c".to_string(), 6.0, 39.0),
                ("seven".to_string(), 27.0, 39.0),
                ("eight".to_string(), 27.0, 49.0),
            ]
        );
        assert_eq!(across(page), [0.0, 27.0, 54.0]);
        assert_eq!(down(page)[..3], [(0.0, 0.0, 28.0), (21.0, 0.0, 28.0), (99.0, 0.0, 28.0)]);

        // A point in the first column, as low as the second line of the
        // second: the text of the first column is meant.
        let at = |x: f32, y: f32| page.position_at(x, y, &chapter, &Fixed).unwrap();
        assert_eq!(at(18.0, 20.0), Position { block: 0, inline: 0, byte: 2 });
        assert_eq!(at(28.0, 20.0), Position { block: 1, inline: 0, byte: 14 });
        assert_eq!(at(28.0, 8.0), Position { block: 1, inline: 0, byte: 0 });
        // A selection from one cell into the next is two pieces, though
        // their lines are at one height.
        let rects = page.range_rects(
            Position { block: 0, inline: 0, byte: 1 },
            Position { block: 1, inline: 0, byte: 3 },
            &chapter,
            &Fixed,
        );
        assert_eq!(
            rects,
            [Rect { x: 11.0, y: 4.0, w: 5.0, h: 10.0 }, Rect { x: 27.0, y: 4.0, w: 15.0, h: 10.0 }]
        );
    }

    #[test]
    fn a_page_ends_between_two_rows() {
        let rows = 7;
        let cells = (0..rows).flat_map(|row| [cell(row, 0, "left"), cell(row, 1, "right")]).collect();
        let chapter = chapter(cells);
        let layout = wide(&chapter);
        // Five rows of 17 and the last line of the grid make 86 of 90.
        assert_eq!(layout.pages.len(), 2);
        assert_eq!(layout.pages[0].texts.len(), 10);
        assert_eq!(across(&layout.pages[0]), [0.0, 17.0, 34.0, 51.0, 68.0, 85.0]);
        // The next page begins with the sixth row, and a line above it.
        assert_eq!(layout.pages[1].start, Position { block: 10, inline: 0, byte: 0 });
        assert_eq!(across(&layout.pages[1]), [0.0, 17.0, 34.0]);
        assert_eq!(layout.page_at(Position { block: 11, inline: 0, byte: 2 }), 1);
        assert_eq!(layout.page_at(Position { block: 9, inline: 0, byte: 0 }), 0);
        // Scrolled to the third row: the pages are counted from there.
        let scrolled = LayoutConfig { break_at: Some(Position { block: 4, inline: 0, byte: 0 }), ..WIDE };
        let layout = layout_chapter(&chapter, &scrolled, &Fixed, &Images, &NoHyphenation);
        assert_eq!(layout.pages.iter().map(|page| page.start.block).collect::<Vec<_>>(), [0, 4]);
    }

    #[test]
    fn a_cell_over_two_columns_has_no_line_through_it() {
        let chapter = chapter(vec![
            spanning(0, 0, 2, "a heading over both"),
            cell(1, 0, "x"),
            cell(1, 1, "y"),
            // A row without its first cell: the grid is whole all the same.
            cell(2, 1, "z"),
        ]);
        let layout = wide(&chapter);
        let page = &layout.pages[0];
        // The heading wants 95: more than the two columns (5 and 5) and
        // what is between them (11), so each gets 37 more. The table is
        // 107 wide, from 46.
        assert_eq!(items(&chapter, page)[0], ("a heading over both".to_string(), 52.0, 12.0));
        assert_eq!(items(&chapter, page)[1].1, 52.0);
        assert_eq!(items(&chapter, page)[2].1, 105.0);
        let edges = |row_top: f32| -> Vec<f32> {
            down(page).into_iter().filter(|line| line.1 == row_top).map(|line| line.0).collect()
        };
        assert_eq!(edges(0.0), [46.0, 152.0]);
        assert_eq!(edges(17.0), [46.0, 99.0, 152.0]);
        assert_eq!(edges(34.0), [46.0, 99.0, 152.0]);
    }

    #[test]
    fn what_cannot_be_a_grid_is_text() {
        // Twelve columns in 20 characters.
        let many = chapter((0..12).map(|column| cell(0, column, "ab")).collect());
        let as_text = super::layout(&many);
        assert!(as_text.pages[0].rules.is_empty() && as_text.pages[0].cells.is_empty());
        assert_eq!(as_text.pages.len(), 3, "a line each, five to a page");
        // Two tables one after the other: the rows begin again.
        let chapter =
            chapter(vec![cell(0, 0, "one"), cell(1, 0, "two"), cell(0, 0, "other"), cell(0, 1, "table")]);
        let page = &wide(&chapter).pages[0];
        assert_eq!(across(page), [0.0, 17.0, 34.0, 43.0, 60.0]);
    }

    #[test]
    fn a_row_longer_than_a_page_goes_on_on_the_next() {
        let long = (0..30).map(|number| format!("w{number:02}")).collect::<Vec<_>>().join(" ");
        let chapter = chapter(vec![cell(0, 0, "ab"), cell(0, 1, &long), cell(1, 0, "cd"), cell(1, 1, "ef")]);
        let layout = layout(&chapter);
        // Five lines to a page; the grid takes 8 pixels of the 50, so
        // four lines of the long cell go on each. The row is cut
        // between two of its lines and closed with a line of the grid.
        let shown: Vec<Vec<String>> = layout.pages.iter().map(|page| strings(&chapter, page)).collect();
        assert_eq!(
            shown,
            [
                vec!["ab", "w00 w01 w02", "w03 w04 w05", "w06 w07 w08", "w09 w10 w11"],
                vec!["w12 w13 w14", "w15 w16 w17", "w18 w19 w20", "w21 w22 w23"],
                vec!["w24 w25 w26", "w27 w28 w29", "cd", "ef"],
            ]
        );
        assert_eq!(across(&layout.pages[0]), [0.0, 47.0]);
        assert_eq!(across(&layout.pages[1]), [0.0, 47.0]);
        // The rest of the row, then the next row under it.
        assert_eq!(across(&layout.pages[2]), [0.0, 27.0, 44.0]);
        // Each page begins where its part of the long cell does.
        let starts: Vec<(u32, u32)> =
            layout.pages.iter().map(|page| (page.start.block, page.start.byte)).collect();
        assert_eq!(starts, [(0, 0), (1, 48), (1, 96)]);
        assert_eq!(layout.page_at(Position { block: 1, inline: 0, byte: 60 }), 1);
        // Nothing goes below the page.
        for page in &layout.pages {
            assert!(page.rules.iter().all(|rule| rule.y + rule.h <= 50.0), "{:?}", page.rules);
        }
    }

    #[test]
    fn a_short_row_moves_to_the_next_page_whole_and_a_long_one_is_cut() {
        // A row of `lines` lines of text after two rows of one line,
        // on a page of 90 pixels: 34 are taken.
        let pages_with = |lines: usize| {
            let text = vec!["a".repeat(33); lines].join(" ");
            let chapter = chapter(vec![
                cell(0, 0, "x"),
                cell(0, 1, "one"),
                cell(1, 0, "y"),
                cell(1, 1, "two"),
                cell(2, 0, "z"),
                cell(2, 1, &text),
            ]);
            let layout = wide(&chapter);
            layout.pages.iter().map(|page| page.texts.len()).collect::<Vec<_>>()
        };
        // Four lines fit under them (8 of grid and 40 of text).
        assert_eq!(pages_with(4), [9]);
        // Six do not: the row is short enough to stay whole.
        assert_eq!(pages_with(6), [4, 7]);
        // Seven are cut: four on this page, three on the next.
        assert_eq!(pages_with(7), [9, 3]);
    }

    #[test]
    fn a_table_is_set_smaller_before_its_words_are_broken() {
        // Characters of 10 pixels; the two words want 170 and the page
        // has 157 for them. A tenth smaller, they fit.
        let large =
            LayoutConfig { width: 200.0, height: 200.0, base_px: 20.0, line_height: 1.0, break_at: None };
        let chapter =
            chapter(vec![cell(0, 0, "abcdefghi"), cell(0, 1, "jklmnopq"), cell(1, 0, "x"), cell(1, 1, "y")]);
        let layout = layout_chapter(&chapter, &large, &Fixed, &Images, &NoHyphenation);
        let page = &layout.pages[0];
        assert_eq!(strings(&chapter, page), ["abcdefghi", "jklmnopq", "x", "y"]);
        assert!(page.texts.iter().all(|item| item.px == 18.0));
        // A table that fits is left in the size of the text.
        let small = super::chapter(vec![cell(0, 0, "abc"), cell(0, 1, "jkl")]);
        let layout = layout_chapter(&small, &large, &Fixed, &Images, &NoHyphenation);
        assert!(layout.pages[0].texts.iter().all(|item| item.px == 20.0));
    }

    #[test]
    fn words_too_long_for_the_smallest_size_are_broken_in_their_cells() {
        // Three words of 12 characters in 20 characters of page. The
        // text is 10 pixels: 9 is as small as a table gets.
        let words = ["abcdefghijkl", "mnopqrstuvwx", "yzabcdefghij"];
        let chapter =
            chapter(words.iter().enumerate().map(|(column, word)| cell(0, column as u16, word)).collect());
        let layout = layout(&chapter);
        let page = &layout.pages[0];
        // A grid all the same: three columns of 22 pixels, four
        // characters of 4.5 to a line.
        assert_eq!(
            strings(&chapter, page),
            ["abcd", "efgh", "ijkl", "mnop", "qrst", "uvwx", "yzab", "cdef", "ghij"]
        );
        assert!(page.texts.iter().all(|item| item.px == 9.0));
        assert_eq!(down(page).iter().map(|line| line.0).collect::<Vec<_>>(), [0.0, 33.0, 66.0, 99.0]);
        assert_eq!(across(page), [0.0, 32.0]);
    }
}

/// Where every line of a chapter is when its pages are laid end to end,
/// each page beginning where the one before is filled to, plus the gap
/// that was left out at its top.
fn strip(layout: &ChapterLayout) -> Vec<(Position, f32)> {
    let mut lines = Vec::new();
    let mut top = 0.0;
    for (number, page) in layout.pages.iter().enumerate() {
        if number > 0 {
            top += page.gap_above;
        }
        assert_eq!(page.line_starts.len(), page.line_tops.len(), "every line has its top");
        lines.extend(page.line_starts.iter().zip(&page.line_tops).map(|(start, y)| (*start, top + y)));
        top += page.height;
    }
    lines
}

#[test]
fn pages_laid_end_to_end_are_the_chapter_in_one_piece() {
    // Paragraphs of several lines with space between them, a rule, a picture and a heading that
    // keeps with what follows: whatever makes a page end early.
    let spaced = BlockStyle { margin_top: 0.7, margin_bottom: 0.4, ..BlockStyle::default() };
    let heading = BlockStyle { keep_with_next: true, margin_top: 1.5, ..BlockStyle::default() };
    let mut blocks = Vec::new();
    for number in 0..14 {
        let words = "some words that fill more than one line of the page ".repeat(1 + number % 3);
        blocks.push(paragraph(vec![text(&words)], spaced));
        if number % 5 == 2 {
            blocks.push(Block::Rule);
        }
        if number % 4 == 3 {
            blocks.push(paragraph(vec![text("A heading")], heading));
        }
        if number == 6 {
            let picture = Inline::Image(cogitata_model::ImageRef { src: "wide.png".into(), link: None });
            blocks.push(paragraph(vec![picture], BlockStyle::default()));
        }
    }
    let book = chapter(blocks);
    let whole = LayoutConfig { height: 1.0e6, ..CONFIG };
    let one = layout_chapter(&book, &whole, &Fixed, &Images, &NoHyphenation);
    assert_eq!(one.pages.len(), 1, "a page tall enough holds the chapter");
    let wanted = strip(&one);
    assert!(wanted.len() > 40, "{} lines", wanted.len());
    // Pages of several heights, of a few lines each and of many.
    for height in [50.0, 73.0, 120.0, 333.0] {
        let config = LayoutConfig { height, ..CONFIG };
        let pages = layout_chapter(&book, &config, &Fixed, &Images, &NoHyphenation);
        assert!(pages.pages.len() > 2, "{} pages at {height}", pages.pages.len());
        let got = strip(&pages);
        assert_eq!(got.len(), wanted.len());
        for ((line, y), (same, expected)) in got.iter().zip(&wanted) {
            assert_eq!(line, same);
            // (A picture is as large as its page allows: after one that was made smaller to fit
            // a small page, what follows is higher up by so much. Text alone is exact.)
            assert!(
                y <= &(expected + 0.01),
                "{line:?} at {y}, in one piece at {expected} (pages of {height})"
            );
        }
    }
    // Without the picture, to the pixel.
    let plain: Vec<Block> = book
        .blocks
        .iter()
        .filter(|block| !matches!(block, Block::Paragraph(p) if matches!(p.inlines[0], Inline::Image(_))))
        .cloned()
        .collect();
    let text_only = chapter(plain);
    let wanted = strip(&layout_chapter(&text_only, &whole, &Fixed, &Images, &NoHyphenation));
    for height in [50.0, 73.0, 120.0, 333.0] {
        let config = LayoutConfig { height, ..CONFIG };
        let got = strip(&layout_chapter(&text_only, &config, &Fixed, &Images, &NoHyphenation));
        assert_eq!(got.len(), wanted.len());
        for ((line, y), (_, expected)) in got.iter().zip(&wanted) {
            assert!((y - expected).abs() < 0.01, "{line:?} at {y}, in one piece at {expected} ({height})");
        }
    }
    // A page says how full it is, and an empty chapter's page is empty.
    let short = layout(&chapter(vec![paragraph(vec![text("one line")], BlockStyle::default())]));
    assert_eq!(
        (short.pages[0].height, short.pages[0].gap_above, &short.pages[0].line_tops[..]),
        (10.0, 0.0, &[0.0][..])
    );
    let empty = layout(&chapter(Vec::new()));
    assert_eq!((empty.pages[0].height, empty.pages[0].line_tops.len()), (0.0, 0));
}
