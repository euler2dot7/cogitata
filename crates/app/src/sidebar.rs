//! The sidebar: a panel on the left with the table of contents, the
//! bookmarks and the highlights, one tab each - and, while words are
//! looked for, the places where they stand.
//!
//! It only shows rows and reports what was pointed at; what a row *means*
//! (where it leads) is the caller's business. A title too long for one
//! line takes two, so that entries which differ only at their end can be
//! told apart; each row can say at its right where it leads (a page, a
//! share of the book). A row that stands for a branch of a tree has a
//! small arrow before its title, which says whether the branch is open
//! and can be pointed at by itself. The page beside the sidebar is dimmed
//! while it is open.

use cogitata_fonts::{FontBackend, FontKey};
use cogitata_render::{draw_text, Canvas, Color, Theme};

use crate::chrome::{border, elide, surface, wrap, UI_BOLD, UI_FONT};
use crate::icons::{draw_icon, fill_shape, Icon};

/// Sizes in logical pixels.
/// The width it has until the reader chooses another, and the
/// narrowest it can be made.
pub const DEFAULT_WIDTH: f32 = 320.0;
pub const MIN_WIDTH: f32 = 200.0;
/// How near its right edge a press takes hold of it, to drag it.
const EDGE_GRIP: f32 = 5.0;
/// The pin button in the corner of the tab row.
const PIN_WIDTH: f32 = 36.0;
const PADDING: f32 = 16.0;
const TABS_HEIGHT: f32 = 44.0;
const TAB_PX: f32 = 13.5;
const TAB_GAP: f32 = 20.0;
const ROW_PX: f32 = 14.0;
const ROW_HEIGHT: f32 = 30.0;
/// What a second line of a title adds to a row.
const LINE_HEIGHT: f32 = 18.0;
/// How dark the page beside the sidebar is made (0 to 255).
const DIM: u8 = 70;
const INDENT_PER_LEVEL: f32 = 14.0;
/// The room before the titles of a tree for the arrows of its branches,
/// and the size of an arrow.
const FOLD_WIDTH: f32 = 16.0;
const FOLD_ARROW: f32 = 8.0;
/// Width of the shadow the sidebar casts on the page beside it.
const SHADOW: f32 = 14.0;
const SHADOW_STRENGTH: f32 = 44.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Contents,
    Bookmarks,
    Highlights,
    /// The places where the words looked for stand: there only while a
    /// search is in hand.
    Search,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Contents, Tab::Bookmarks, Tab::Highlights, Tab::Search];

    /// The tabs there are, while words are looked for and otherwise.
    fn all(searching: bool) -> &'static [Tab] {
        &Self::ALL[..if searching { 4 } else { 3 }]
    }

    fn label(self) -> &'static str {
        match self {
            Tab::Contents => "Contents",
            Tab::Bookmarks => "Bookmarks",
            Tab::Highlights => "Highlights",
            Tab::Search => "Search",
        }
    }

    /// Shown instead of an empty list: says how to fill it.
    fn empty_hint(self) -> &'static str {
        match self {
            Tab::Contents => "This book has no table of contents.",
            Tab::Bookmarks => "No bookmarks yet.\nPress B to bookmark the page you are reading.",
            Tab::Highlights => {
                "No highlights yet.\nDrag over text to select it, then press H to highlight it or M to add a note."
            }
            Tab::Search => "Looking for it…",
        }
    }

    pub fn next(self, searching: bool) -> Self {
        let all = Self::all(searching);
        let at = all.iter().position(|&tab| tab == self).unwrap_or(all.len() - 1);
        all[(at + 1) % all.len()]
    }
}

/// One line of the list.
#[derive(Debug)]
pub struct Row {
    /// Nesting level; indents the row.
    pub depth: usize,
    pub title: String,
    /// Small colour swatch before the title.
    pub swatch: Option<Color>,
    /// Where the row leads, shown small at its right: "241", "12%".
    pub detail: Option<String>,
    /// The row is a branch with rows below it: open (`true`) or closed.
    pub fold: Option<bool>,
}

