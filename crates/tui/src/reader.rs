//! The reader in a terminal: what is on screen and what input does.
//!
//! [`Reader`] is the controller between three things it does not make
//! itself: the reading session (the book, the place in it, the marks),
//! the components that draw (pages, panel, status, help) and the events
//! of a terminal. It reads no bytes and writes none - events come in,
//! a [`Grid`] goes out - so all of it runs in tests without a terminal.

use cogitata_annotations::{AnnotationId, HighlightColor};
use cogitata_engine::{Activation, PageMode, Session, ViewSettings};
use cogitata_layout::Rect;
use cogitata_model::{Locator, Target, TocEntry};
use cogitata_render::Theme;

use crate::command::{command_for, Command};
use crate::grid::Grid;
use crate::help::draw_help;
use crate::input::{Event, Key, Mouse};
use crate::page::draw_pages;
use crate::palette::{Palette, THEMES};
use crate::panel::{wrap, Hit, Panel, Row, Tab};
use crate::status::{draw_prompt, draw_status, Progress};

/// What the reader keeps from one run to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    /// The colour scheme, by its place in [`THEMES`].
    pub theme: usize,
    pub pages: PageMode,
    /// Text across the whole terminal rather than in a column.
    pub wide: bool,
    /// The widest a column of text gets, in cells.
    pub column: u16,
}

impl Preferences {
    /// Lines of about this many letters are the easiest to read.
    pub const DEFAULT_COLUMN: u16 = 72;
    pub const MIN_COLUMN: u16 = 32;
    pub const MAX_COLUMN: u16 = 160;

    pub fn theme_name(&self) -> &'static str {
        THEMES[self.theme.min(THEMES.len() - 1)]
    }

    pub fn theme_index(name: &str) -> Option<usize> {
        THEMES.iter().position(|&theme| theme == name)
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self { theme: 0, pages: PageMode::Auto, wide: false, column: Self::DEFAULT_COLUMN }
    }
}

/// What handling an event came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing on screen changed.
    Nothing,
    Redraw,
    Quit,
}

/// What a line being typed is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asking {
    Search,
    /// A page of the book, or a share of it in percent.
    Place,
    Note(AnnotationId),
}

/// Where a row of the side panel leads.
#[derive(Debug, Clone)]
enum Aim {
    Place(Target),
    Mark(AnnotationId),
}

/// The width of the side panel, edge included.
const PANEL_WIDTH: usize = 38;
/// The panel stands beside the page if this many columns are left for
/// the page; otherwise it lies over it.
const BESIDE_PANEL: usize = 60;
/// From this many rows on there is room for a top margin and the
/// progress line.
const TALL: usize = 20;
/// Cells between the two pages of a spread (the session's own measure).
const GUTTER: f32 = 3.0;
/// Space left and right of the text.
const MARGIN: f32 = 2.0;
/// Two pages are shown of themselves once each can be this wide.
const AUTO_TWO_COLUMN: f32 = 46.0;
/// Lines the wheel scrolls.
const WHEEL_LINES: i32 = 3;
/// Lines of a note shown under the page, at most.
const NOTE_LINES: usize = 6;
/// Smaller than this, a terminal shows nothing useful.
const SMALLEST: (u16, u16) = (16, 4);

/// Where the parts of the screen are.
#[derive(Debug, Clone, Copy)]
struct Frame {
    columns: usize,
    rows: usize,
    /// The panel's width, and whether the page stands beside it.
    panel: Option<(usize, bool)>,
    /// The page's left edge and width.
    page_x: usize,
    page_width: usize,
    progress_row: Option<usize>,
    status_row: usize,
}

pub struct Reader {
    session: Session,
    preferences: Preferences,
    palette: Palette,
    size: (u16, u16),
    /// What the book goes by if it does not name itself.
    fallback_title: String,
    panel: Option<Panel>,
    /// Where each row of the panel leads.
    aims: Vec<Aim>,
    /// The help is shown, scrolled this far.
    help: Option<usize>,
    prompt: Option<(Asking, String)>,
    /// What is being searched for, while N and P step through it.
    search: Option<String>,
    /// A message on the status line until the next key.
    notice: Option<String>,
    /// The link the keyboard is on, counted among those in view.
    link: Option<usize>,
    /// The highlight in focus: H, M and Del act on it.
    marked: Option<AnnotationId>,
    /// The left button is down on the page, and whether it has moved.
    pressed: Option<bool>,
    /// Text waiting to be put on the clipboard.
    clipboard: Option<String>,
    repaint: bool,
}

impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reader")
            .field("session", &self.session)
            .field("preferences", &self.preferences)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Reader {
    /// A reader of `session` on a screen of `size` (columns, rows). The
    /// session's book is to be one made for cells ([`crate::Plain`]) and
    /// its fonts [`crate::CellMetrics`].
    pub fn new(session: Session, preferences: Preferences, size: (u16, u16)) -> Self {
        let mut reader = Self {
            session,
            palette: Palette::by_index(preferences.theme),
            preferences,
            size,
            fallback_title: String::new(),
            panel: None,
            aims: Vec::new(),
            help: None,
            prompt: None,
            search: None,
            notice: None,
            link: None,
            marked: None,
            pressed: None,
            clipboard: None,
            repaint: false,
        };
        reader.apply();
        reader
    }

    /// The settings a session is to be opened with for this reader; the
    /// reader sets the real ones itself once it knows the screen.
    pub fn initial_settings() -> ViewSettings {
        ViewSettings {
            font_px: 1.0,
            line_height: 1.0,
            margin_x: MARGIN,
            margin_top: 0.0,
            margin_bottom: 1.0,
            max_line_em: f32::from(Preferences::DEFAULT_COLUMN),
            pages: PageMode::One,
            theme: Theme::LIGHT,
        }
    }

    pub fn set_fallback_title(&mut self, title: String) {
        self.fallback_title = title;
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    /// Text the user asked to copy, once.
    pub fn take_clipboard(&mut self) -> Option<String> {
        self.clipboard.take()
    }

    /// Whether the whole screen is to be sent again, once.
    pub fn take_repaint(&mut self) -> bool {
        std::mem::take(&mut self.repaint)
    }

    /// The screen has this many columns and rows now. Returns whether
    /// that is news.
    pub fn resize(&mut self, columns: u16, rows: u16) -> bool {
        let changed = (columns, rows) != self.size;
        if changed {
            self.size = (columns, rows);
            self.apply();
        }
        changed
    }

    // ----- Geometry --------------------------------------------------------

    fn frame(&self) -> Frame {
        let (columns, rows) = (usize::from(self.size.0), usize::from(self.size.1));
        let panel = self.panel.as_ref().map(|_| {
            let width = PANEL_WIDTH.min(columns);
            (width, columns >= width + BESIDE_PANEL)
        });
        let page_x = match panel {
            Some((width, true)) => width,
            _ => 0,
        };
        Frame {
            columns,
            rows,
            panel,
            page_x,
            page_width: columns - page_x,
            progress_row: (rows >= TALL).then(|| rows - 2),
            status_row: rows.saturating_sub(1),
        }
    }

    /// Tell the session the size of its view and how to set the text in it.
    fn apply(&mut self) {
        let frame = self.frame();
        let width = frame.page_width as f32;
        let tall = frame.rows >= TALL;
        let column = f32::from(self.preferences.column);
        let two = match self.preferences.pages {
            PageMode::One => false,
            PageMode::Two => true,
            PageMode::Auto => width >= 2.0 * AUTO_TWO_COLUMN + GUTTER + 2.0 * MARGIN,
        };
        // Two pages fill the view between its margins: wider margins keep
        // each from growing past a column's width.
        let margin_x = if two {
            let margin =
                if self.preferences.wide { MARGIN } else { ((width - 2.0 * column - GUTTER) / 2.0).floor() };
            let margin = margin.max(MARGIN);
            // The two pages are equally wide, in whole cells: an odd cell
            // left over goes to the margins.
            let odd = (width - 2.0 * margin - GUTTER).rem_euclid(2.0) == 1.0;
            margin + if odd { 0.5 } else { 0.0 }
        } else if width < 40.0 {
            1.0
        } else {
            MARGIN
        };
        self.session.set_settings(ViewSettings {
            font_px: 1.0,
            line_height: 1.0,
            margin_x,
            margin_top: if tall { 1.0 } else { 0.0 },
            // The status line, and where there is room the progress line
            // and a blank row above it.
            margin_bottom: if tall { 3.0 } else { 1.0 },
            max_line_em: if self.preferences.wide { 10_000.0 } else { column },
            pages: if two { PageMode::Two } else { PageMode::One },
            theme: Theme::LIGHT,
        });
        self.session.resize(frame.page_width as u32, frame.rows as u32);
        self.link = None;
    }

    /// A cell of the screen as a point of the session's view.
    fn point(&self, x: u16, y: u16) -> (f32, f32) {
        (f32::from(x) - self.frame().page_x as f32 + 0.5, f32::from(y) + 0.5)
    }

    /// The links in view, one rectangle each, in the view's coordinates.
    pub(crate) fn links(&self) -> Vec<Rect> {
        let mut out = Vec::new();
        for (area, page) in self.session.pages_in_view() {
            let mut last = None;
            for link in &page.links {
                // A link broken over two lines is one link.
                if last != Some(link.link) {
                    out.push(Rect { x: area.x + link.rect.x, y: area.y + link.rect.y, ..link.rect });
                }
                last = Some(link.link);
            }
        }
        out
    }

    // ----- Input -----------------------------------------------------------

    pub fn handle(&mut self, event: Event) -> Outcome {
        let outcome = match event {
            Event::Resized(columns, rows) => {
                if self.resize(columns, rows) {
                    Outcome::Redraw
                } else {
                    Outcome::Nothing
                }
            }
            Event::Key { key, shift } => self.key(key, shift),
            Event::Mouse { kind, x, y } => self.mouse(kind, x, y),
        };
        if outcome == Outcome::Redraw {
            self.refresh_panel();
        }
        outcome
    }

    fn key(&mut self, key: Key, shift: bool) -> Outcome {
        if self.prompt.is_some() {
            return self.typed(key);
        }
        self.notice = None;
        let Some(command) = command_for(key, shift) else {
            return Outcome::Redraw;
        };
        if let Some(scroll) = self.help {
            let page = usize::from(self.size.1).saturating_sub(6).max(1);
            self.help = match command {
                Command::Quit => return Outcome::Quit,
                Command::LineDown => Some(scroll + 1),
                Command::LineUp => Some(scroll.saturating_sub(1)),
                Command::PageDown => Some(scroll + page),
                Command::PageUp => Some(scroll.saturating_sub(page)),
                Command::First => Some(0),
                Command::Last => Some(usize::MAX),
                _ => None,
            };
            return Outcome::Redraw;
        }
        if self.panel.is_some() && self.panel_command(command) {
            return Outcome::Redraw;
        }
        self.run(command)
    }

    /// A key while a line is being typed.
    fn typed(&mut self, key: Key) -> Outcome {
        let Some((asking, text)) = &mut self.prompt else {
            return Outcome::Nothing;
        };
        match key {
            Key::Char(ch) => text.push(ch),
            Key::Backspace => {
                text.pop();
            }
            Key::Esc | Key::Ctrl('c') => self.prompt = None,
            Key::Enter => {
                let (asking, text) = (*asking, std::mem::take(text));
                self.prompt = None;
                self.answer(asking, text.trim());
            }
            _ => return Outcome::Nothing,
        }
        Outcome::Redraw
    }

    fn answer(&mut self, asking: Asking, text: &str) {
        match asking {
            Asking::Search if text.is_empty() => self.search = None,
            Asking::Search => {
                self.search = Some(text.to_owned());
                self.find(true);
            }
            Asking::Place if text.is_empty() => {}
            Asking::Place => {
                let share = text.strip_suffix('%').map(|share| share.trim().replace(',', ".").parse::<f32>());
                let found = match share {
                    Some(Ok(percent)) if (0.0..=100.0).contains(&percent) => {
                        self.session.go_to_fraction(percent / 100.0)
                    }
                    Some(_) => false,
                    None => text
                        .parse::<usize>()
                        .is_ok_and(|number| number > 0 && self.session.go_to_book_page(number - 1)),
                };
                if found {
                    self.moved();
                } else {
                    let count = self.session.book_pages().count;
                    self.notice =
                        Some(format!("There are pages 1 to {count}; 40% goes so far into the book."));
                }
            }
            Asking::Note(id) => {
                let saved = self.session.set_note(id, text);
                self.report(saved.map(|_| ()));
            }
        }
    }

    /// Carry out a command given while reading.
    fn run(&mut self, command: Command) -> Outcome {
        use Command::*;
        match command {
            LineDown => self.turn(|session| session.scroll_lines(1)),
            LineUp => self.turn(|session| session.scroll_lines(-1)),
            PageDown => self.turn(Session::next_page),
            PageUp => self.turn(Session::prev_page),
            First => self.turn(|session| session.go_to_fraction(0.0)),
            Last => self.turn(|session| session.go_to_fraction(1.0)),
            NextChapter if self.search.is_some() => self.find(true),
            PrevChapter if self.search.is_some() => self.find(false),
            NextChapter => self.turn(Session::next_chapter),
            PrevChapter => self.turn(Session::prev_chapter),
            Back => {
                if self.session.back() {
                    self.moved();
                } else {
                    self.notice = Some("Nowhere to go back to.".into());
                }
            }
            Next => self.step_link(1),
            Previous => self.step_link(-1),
            Contents => self.toggle_panel(Tab::Contents),
            Bookmarks => self.toggle_panel(Tab::Bookmarks),
            Highlights => self.toggle_panel(Tab::Highlights),
            Bookmark => match self.session.toggle_bookmark() {
                Ok(true) => self.notice = Some("Bookmarked. Shift+B lists the bookmarks.".into()),
                Ok(false) => self.notice = Some("Bookmark removed.".into()),
                Err(error) => self.report(Err(error)),
            },
            Highlight => self.highlight(),
            Note => self.note(),
            Delete => {
                if let Some(id) = self.marked.take() {
                    let removed = self.session.remove_annotation(id);
                    self.report(removed.map(|_| ()));
                    self.notice.get_or_insert_with(|| "Highlight removed.".into());
                }
            }
            Confirm => self.confirm(),
            Cancel => self.cancel(),
            Wider | Narrower | WidthReset => {
                let column = match command {
                    Wider => self.preferences.column.saturating_add(4),
                    Narrower => self.preferences.column.saturating_sub(4),
                    _ => Preferences::DEFAULT_COLUMN,
                };
                self.preferences.column = column.clamp(Preferences::MIN_COLUMN, Preferences::MAX_COLUMN);
                self.preferences.wide = false;
                self.apply();
                self.notice = Some(format!("Column: {} letters at most.", self.preferences.column));
            }
            FullWidth => {
                self.preferences.wide = !self.preferences.wide;
                self.apply();
                let how = if self.preferences.wide { "across the whole terminal" } else { "in a column" };
                self.notice = Some(format!("Text {how}."));
            }
            NextTheme => {
                self.preferences.theme = (self.preferences.theme + 1) % THEMES.len();
                self.palette = Palette::by_index(self.preferences.theme);
                self.notice = Some(format!("Colours: {}.", self.preferences.theme_name()));
            }
            PageMode => {
                self.preferences.pages = self.preferences.pages.next();
                self.apply();
                let how = match self.preferences.pages {
                    cogitata_engine::PageMode::Auto => "two where they fit",
                    cogitata_engine::PageMode::One => "one",
                    cogitata_engine::PageMode::Two => "two",
                };
                self.notice = Some(format!("Pages: {how}."));
            }
            Search => self.prompt = Some((Asking::Search, String::new())),
            GoTo => self.prompt = Some((Asking::Place, String::new())),
            Copy => match self.session.selected_text() {
                Some(text) => {
                    self.clipboard = Some(text);
                    self.notice = Some("Copied.".into());
                }
                None => return Outcome::Quit,
            },
            Help => self.help = Some(0),
            Redraw => self.repaint = true,
            Quit => return Outcome::Quit,
        }
        Outcome::Redraw
    }

    /// Move through the book; at either end, say so.
    fn turn(&mut self, go: impl FnOnce(&mut Session) -> bool) {
        if go(&mut self.session) {
            self.moved();
        } else {
            self.notice = Some("That is as far as the book goes.".into());
        }
    }

    /// Another page is in view: what was in focus on the old one is not.
    fn moved(&mut self) {
        self.link = None;
        self.marked = None;
    }

    fn find(&mut self, forward: bool) {
        let Some(query) = self.search.clone() else { return };
        if self.session.find(&query, forward) {
            self.moved();
        } else {
            self.notice = Some(format!("Not found: {query}"));
            self.search = None;
        }
    }

    fn step_link(&mut self, step: isize) {
        let count = self.links().len() as isize;
        if count == 0 {
            self.notice = Some("No links on this page.".into());
            return;
        }
        let next = match self.link {
            Some(link) => (link as isize + step).rem_euclid(count),
            None if step > 0 => 0,
            None => count - 1,
        };
        self.link = Some(next as usize);
        self.notice = Some("Enter follows the link; Backspace comes back.".into());
    }

    fn confirm(&mut self) {
        let focused = self.link.and_then(|link| self.links().get(link).copied());
        if let Some(rect) = focused {
            self.activate(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        } else if self.search.is_some() {
            self.find(true);
        }
    }

    /// Follow whatever link is at a point of the view. Returns whether
    /// there was one.
    fn activate(&mut self, x: f32, y: f32) -> bool {
        match self.session.activate(x, y) {
            Activation::Navigated => self.moved(),
            // The reader opens nothing outside the book: it shows where
            // the link leads, and the address can be copied from there.
            Activation::External(url) => self.notice = Some(url),
            Activation::Nothing => return false,
        }
        true
    }

    /// Esc: close or drop the uppermost thing there is.
    fn cancel(&mut self) {
        if self.link.take().is_some() {
        } else if self.session.selection().is_some() {
            self.session.clear_selection();
        } else if self.marked.take().is_some() {
        } else {
            self.search = None;
        }
    }

    fn highlight(&mut self) {
        if let Some(id) = self.marked {
            let Some(color) = self.session.annotations().get(id).map(|annotation| annotation.color.next())
            else {
                return;
            };
            let recoloured = self.session.set_highlight_color(id, color);
            self.report(recoloured.map(|_| ()));
            return;
        }
        match self.session.highlight_selection(HighlightColor::default()) {
            Ok(Some(id)) => {
                self.marked = Some(id);
                self.notice = Some("Highlighted. H: another colour · M: note · Del: remove".into());
            }
            Ok(None) => {
                self.notice = Some("Select text first: drag over it, or find it with /.".into());
            }
            Err(error) => self.report(Err(error)),
        }
    }

    fn note(&mut self) {
        if self.marked.is_none() {
            self.highlight();
        }
        if let Some(id) = self.marked {
            let written = self.session.annotations().get(id).map(|a| a.note.clone()).unwrap_or_default();
            self.notice = None;
            self.prompt = Some((Asking::Note(id), written));
        }
    }

    /// Say what went wrong with saving, if anything did.
    fn report(&mut self, result: std::io::Result<()>) {
        if let Err(error) = result {
            self.notice = Some(format!("Could not save: {error}"));
        }
    }

    // ----- The side panel --------------------------------------------------

    fn toggle_panel(&mut self, tab: Tab) {
        if self.panel.as_ref().is_some_and(|panel| panel.tab() == tab) {
            self.panel = None;
        } else {
            self.open_panel(tab);
        }
        self.apply();
    }

    fn open_panel(&mut self, tab: Tab) {
        let (rows, aims) = self.rows(tab);
        let selected = match tab {
            Tab::Contents => self.session.current_toc_index().unwrap_or(0),
            _ => 0,
        };
        self.panel = Some(Panel::new(tab, rows, selected));
        self.aims = aims;
    }

    /// The rows of a tab and where each leads.
    fn rows(&self, tab: Tab) -> (Vec<Row>, Vec<Aim>) {
        let page = |page: usize| (page + 1).to_string();
        let mut rows = Vec::new();
        let mut aims = Vec::new();
        if tab == Tab::Contents {
            let current = self.session.current_toc_index();
            TocEntry::walk(self.session.toc(), &mut |depth, entry| {
                rows.push(Row {
                    text: entry.title.clone(),
                    detail: page(self.session.book_page_of_entry(aims.len(), &entry.target)),
                    depth,
                    current: current == Some(aims.len()),
                    keep_end: true,
                });
                aims.push(Aim::Place(entry.target.clone()));
            });
            return (rows, aims);
        }
        let bookmarks = tab == Tab::Bookmarks;
        for annotation in self.session.annotations().iter().filter(|a| a.is_bookmark() == bookmarks) {
            let text = if annotation.has_note() {
                format!("{} — “{}”", annotation.note.trim(), annotation.quote)
            } else {
                annotation.quote.clone()
            };
            let place = Locator { chapter: annotation.chapter, position: annotation.start };
            let detail = page(self.session.book_page_of(&place));
            rows.push(Row { text, detail, depth: 0, current: false, keep_end: false });
            aims.push(Aim::Mark(annotation.id));
        }
        (rows, aims)
    }

    /// Bring the panel's rows up to date with the book and the marks.
    fn refresh_panel(&mut self) {
        let Some(tab) = self.panel.as_ref().map(Panel::tab) else { return };
        let (rows, aims) = self.rows(tab);
        if let Some(panel) = &mut self.panel {
            panel.set_rows(rows);
        }
        self.aims = aims;
    }

    /// A command while the panel is open. Returns whether the panel took it.
    fn panel_command(&mut self, command: Command) -> bool {
        let Some(panel) = &mut self.panel else { return false };
        let page = usize::from(self.size.1).saturating_sub(3).max(1) as isize;
        let tab = panel.tab();
        match command {
            Command::LineDown => panel.move_by(1),
            Command::LineUp => panel.move_by(-1),
            Command::PageDown => panel.move_by(page),
            Command::PageUp => panel.move_by(-page),
            Command::First => panel.move_to_end(false),
            Command::Last => panel.move_to_end(true),
            Command::Next => self.open_panel(tab.stepped(1)),
            Command::Previous => self.open_panel(tab.stepped(-1)),
            Command::Confirm => {
                if let Some(row) = panel.selected() {
                    self.go_to_row(row);
                }
            }
            Command::Delete => {
                if let Some(Aim::Mark(id)) = panel.selected().and_then(|row| self.aims.get(row).cloned()) {
                    let removed = self.session.remove_annotation(id);
                    self.report(removed.map(|_| ()));
                    self.marked = None;
                }
            }
            Command::Cancel => {
                self.panel = None;
                self.apply();
            }
            _ => return false,
        }
        true
    }

    fn go_to_row(&mut self, row: usize) {
        let went = match self.aims.get(row).cloned() {
            Some(Aim::Place(target)) => self.session.go_to(&target),
            Some(Aim::Mark(id)) => {
                let went = self.session.go_to_annotation(id);
                let highlight = self.session.annotations().get(id).is_some_and(|a| !a.is_bookmark());
                self.moved();
                self.marked = (went && highlight).then_some(id);
                went
            }
            None => false,
        };
        if !went {
            return;
        }
        if matches!(self.aims.get(row), Some(Aim::Place(_))) {
            self.moved();
        }
        // A panel lying over the page has done its work; one standing
        // beside the page stays.
        if !matches!(self.frame().panel, Some((_, true))) {
            self.panel = None;
            self.apply();
        }
    }

    // ----- The mouse -------------------------------------------------------

    fn mouse(&mut self, kind: Mouse, x: u16, y: u16) -> Outcome {
        if self.prompt.is_some() {
            return Outcome::Nothing;
        }
        let frame = self.frame();
        let (column, line) = (usize::from(x), usize::from(y));
        if let Some(scroll) = self.help {
            self.help = match kind {
                Mouse::WheelDown => Some(scroll + WHEEL_LINES as usize),
                Mouse::WheelUp => Some(scroll.saturating_sub(WHEEL_LINES as usize)),
                Mouse::Press => None,
                _ => return Outcome::Nothing,
            };
            return Outcome::Redraw;
        }
        if let Some((width, beside)) = frame.panel {
            if column < width {
                return self.panel_mouse(kind, column, line);
            }
            if !beside {
                // A click beside a panel that lies over the page closes it.
                if kind == Mouse::Press {
                    self.panel = None;
                    self.apply();
                    return Outcome::Redraw;
                }
                return Outcome::Nothing;
            }
        }
        let (px, py) = self.point(x, y);
        match kind {
            // (The text moves a line per notch; lists move faster.)
            Mouse::WheelDown => self.turn(|session| session.scroll_lines(1)),
            Mouse::WheelUp => self.turn(|session| session.scroll_lines(-1)),
            Mouse::Press if Some(line) == frame.progress_row => {
                let fraction = Progress::fraction_at(column.saturating_sub(frame.page_x), frame.page_width);
                self.turn(|session| session.go_to_fraction(fraction));
            }
            Mouse::Press if line >= frame.status_row => return Outcome::Nothing,
            Mouse::Press => {
                self.notice = None;
                self.pressed = Some(false);
                self.session.begin_selection(px, py);
            }
            Mouse::Drag => {
                let Some(moved) = &mut self.pressed else { return Outcome::Nothing };
                *moved = true;
                if !self.session.extend_selection(px, py) {
                    return Outcome::Nothing;
                }
            }
            Mouse::Release => match self.pressed.take() {
                Some(true) if self.session.selection().is_some() => {
                    self.marked = None;
                    self.notice = Some("H: highlight · M: note · Ctrl+C: copy · Esc: clear".into());
                }
                Some(_) => {
                    self.session.clear_selection();
                    self.click(px, py, column.saturating_sub(frame.page_x), frame.page_width);
                }
                None => return Outcome::Nothing,
            },
        }
        Outcome::Redraw
    }

    /// A click on the page: a link, a highlight, or a page turn at
    /// either side.
    fn click(&mut self, px: f32, py: f32, column: usize, width: usize) {
        if self.activate(px, py) {
            return;
        }
        if let Some(id) = self.session.annotation_at(px, py).map(|annotation| annotation.id) {
            self.marked = Some(id);
            self.notice = Some("H: another colour · M: note · Del: remove".into());
        } else if self.marked.take().is_some() {
        } else if column < width / 3 {
            self.turn(Session::prev_page);
        } else if column >= width - width / 3 {
            self.turn(Session::next_page);
        }
    }

    fn panel_mouse(&mut self, kind: Mouse, column: usize, line: usize) -> Outcome {
        let rows = self.frame().status_row;
        let Some(panel) = &mut self.panel else { return Outcome::Nothing };
        match kind {
            Mouse::WheelDown => panel.scroll_by(WHEEL_LINES as isize, rows),
            Mouse::WheelUp => panel.scroll_by(-(WHEEL_LINES as isize), rows),
            Mouse::Press => match panel.hit(column, line) {
                Hit::Tab(tab) => self.open_panel(tab),
                Hit::Row(row) => {
                    panel.select(row);
                    self.go_to_row(row);
                }
                Hit::Nothing => return Outcome::Nothing,
            },
            _ => return Outcome::Nothing,
        }
        Outcome::Redraw
    }

    // ----- Painting --------------------------------------------------------

    /// Draw everything into a grid of the screen's size.
    pub fn paint(&mut self, grid: &mut Grid) {
        grid.clear(self.palette.text);
        if self.size.0 < SMALLEST.0 || self.size.1 < SMALLEST.1 {
            grid.put(0, 0, "Too small", self.palette.text);
            return;
        }
        let frame = self.frame();
        let palette = self.palette;

        let focus = self.link.and_then(|link| self.links().get(link).copied());
        draw_pages(grid, &self.session, frame.page_x as i32, &palette, focus);
        self.paint_note(grid, &frame);

        if let Some(y) = frame.progress_row {
            grid.fill(0, y as i32, frame.columns, 1, ' ', palette.text);
            // Under the page: beside a panel that stands next to it.
            self.progress().draw(grid, frame.page_x as i32, y as i32, frame.page_width, &palette);
        }
        let y = frame.status_row as i32;
        match &self.prompt {
            Some((asking, text)) => {
                let label = match asking {
                    Asking::Search => "Search: ",
                    Asking::Place => "Go to page: ",
                    Asking::Note(_) => "Note: ",
                };
                draw_prompt(grid, y, label, text, &palette);
            }
            None => draw_status(grid, y, &self.status_left(), &self.status_right(), &palette),
        }

        if let (Some(panel), Some((width, _))) = (&mut self.panel, frame.panel) {
            // The panel stops above the status line.
            panel.draw(grid, 0, width, frame.status_row, &palette);
        }
        if let Some(scroll) = self.help {
            let furthest = draw_help(grid, scroll, &palette);
            self.help = Some(scroll.min(furthest));
        }
    }

    /// The note of the highlight in focus, in a box under the page.
    fn paint_note(&self, grid: &mut Grid, frame: &Frame) {
        let note = self.marked.and_then(|id| self.session.annotations().get(id)).filter(|a| a.has_note());
        let Some(annotation) = note else { return };
        let width = frame.page_width.saturating_sub(2);
        let mut lines = wrap(annotation.note.trim(), width.saturating_sub(2));
        if lines.len() > NOTE_LINES {
            lines.truncate(NOTE_LINES);
            lines.push("…".into());
        }
        let bottom = frame.progress_row.unwrap_or(frame.status_row);
        let Some(top) = bottom.checked_sub(lines.len() + 1) else { return };
        let (x, palette) = (frame.page_x as i32 + 1, &self.palette);
        grid.fill(x, top as i32, width, lines.len() + 1, ' ', palette.panel);
        grid.fill(x, top as i32, width, 1, '─', palette.muted.over(palette.panel));
        grid.put(x + 1, top as i32, " Note ", palette.panel.bold());
        for (line, text) in lines.iter().enumerate() {
            grid.put(x + 1, (top + 1 + line) as i32, text, palette.panel);
        }
    }

    fn progress(&self) -> Progress {
        let marks = self.session.toc().iter().map(|e| self.session.chapter_fraction(e.target.chapter));
        Progress { fraction: self.session.page_info().progress, marks: marks.collect() }
    }

    /// What the status line says at the left: a message, the search in
    /// hand, or where the reader is.
    fn status_left(&self) -> String {
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        if let Some(query) = &self.search {
            return format!("/{query}   N: next · P: previous · H: highlight · Esc: end");
        }
        let mut title = None;
        let (current, mut index) = (self.session.current_toc_index(), 0);
        TocEntry::walk(self.session.toc(), &mut |_, entry| {
            if current == Some(index) {
                title = Some(entry.title.clone());
            }
            index += 1;
        });
        let book = &self.session.metadata().title;
        title.unwrap_or_else(|| if book.is_empty() { self.fallback_title.clone() } else { book.clone() })
    }

    fn status_right(&self) -> String {
        let bookmark = if self.session.bookmark_in_view().is_some() { "◆ " } else { "" };
        let pages = self.session.book_pages();
        // Estimates, until all the pages are counted.
        let about = if pages.exact { "" } else { "~" };
        if pages.first == pages.last {
            format!("{bookmark}{about}{} / {}", pages.first + 1, pages.count)
        } else {
            format!("{bookmark}{about}{}-{} / {}", pages.first + 1, pages.last + 1, pages.count)
        }
    }

    /// Count the pages of one more chapter, in a quiet moment. `true`
    /// if there was one to count.
    pub fn count_pages(&mut self) -> bool {
        let counted = self.session.count_pages();
        if counted && self.session.pages_counted() {
            self.refresh_panel();
        }
        counted
    }

    /// Whether the pages of the book are still being counted.
    pub fn counting(&self) -> bool {
        !self.session.pages_counted()
    }

    /// The place of a rectangle of the view on screen, for tests:
    /// (column, row).
    #[cfg(test)]
    pub(crate) fn cell_of(&self, rect: Rect) -> (i32, i32) {
        (crate::page::column(self.frame().page_x as f32 + rect.x), crate::page::row(rect.y))
    }
}