/// A row as it was last drawn, for hit-testing.
#[derive(Debug, Clone, Copy)]
struct Slot {
    row: usize,
    top: f32,
    height: f32,
    /// Where its arrow is, from and to, if it has one.
    arrow: Option<(f32, f32)>,
}

/// What is at a point of the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(Tab),
    Row(usize),
    /// The arrow of a row that is a branch: opens or closes it.
    Fold(usize),
    /// The pin: keeps the sidebar open beside the page.
    Pin,
    /// Its right edge, which can be dragged to make it wider or narrower.
    Edge,
    /// The sidebar itself, but nothing that reacts.
    Background,
    /// The page beside the sidebar.
    Outside,
}

#[derive(Debug)]
pub struct Sidebar {
    tab: Tab,
    /// Words are being looked for: there is a tab for the places found.
    searching: bool,
    /// What an empty list says, if not what its tab does.
    hint: Option<String>,
    rows: Vec<Row>,
    selected: usize,
    /// Row marked as "you are here".
    current: Option<usize>,
    hovered: Option<usize>,
    /// Index of the first row shown.
    top: usize,
    /// The list is scrolled by the selection (keys) rather than by
    /// the wheel: the selected row is then kept in view.
    follow_selection: bool,
    // Geometry of the last draw, for hit-testing.
    width: f32,
    tabs_height: f32,
    /// Horizontal extent of each tab's click area.
    tab_spans: [(f32, f32); 4],
    /// The rows shown.
    slots: Vec<Slot>,
}

impl Sidebar {
    pub fn new(tab: Tab, rows: Vec<Row>, current: Option<usize>) -> Self {
        Self {
            tab,
            searching: tab == Tab::Search,
            hint: None,
            rows,
            selected: current.unwrap_or(0),
            current,
            hovered: None,
            top: 0,
            follow_selection: true,
            width: 0.0,
            tabs_height: 0.0,
            tab_spans: [(0.0, 0.0); 4],
            slots: Vec::new(),
        }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn searching(&self) -> bool {
        self.searching
    }

    /// Whether there is a tab for the places found by a search.
    pub fn set_searching(&mut self, searching: bool) {
        self.searching = searching;
    }

    /// What is said in place of the rows while there are none.
    pub fn set_hint(&mut self, hint: String) {
        self.hint = Some(hint);
    }

    /// The row marked as "you are here".
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// Rows that fit on screen (known after the first draw).
    pub fn page_len(&self) -> usize {
        self.slots.len().max(1)
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.rows.len().saturating_sub(1));
        self.follow_selection = true;
    }

    pub fn move_by(&mut self, delta: isize) {
        self.select(self.selected.saturating_add_signed(delta));
    }

    /// Scroll the list by rows, leaving the selection where it is.
    pub fn scroll_by(&mut self, rows: isize) {
        self.top = self.top.saturating_add_signed(rows).min(self.rows.len().saturating_sub(1));
        self.follow_selection = false;
    }

    /// How the list is scrolled, to be given to the sidebar that takes
    /// this one's place with nearly the same rows.
    pub fn scroll(&self) -> (usize, bool) {
        (self.top, self.follow_selection)
    }

    pub fn keep_scroll(&mut self, (top, follow_selection): (usize, bool)) {
        self.top = top.min(self.rows.len().saturating_sub(1));
        self.follow_selection = follow_selection;
    }

    /// The width it was last drawn with, in pixels.
    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn select_last(&mut self) {
        self.select(usize::MAX);
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        let grip = EDGE_GRIP * (self.tabs_height / TABS_HEIGHT).max(1.0);
        if (x - self.width).abs() <= grip {
            return Hit::Edge;
        }
        if x >= self.width {
            return Hit::Outside;
        }
        if y < self.tabs_height {
            if x >= self.width - PIN_WIDTH * (self.tabs_height / TABS_HEIGHT) {
                return Hit::Pin;
            }
            let tab = Tab::all(self.searching)
                .iter()
                .zip(self.tab_spans)
                .find(|&(_, (from, to))| x >= from && x < to);
            return tab.map_or(Hit::Background, |(&tab, _)| Hit::Tab(tab));
        }
        match self.slots.iter().find(|slot| y >= slot.top && y < slot.top + slot.height) {
            Some(slot) if slot.arrow.is_some_and(|(from, to)| x >= from && x < to) => Hit::Fold(slot.row),
            Some(slot) => Hit::Row(slot.row),
            None => Hit::Background,
        }
    }

    /// The pointer moved. Returns whether the sidebar looks different now.
    pub fn hover(&mut self, x: f32, y: f32) -> bool {
        let hovered = match self.hit(x, y) {
            Hit::Row(row) | Hit::Fold(row) => Some(row),
            _ => None,
        };
        std::mem::replace(&mut self.hovered, hovered) != hovered
    }

    /// The lines of a row's title in a width: one or two. A title too
    /// long for two keeps its end as well as its start - chapters in
    /// parts differ only there ("... Part one", "... Part two") - and
    /// is cut in the middle of the second line.
    fn title_lines(fonts: &dyn FontBackend, font: FontKey, px: f32, title: &str, width: f32) -> Vec<String> {
        let width = width.max(px);
        let mut lines = wrap(fonts, font, px, title, width);
        if lines.len() <= 2 {
            return lines;
        }
        let rest = lines[1..].join(" ");
        lines.truncate(1);
        // The last words that fit in about two fifths of the line, and
        // as much of the start as fits before them.
        let mut tail = String::new();
        for word in rest.split(' ').rev() {
            let longer = if tail.is_empty() { word.to_owned() } else { format!("{word} {tail}") };
            if fonts.text_width(font, px, &longer) > width * 0.42 {
                break;
            }
            tail = longer;
        }
        let room = width - fonts.text_width(font, px, &tail) - fonts.advance(font, px, ' ');
        let head = elide(fonts, font, px, &rest, room.max(px));
        lines.push(if tail.is_empty() { head.into_owned() } else { format!("{head} {tail}") });
        lines
    }

    /// The same for a piece of text from the book, which is read from
    /// its start: cut at the end of the second line.
    fn text_lines(fonts: &dyn FontBackend, font: FontKey, px: f32, text: &str, width: f32) -> Vec<String> {
        let width = width.max(px);
        let mut lines = wrap(fonts, font, px, text, width);
        if lines.len() > 2 {
            let rest = lines[1..].join(" ");
            lines.truncate(1);
            lines.push(elide(fonts, font, px, &rest, width).into_owned());
        }
        lines
    }

    /// Draw the sidebar `width` pixels wide. `docked`: it stands beside
    /// the page (which has been given the rest of the window) rather
    /// than lying over it.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<'_>,
        fonts: &dyn FontBackend,
        theme: &Theme,
        scale: f32,
        width: f32,
        docked: bool,
    ) {
        let (view_width, height) = (canvas.width() as f32, canvas.height() as f32);
        let width = width.max(MIN_WIDTH * scale).min(view_width * 0.9).round();
        let padding = PADDING * scale;
        let surface = surface(theme);
        canvas.fill_rect(0, 0, width as u32, canvas.height(), surface);
        canvas.fill_rect(width as i32, 0, 1, canvas.height(), border(theme));
        self.width = width;
        if !docked {
            // Lying over the page: the page steps back, and a soft
            // shadow falls on it.
            canvas.tint_rect(width as i32 + 1, 0, canvas.width(), canvas.height(), Color(0, 0, 0), DIM);
            let reach = (SHADOW * scale).round().max(1.0) as usize;
            let fade: Vec<u8> = (0..reach)
                .map(|column| (SHADOW_STRENGTH * (1.0 - column as f32 / reach as f32).powi(2)) as u8)
                .collect();
            let coverage = fade.repeat(canvas.height() as usize);
            canvas.blend_mask(width as i32 + 1, 0, reach as u32, canvas.height(), &coverage, Color(0, 0, 0));
        }

        // Tabs: the open one in the text colour with an accent line under it.
        let tabs_height = (TABS_HEIGHT * scale).round();
        let tabs = Tab::all(self.searching);
        // As many as there are fit before the pin: closer together, and
        // if that is not enough, in smaller letters.
        let room = width - padding - PIN_WIDTH * scale;
        let labels = |px: f32| tabs.iter().map(|tab| fonts.text_width(UI_BOLD, px, tab.label())).sum::<f32>();
        let between = (tabs.len() - 1) as f32;
        let gap = ((room - labels(TAB_PX * scale)) / between).clamp(TAB_GAP * 0.5 * scale, TAB_GAP * scale);
        let fit = ((room - gap * between) / labels(TAB_PX * scale)).clamp(0.75, 1.0);
        let px = TAB_PX * scale * fit;
        let mut x = padding;
        self.tab_spans = Default::default();
        for (index, &tab) in tabs.iter().enumerate() {
            let active = tab == self.tab;
            let quiet = theme.text.mix(theme.background, 90);
            let (font, color) = if active { (UI_BOLD, theme.text) } else { (UI_FONT, quiet) };
            // Measured in bold either way, so tabs do not shift when switching.
            let label_width = fonts.text_width(UI_BOLD, px, tab.label());
            draw_text(canvas, fonts, font, px, x, tabs_height / 2.0 + px * 0.36, tab.label(), color);
            if active {
                let line = (2.0 * scale).round();
                canvas.fill_rect(
                    x as i32,
                    (tabs_height - line) as i32,
                    label_width as u32,
                    line as u32,
                    theme.link,
                );
            }
            self.tab_spans[index] = (x - gap / 2.0, x + label_width + gap / 2.0);
            x += label_width + gap;
        }
        // The pin, in the corner: solid while the sidebar is kept open.
        let pin = (width - PIN_WIDTH * scale / 2.0, tabs_height / 2.0);
        let pin_colour = if docked { theme.link } else { theme.text.mix(theme.background, 90) };
        draw_icon(canvas, Icon::Pin { solid: docked }, pin, scale, pin_colour);
        canvas.fill_rect(0, tabs_height as i32, width as u32, 1, border(theme));
        self.tabs_height = tabs_height;

        let row_px = ROW_PX * scale;
        let small = row_px * 0.86;
        let row_height = (ROW_HEIGHT * scale).round();
        let line_height = (LINE_HEIGHT * scale).round();
        let list_y = tabs_height + (8.0 * scale).round();
        let list_bottom = height - 8.0 * scale;
        self.slots.clear();

        if self.rows.is_empty() {
            let mut baseline = list_y + row_height * 0.7;
            let hint = self.hint.as_deref().unwrap_or(self.tab.empty_hint());
            for line in wrap(fonts, UI_FONT, row_px, hint, width - 2.0 * padding) {
                draw_text(canvas, fonts, UI_FONT, row_px, padding, baseline, &line, theme.muted);
                baseline += (row_px * 1.5).round();
            }
            return;
        }

        // What a row shows, and so how tall it is.
        let rows = &self.rows;
        let current = self.current;
        // A tree keeps room for the arrows before all its titles, so
        // that they stand in line.
        let gutter =
            if rows.iter().any(|row| row.fold.is_some()) { (FOLD_WIDTH * scale).round() } else { 0.0 };
        let measure = |index: usize| {
            let row = &rows[index];
            let mut left = padding + gutter + row.depth.min(6) as f32 * INDENT_PER_LEVEL * scale;
            if row.swatch.is_some() {
                left += (row_px * 0.8).round() + row_px * 0.6;
            }
            let detail = row.detail.as_deref().map_or(0.0, |d| fonts.text_width(UI_FONT, small, d) + row_px);
            let font = if Some(index) == current { UI_BOLD } else { UI_FONT };
            let room = width - left - padding - detail;
            let lines = match self.tab {
                Tab::Search => Self::text_lines(fonts, font, row_px, &row.title, room),
                _ => Self::title_lines(fonts, font, row_px, &row.title, room),
            };
            let tall = row_height + (lines.len().saturating_sub(1)) as f32 * line_height;
            (left, font, lines, tall)
        };
        // Keep the selection in view: start no later than it, and no
        // earlier than lets it fit.
        self.top = self.top.min(rows.len() - 1);
        if self.follow_selection {
            self.top = self.top.min(self.selected);
        }
        while self.follow_selection {
            let mut bottom = list_y;
            let fits = (self.top..=self.selected).all(|index| {
                bottom += measure(index).3;
                bottom <= list_bottom
            });
            if fits || self.top >= self.selected {
                break;
            }
            self.top += 1;
        }

        let mut y = list_y;
        for (index, row) in rows.iter().enumerate().skip(self.top) {
            let (left, font, lines, tall) = measure(index);
            if y + tall > list_bottom && index > self.top {
                break;
            }
            // The selection (where Enter goes) is a fill; "you are
            // here" is a bar at the edge and bold type, whichever row
            // is selected.
            let shade = if index == self.selected {
                Some(surface.mix(theme.link, 56))
            } else if Some(index) == self.hovered {
                Some(surface.mix(theme.text, 18))
            } else {
                None
            };
            if let Some(shade) = shade {
                canvas.fill_rect(0, y as i32, width as u32, tall as u32, shade);
            }
            if Some(index) == current {
                canvas.fill_rect(0, y as i32, (3.0 * scale).round() as u32, tall as u32, theme.link);
            }
            if let Some(color) = row.swatch {
                let side = (row_px * 0.8).round();
                let swatch_x = left - side - row_px * 0.6;
                let swatch_y = (y + (row_height - side) / 2.0) as i32;
                canvas.fill_rect(swatch_x as i32, swatch_y, side as u32, side as u32, color);
            }
            // The arrow of a branch: to the right while it is closed,
            // down while it is open.
            let arrow = row.fold.map(|open| {
                let size = (FOLD_ARROW * scale).round();
                let corner =
                    (left - gutter + (gutter - size) / 2.0 - 2.0 * scale, y + (row_height - size) / 2.0);
                let colour = theme.text.mix(theme.background, 110);
                fill_shape(canvas, corner, (size, size), colour, |x, y| {
                    let (along, across) = if open { (y, x) } else { (x, y) };
                    let reach = size * 0.62;
                    let from = (size - reach) / 2.0;
                    along >= from
                        && (across - size / 2.0).abs() <= (size / 2.0) * (1.0 - (along - from) / reach)
                });
                (left - gutter - 4.0 * scale, left)
            });
            let mut baseline = y + (row_height + row_px * 0.7) / 2.0;
            if let Some(detail) = &row.detail {
                let x = width - padding - fonts.text_width(UI_FONT, small, detail);
                draw_text(canvas, fonts, UI_FONT, small, x, baseline, detail, theme.muted);
            }
            for line in &lines {
                draw_text(canvas, fonts, font, row_px, left, baseline, line, theme.text);
                baseline += line_height;
            }
            self.slots.push(Slot { row: index, top: y, height: tall, arrow });
            y += tall;
        }

        // Scroll indicator.
        let shown = self.slots.len();
        if rows.len() > shown {
            let track = list_bottom - list_y;
            let thumb = (track * shown as f32 / rows.len() as f32).max(16.0 * scale);
            let offset = (track - thumb) * self.top as f32 / (rows.len() - shown).max(1) as f32;
            let bar = (5.0 * scale).max(3.0);
            canvas.fill_rect(
                (width - bar - 2.0 * scale) as i32,
                (list_y + offset.min(track - thumb)) as i32,
                bar as u32,
                thumb as u32,
                theme.muted,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::tests::BlockFont;

    fn row(title: &str, detail: Option<&str>) -> Row {
        Row { depth: 0, title: title.to_owned(), swatch: None, detail: detail.map(str::to_owned), fold: None }
    }

    fn drawn(rows: Vec<Row>, current: Option<usize>, size: (u32, u32)) -> Sidebar {
        let mut sidebar = Sidebar::new(Tab::Contents, rows, current);
        let mut pixels = vec![0u32; (size.0 * size.1) as usize];
        let mut canvas = Canvas::new(&mut pixels, size.0, size.1).unwrap();
        sidebar.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0, 320.0, false);
        sidebar
    }

    #[test]
    fn long_titles_take_two_lines_and_stay_apart() {
        // Seven pixels a character: about forty to a line here.
        let long = "Chapter four. Sceptical doubts concerning the operations of the understanding. Part";
        let lines = Sidebar::title_lines(&BlockFont, UI_FONT, 14.0, &format!("{long} one"), 288.0);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("Chapter four."));
        assert!(lines[1].contains('…') && lines[1].ends_with("Part one"), "{lines:?}");
        let text = Sidebar::text_lines(&BlockFont, UI_FONT, 14.0, &format!("{long} one"), 288.0);
        assert!(text.len() == 2 && text[1].ends_with('…') && text[1].matches('…').count() == 1, "{text:?}");
        let other = Sidebar::title_lines(&BlockFont, UI_FONT, 14.0, &format!("{long} two"), 288.0);
        assert_ne!(lines, other, "parts of one chapter can be told apart");
        let rows = vec![row("Short", Some("3")), row(&format!("{long} one"), Some("12")), row("Next", None)];
        let sidebar = drawn(rows, Some(1), (1000, 600));
        let heights: Vec<f32> = sidebar.slots.iter().map(|slot| slot.height).collect();
        assert_eq!(heights, [30.0, 48.0, 30.0]);
        // A click on the second line of a tall row is a click on it.
        assert_eq!(sidebar.hit(50.0, 52.0 + 30.0 + 40.0), Hit::Row(1));
        assert_eq!(sidebar.hit(50.0, 52.0 + 78.0 + 5.0), Hit::Row(2));
        assert_eq!((sidebar.hit(50.0, 400.0), sidebar.hit(900.0, 100.0)), (Hit::Background, Hit::Outside));
    }

    #[test]
    fn width_is_as_given_within_bounds_and_the_selection_stays_in_view() {
        let draw = |sidebar: &mut Sidebar, size: (u32, u32), width: f32, docked: bool| {
            let mut pixels = vec![0xffffffu32; (size.0 * size.1) as usize];
            sidebar.draw(
                &mut Canvas::new(&mut pixels, size.0, size.1).unwrap(),
                &BlockFont,
                &Theme::LIGHT,
                1.0,
                width,
                docked,
            );
            pixels
        };
        let mut sidebar = Sidebar::new(Tab::Contents, vec![row("a", None)], None);
        draw(&mut sidebar, (1000, 400), 420.0, false);
        assert_eq!(sidebar.width(), 420.0);
        draw(&mut sidebar, (1000, 400), 50.0, false);
        assert_eq!(sidebar.width(), 200.0, "never narrower than its least");
        draw(&mut sidebar, (300, 400), 420.0, false);
        assert_eq!(sidebar.width(), 270.0, "nine tenths of a narrow window");
        // Lying over the page it dims it; docked beside it, it does not.
        let over = draw(&mut sidebar, (1000, 400), 320.0, false);
        let beside = draw(&mut sidebar, (1000, 400), 320.0, true);
        assert_ne!(over[200 * 1000 + 900], 0xffffff);
        assert_eq!(beside[200 * 1000 + 900], 0xffffff);
        // Its edge and its pin can be pointed at.
        assert_eq!((sidebar.hit(321.0, 200.0), sidebar.hit(300.0, 20.0)), (Hit::Edge, Hit::Pin));
        assert_eq!(sidebar.hit(40.0, 20.0), Hit::Tab(Tab::Contents));
        // Thirty rows in a view that shows about eleven.
        let rows: Vec<Row> = (0..30).map(|n| row(&format!("Row {n}"), None)).collect();
        let mut sidebar = Sidebar::new(Tab::Contents, rows, None);
        sidebar.select(25);
        draw(&mut sidebar, (1000, 400), 320.0, false);
        let shown: Vec<usize> = sidebar.slots.iter().map(|slot| slot.row).collect();
        assert!(shown.contains(&25) && !shown.contains(&0), "{shown:?}");
        assert_eq!(sidebar.page_len(), shown.len());
        sidebar.select(2);
        draw(&mut sidebar, (1000, 400), 320.0, false);
        assert_eq!(sidebar.slots[0].row, 2);
        // The wheel scrolls the list and leaves the selection alone.
        sidebar.scroll_by(10);
        draw(&mut sidebar, (1000, 400), 320.0, false);
        assert_eq!((sidebar.slots[0].row, sidebar.selected()), (12, 2));
        // Rows put in the place of these are scrolled as these were.
        let mut next =
            Sidebar::new(Tab::Contents, (0..29).map(|n| row(&format!("Row {n}"), None)).collect(), None);
        next.keep_scroll(sidebar.scroll());
        draw(&mut next, (1000, 400), 320.0, false);
        assert_eq!(next.slots[0].row, 12);
    }

    #[test]
    fn a_search_has_a_tab_that_fits_beside_the_others() {
        // (In the narrowest panel the keys L and Tab lead to it.)
        for width in [DEFAULT_WIDTH, 420.0] {
            let mut sidebar = Sidebar::new(Tab::Contents, vec![row("a", None)], None);
            sidebar.set_searching(true);
            let mut pixels = vec![0u32; 1000 * 400];
            let mut canvas = Canvas::new(&mut pixels, 1000, 400).unwrap();
            sidebar.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0, width, false);
            let (from, to) = sidebar.tab_spans[3];
            assert_eq!(sidebar.hit((from + to) / 2.0, 20.0), Hit::Tab(Tab::Search), "{width}");
            sidebar.set_searching(false);
            assert_ne!(sidebar.hit((from + to) / 2.0, 20.0), Hit::Tab(Tab::Search));
        }
        let round = |searching| {
            std::iter::successors(Some(Tab::Contents), move |tab| Some(tab.next(searching))).take(5).last()
        };
        assert_eq!((round(true), round(false)), (Some(Tab::Contents), Some(Tab::Bookmarks)));
    }

    #[test]
    fn a_branch_has_an_arrow_that_is_pointed_at_apart_from_its_title() {
        let branch = |title: &str, depth, fold| Row { depth, fold, ..row(title, None) };
        let rows = vec![
            branch("Part one", 0, Some(true)),
            branch("Chapter", 1, None),
            branch("Part two", 0, Some(false)),
        ];
        let mut sidebar = drawn(rows, None, (1000, 600));
        // Rows of 30 pixels from 52 down; padding 16, then the arrows' room.
        assert_eq!(sidebar.hit(20.0, 60.0), Hit::Fold(0));
        assert_eq!(sidebar.hit(40.0, 60.0), Hit::Row(0));
        assert_eq!(sidebar.hit(20.0, 90.0), Hit::Row(1), "nothing to open there");
        assert_eq!(sidebar.hit(20.0, 120.0), Hit::Fold(2));
        assert!(sidebar.hover(20.0, 120.0), "the row of the arrow is the one pointed at");
        // The arrow is drawn: to the right when closed, down when open.
        let ink = |open: bool| {
            let mut pixels = vec![0xffffffu32; 400 * 100];
            let mut canvas = Canvas::new(&mut pixels, 400, 100).unwrap();
            let mut sidebar = Sidebar::new(Tab::Contents, vec![branch("Part", 0, Some(open))], None);
            sidebar.select(0);
            sidebar.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0, 320.0, true);
            let dark = |x: usize, y: usize| pixels[y * 400 + x] & 0xff < 0xb0;
            // How many columns, and how many rows, the arrow has ink in.
            let columns = (14..30).filter(|&x| (52..82).any(|y| dark(x, y))).count();
            let lines = (52..82).filter(|&y| (14..30).any(|x| dark(x, y))).count();
            (columns, lines)
        };
        let (closed, open) = (ink(false), ink(true));
        assert!(closed.0 > 0 && closed.0 < closed.1, "taller than wide: {closed:?}");
        assert!(open.1 > 0 && open.1 < open.0, "wider than tall: {open:?}");
    }
}
