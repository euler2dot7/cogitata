//! The application's behaviour, independent of the window system.
//!
//! [`Reader`] combines a reading [`Session`] with the interface state
//! (sidebar, top bar, note editor, status line, preferences). It consumes
//! [`Command`]s, pointer events and typed text, and paints into a
//! [`Canvas`]; it never talks to the window system, so it also drives the
//! headless `--render` mode and can be tested without a display.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use cogitata_annotations::{place_of_export, AnnotationId, Exporter, HighlightColor};
use cogitata_engine::{Activation, BookPages, Outline, PageMode, Session, Stretch, ViewSettings};
use cogitata_fonts::FontBackend;
use cogitata_locale::{decimal, keys, say, trouble};
use cogitata_model::{Chapter, LinkId, Locator, PageAim, Position, Target, TocEntry};
use cogitata_render::{draw_text, Canvas, Color, Theme};

use crate::appearance::{Appearance, LookHit, Setting};
use crate::chrome::{draw_help, draw_sheet, draw_status, Sheet};
use crate::chrome::{surface, UI_FONT};
use crate::clipboard::{self, Clipboard, SystemClipboard};
use crate::command::{Command, HELP};
use crate::icons::{fill_shape, in_ribbon, in_rounded_rect};
use crate::library::{Library, Nowhere};
use crate::look::{Margins, Spacing, Typeface};
use crate::menu::{Menu, MenuHit, MenuItem};
use crate::notes::{NoteBox, NotePage, NoteText};
use crate::opener::Opener;
use crate::paged::Paged;
use crate::pageview::{Arrangement, PageView, Trimming, Zoom};
use crate::progress::{Mark, ProgressLine};
use crate::results::{Place, Results};
use crate::sidebar::{self, Hit, Row, Sidebar, Tab};
use crate::topbar::TopBar;
use crate::topbar::{BarButton, BarState};
use crate::turner::PageTurner;

pub const THEMES: [(&str, Theme); 3] =
    [("light", Theme::LIGHT), ("sepia", Theme::SEPIA), ("dark", Theme::DARK)];
pub const DEFAULT_FONT_PX: f32 = 19.0;
const FONT_STEP: f32 = 1.1;
/// The pages of a book of text are counted once its layout has been the
/// same for this long: not at every step of a window being resized.
const COUNT_DELAY: Duration = Duration::from_millis(250);
/// One step of zooming fixed pages.
const ZOOM_STEP: f32 = 1.2;
/// How long the page number stays in the corner after a page turn.
const INDICATOR_TIME: Duration = Duration::from_millis(1600);
/// Two clicks this close in time and place are a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Pointer travel, in pixels, before a press becomes a drag (selection)
/// rather than a click.
const DRAG_THRESHOLD: f32 = 4.0;
/// A selection dragged to within this many (logical) pixels of the top
/// or bottom edge of the view, or beyond it, moves the text along.
const EDGE_ZONE: f32 = 28.0;
/// How long the pointer rests on a reference before its note comes up.
const NOTE_DELAY: Duration = Duration::from_millis(250);
/// How long the pointer rests at the edge before the text starts to
/// move, and how often it then moves: a line of text (sooner, the
/// further out the pointer is), a little of a fixed page, or - where
/// the view goes by whole pages - a page.
const EDGE_DELAY: Duration = Duration::from_millis(180);
const EDGE_LINE: Duration = Duration::from_millis(110);
const EDGE_FRAME: Duration = Duration::from_millis(16);
const EDGE_PAGE: Duration = Duration::from_millis(800);
/// The wheel turns at most one page in this time, however fast it spins.
const WHEEL_PAGE_INTERVAL: Duration = Duration::from_millis(250);
/// Wheel movement after a pause this long belongs to a new gesture.
const WHEEL_GESTURE_GAP: Duration = Duration::from_millis(300);
/// Lines of text one wheel notch scrolls.
const WHEEL_LINES: f32 = 3.0;
/// The text of a book, and of a note, moves a line per notch: the eye
/// keeps its place in what it is reading.
const WHEEL_TEXT_LINES: f32 = 1.0;
/// How often a list of places that is being made is drawn again.
const LIST_INTERVAL: Duration = Duration::from_millis(100);
/// Rows a list moves for one wheel event at most.
const WHEEL_MAX_ROWS: f32 = 8.0;

/// Wheel movement that has not yet amounted to a step.
#[derive(Debug, Default)]
struct Wheel {
    /// Notches collected, positive towards the end of the book.
    pending: f32,
    last_event: Option<Instant>,
    last_turn: Option<Instant>,
}

/// A selection being dragged past an edge of the view: the text moves
/// along under the pointer for as long as it is held there.
#[derive(Debug, Clone, Copy)]
struct EdgeScroll {
    /// Towards the end of the book (the pointer is at the bottom).
    forward: bool,
    /// How far out the pointer is: 0 at the inner side of the zone, 1 at
    /// the edge of the view, more beyond it.
    depth: f32,
    /// When the text moves next.
    due: Instant,
}

/// What the window should do after an input was handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    Redraw,
    ToggleFullscreen,
    /// Another book is to be opened in place of this one: the one
    /// [`Reader::take_wanted`] names.
    Open,
    Quit,
}

/// User preferences, in logical (scale-independent) pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preferences {
    pub font_px: f32,
    pub theme: usize,
    /// One page, two side by side, or whichever suits the window.
    pub pages: PageMode,
    /// How large fixed pages (a PDF's) are shown.
    pub zoom: Zoom,
    /// Fixed pages are shown without their empty margins.
    pub trim: bool,
    /// Pairs of fixed pages start after a cover that stands alone.
    pub cover: bool,
    /// Text runs across the whole window instead of a column of
    /// comfortable width.
    pub wide: bool,
    /// The typeface of text, the height of its lines, its margins.
    pub typeface: Typeface,
    pub spacing: Spacing,
    pub margins: Margins,
    /// The side panel: how wide it is (logical pixels), and whether
    /// it is kept open beside the page rather than laid over it.
    pub sidebar_width: f32,
    pub sidebar_pinned: bool,
}

impl Preferences {
    /// The sizes text can have, in logical pixels.
    pub const FONT_SIZES: RangeInclusive<f32> = 8.0..=72.0;

    /// The size nearest to `px` that text can have: a size may come from
    /// a file that anything can be written in.
    pub fn font_size(px: f32) -> f32 {
        px.clamp(*Self::FONT_SIZES.start(), *Self::FONT_SIZES.end())
    }

    pub fn theme_name(&self) -> &'static str {
        THEMES[self.theme % THEMES.len()].0
    }

    pub fn theme_index(name: &str) -> Option<usize> {
        THEMES.iter().position(|(known, _)| *known == name)
    }

    /// View settings in physical pixels for a display scale factor.
    fn view(&self, scale: f32) -> ViewSettings {
        let base = ViewSettings::default();
        ViewSettings {
            font_px: self.font_px * scale,
            line_height: self.spacing.factor(),
            margin_x: self.margins.width() * scale,
            margin_top: base.margin_top * scale,
            margin_bottom: base.margin_bottom * scale,
            theme: THEMES[self.theme % THEMES.len()].1,
            pages: self.pages,
            max_line_em: if self.wide { 10_000.0 } else { base.max_line_em },
        }
    }
}

/// Where a sidebar row leads.
enum Entry {
    Section(Target),
    Annotation(AnnotationId),
    /// One of the places found, by its number in the list of them.
    Found(usize),
}

/// The open sidebar together with what its rows stand for.
struct Drawer {
    sidebar: Sidebar,
    entries: Vec<Entry>,
    /// For the contents: which entry of the book's table each row is
    /// (rows under a closed branch are not there).
    nodes: Vec<usize>,
}

/// What a line being typed at the bottom is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    /// A page number to go to.
    Page,
    /// Words to look for.
    Search,
}

/// A note being typed.
struct NoteEditor {
    id: AnnotationId,
    text: String,
}

pub struct Reader {
    /// Quiet-moment work changed the screen: it is to be painted again.
    repaint: bool,
    session: Session,
    fonts: Rc<dyn FontBackend>,
    preferences: Preferences,
    scale: f32,
    drawer: Option<Drawer>,
    /// The tab the sidebar opens on: the one last used.
    last_tab: Tab,
    /// Which branches of the contents are open.
    outline: Outline,
    bar: TopBar,
    editor: Option<NoteEditor>,
    /// The help screen, when open: the first row shown.
    help: Option<usize>,
    /// The screen a book is opened from, when open.
    opener: Option<Opener>,
    /// Where books are found for that screen.
    library: Box<dyn Library>,
    /// Where the notes of the book are written out to, if anywhere.
    exporter: Option<Box<dyn Exporter>>,
    /// The file of the book being read, if it is known.
    file: Option<PathBuf>,
    /// The book to be opened in place of this one.
    wanted: Option<PathBuf>,
    /// The highlight whose note card is shown.
    focused: Option<AnnotationId>,
    /// Colour given to new highlights: the last one the user chose.
    color: HighlightColor,
    /// Where the pointer went down, while the button is held.
    press: Option<(f32, f32)>,
    dragging: bool,
    wheel: Wheel,
    /// A one-off message shown in the status line until the next input.
    notice: Option<String>,
    /// For a book of fixed pages: the view of them, which then takes
    /// the place of the laid-out text.
    pages: Option<Paged>,
    /// A page number or search words being typed, while asked for.
    entry: Option<(EntryKind, String)>,
    /// The drag in progress selects text (rather than moving the page).
    selecting: bool,
    /// Where copied text goes.
    clipboard: Box<dyn Clipboard>,
    /// Where the pointer is while a selection is dragged, in the page's
    /// own coordinates, and whether that is past an edge of the view.
    drag_at: (f32, f32),
    edge: Option<EdgeScroll>,
    /// The last click, for telling a double click.
    last_click: Option<(Instant, f32, f32)>,
    /// The pages last seen in view, and until when their number is
    /// shown in the corner.
    indicator: (Option<(usize, usize)>, Option<Instant>),
    /// The words of a search through a book of text, while it goes on.
    text_search: Option<String>,
    /// What the status line says for as long as a search is in hand.
    search_status: Option<String>,
    /// The list of all the places where those words stand, once it was
    /// asked for, and when it was last shown.
    results: Option<Results>,
    listed: Instant,
    /// The menu, while it is open.
    menu: Option<Menu>,
    /// The panel of how the book looks, while it is open.
    look: Option<Appearance>,
    /// When to go on counting the pages of a book of text.
    count_due: Instant,
    /// Where on the page the menu of the right button came up: what
    /// its choices are about.
    aimed: Option<(f32, f32)>,
    /// The side panel when it stands beside the page (pinned): the
    /// page then has the rest of the window. `drawer` is the same
    /// panel when it lies over the page.
    docked: Option<Drawer>,
    /// The contents entry the docked panel marks as "you are here".
    docked_at: Option<usize>,
    /// The whole window's size in pixels (the session and the page view
    /// know only the part the page has).
    window: (u32, u32),
    /// The panel's edge is being dragged.
    resizing: bool,
    /// The button went down on the docked panel.
    press_in_dock: bool,
    /// Where the pointer last was.
    pointer: (f32, f32),
    /// A buffer the page is drawn into when it does not start at the
    /// window's left edge.
    scratch: Vec<u32>,
    /// What to call the book if it does not say itself: its file's name.
    fallback_title: String,
    progress: ProgressLine,
    /// The bands at the side edges that turn the page.
    turner: PageTurner,
    /// The note of the reference the pointer is on, in a box beside it.
    note_box: Option<NoteBox>,
    /// The reference the pointer has come to rest on, and when its note
    /// is due: not at once, so that a pointer only passing over the
    /// text brings nothing up.
    note_due: Option<(LinkId, Instant)>,
    /// The button went down on a note (in its box, or on its page):
    /// the drag selects text of the note, not of the page.
    note_press: bool,
    /// The note of a reference that was clicked, in place of the page.
    note_page: Option<NotePage>,
    /// The session's position the page view was last brought in line
    /// with (either may move; the other then follows).
    synced: Locator,
}

impl Reader {
    /// `session` must have been opened with `preferences.view(scale)`;
    /// use [`Reader::view_settings`] to obtain them.
    #[cfg(test)]
    pub fn new(session: Session, fonts: Rc<dyn FontBackend>, preferences: Preferences, scale: f32) -> Self {
        Self::trimmed(session, fonts, preferences, scale, None)
    }

    /// The same, for a book whose pages are known to be trimmed so.
    pub fn trimmed(
        session: Session,
        fonts: Rc<dyn FontBackend>,
        preferences: Preferences,
        scale: f32,
        known: Option<Trimming>,
    ) -> Self {
        let synced = session.locator();
        let pages = session.book().pages().map(|source| {
            let arrangement = Arrangement {
                zoom: preferences.zoom,
                mode: preferences.pages,
                trim: false,
                cover: preferences.cover,
            };
            let mut view = PageView::new(source, arrangement, session.size(), scale);
            view.go_to_page(source.page_at(&synced));
            match known {
                _ if !preferences.trim => {}
                Some(known) => view.trim_as_before(known, source),
                None => drop(view.set_trim(true, source)),
            }
            Paged::new(view)
        });
        let progress = ProgressLine::new(chapter_marks(&session));
        Self {
            outline: Outline::new(session.toc()),
            repaint: false,
            text_search: None,
            search_status: None,
            results: None,
            listed: Instant::now(),
            menu: None,
            look: None,
            count_due: Instant::now() + COUNT_DELAY,
            aimed: None,
            docked: None,
            docked_at: None,
            window: session.size(),
            resizing: false,
            press_in_dock: false,
            pointer: (-1.0, -1.0),
            scratch: Vec::new(),
            fallback_title: String::new(),
            progress,
            turner: PageTurner::default(),
            note_box: None,
            note_due: None,
            note_press: false,
            note_page: None,
            pages,
            entry: None,
            selecting: false,
            clipboard: Box::new(SystemClipboard),
            drag_at: (0.0, 0.0),
            edge: None,
            last_click: None,
            indicator: (None, None),
            synced,
            session,
            fonts,
            preferences,
            scale,
            drawer: None,
            last_tab: Tab::default(),
            bar: TopBar::default(),
            editor: None,
            help: None,
            opener: None,
            library: Box::new(Nowhere),
            exporter: None,
            file: None,
            wanted: None,
            focused: None,
            color: HighlightColor::default(),
            press: None,
            dragging: false,
            wheel: Wheel::default(),
            notice: None,
        }
    }

    /// The session settings matching some preferences.
    pub fn view_settings(preferences: &Preferences, scale: f32) -> ViewSettings {
        preferences.view(scale)
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// How fixed pages are trimmed, if that is settled.
    pub fn trimming(&self) -> Option<Trimming> {
        self.pages.as_ref()?.view.trimming()
    }

    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    /// Text for the window's title bar.
    /// The name to use for a book that carries none (a PDF without a
    /// title): its file's name, tidied.
    /// Copy to somewhere other than the system's clipboards.
    #[cfg(test)]
    fn set_clipboard(&mut self, clipboard: Box<dyn Clipboard>) {
        self.clipboard = clipboard;
    }

    /// Copy text for pasting with Ctrl+V, and say how that went; with
    /// no text, say what to do first.
    fn copy(&mut self, text: Option<String>) {
        self.notice = Some(match text {
            Some(text) if self.clipboard.copy(&text, clipboard::Selection::Clipboard) => say::COPIED.into(),
            Some(_) => say::CANNOT_COPY.into(),
            None => say::SELECT_FIRST.into(),
        });
    }

    pub fn set_fallback_title(&mut self, title: String) {
        self.fallback_title = title;
    }

    /// Where the books that can be opened from here are found.
    pub fn set_library(&mut self, library: Box<dyn Library>) {
        self.library = library;
    }

    /// Where the notes of the book are written out to.
    pub fn set_exporter(&mut self, exporter: Box<dyn Exporter>) {
        self.exporter = Some(exporter);
    }

    /// `E`: write the highlights, notes and bookmarks out, and say where
    /// they are.
    fn export(&mut self) {
        let title = self.title();
        let Some(exporter) = &self.exporter else {
            self.notice = Some(say::NOWHERE_TO_EXPORT.into());
            return;
        };
        let exported = self.session.export_notes(&title, &**exporter);
        // Its pages are counted now, if they were not before.
        self.refresh_drawer();
        self.notice = Some(match exported {
            Ok(Some(file)) => say::exported_to(place_of_export(&file)),
            Ok(None) => say::NOTHING_TO_EXPORT.into(),
            Err(error) => say::cannot_export(trouble(&error)),
        });
    }

    /// The file the book was opened from.
    pub fn set_file(&mut self, file: &Path) {
        self.file = Some(file.to_owned());
    }

    /// The book that was asked for in place of this one, once.
    pub fn take_wanted(&mut self) -> Option<PathBuf> {
        self.wanted.take()
    }

    /// A file was dropped on the window: it is the book to open.
    pub fn dropped(&mut self, file: PathBuf) -> Effect {
        self.wanted = Some(file);
        Effect::Open
    }

    /// Say something in the status line until the next input: what the
    /// window has to report (a book that could not be opened).
    pub fn notify(&mut self, message: String) {
        self.opener = None;
        self.notice = Some(message);
    }

    /// The display scale and the window's size, in pixels.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn window_size(&self) -> (u32, u32) {
        self.window
    }

    /// What the book is called: by itself, or else by its file. Empty
    /// if by neither. This is what is kept; [`Reader::title`] is shown.
    pub fn given_title(&self) -> &str {
        match self.session.metadata().title.trim() {
            "" => &self.fallback_title,
            own => own,
        }
    }

    /// What the book is called, in words where it has no name.
    pub fn title(&self) -> String {
        match self.given_title() {
            "" => say::UNTITLED.into(),
            given => given.to_owned(),
        }
    }

    pub fn window_title(&self) -> String {
        let meta = self.session.metadata();
        let mut title = self.title();
        if let Some(author) = meta.authors.first() {
            title = format!("{title} — {author}");
        }
        title
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.window = (width, height);
        // A window too narrow to share: the panel goes back over the page
        // (and over the bar, which steps aside as for any panel).
        if self.docked.is_some() && !self.can_dock() {
            self.drawer = self.docked.take();
            self.bar.hide();
        }
        self.apply_dock();
    }

    /// The side panel's width in pixels.
    fn sidebar_px(&self) -> f32 {
        let least = sidebar::MIN_WIDTH * self.scale;
        (self.preferences.sidebar_width * self.scale)
            .clamp(least, (self.window.0 as f32 * 0.6).max(least))
            .round()
    }

    /// Whether the window is wide enough for the panel and a page.
    fn can_dock(&self) -> bool {
        self.window.0 as f32 - self.sidebar_px() >= 320.0 * self.scale
    }

    /// How much of the window's left belongs to the docked panel for
    /// the pointer: none of it while the help has the whole window.
    fn panel_reach(&self) -> f32 {
        if self.help.is_some() || self.opener.is_some() {
            0.0
        } else {
            self.dock()
        }
    }

    /// How much of the window's left the docked panel takes.
    fn dock(&self) -> f32 {
        if self.docked.is_some() {
            self.sidebar_px()
        } else {
            0.0
        }
    }

    /// Give the page the part of the window the docked panel leaves.
    fn apply_dock(&mut self) {
        let width = (self.window.0 as f32 - self.dock()).max(1.0) as u32;
        let size = (width, self.window.1);
        if self.session.size() != size {
            self.session.resize(size.0, size.1);
            self.count_due = Instant::now() + COUNT_DELAY;
            if let Some(paged) = &mut self.pages {
                paged.view.resize(size.0, size.1);
            }
        }
    }

    /// Whether the side panel stands open beside the page.
    pub fn sidebar_docked(&self) -> bool {
        self.docked.is_some()
    }

    /// Close the side panel, wherever it is.
    fn close_sidebar(&mut self) {
        (self.drawer, self.docked) = (None, None);
        self.apply_dock();
    }

    /// Pin the side panel beside the page, or let it lie over it again.
    fn toggle_pin(&mut self) {
        self.preferences.sidebar_pinned = !self.preferences.sidebar_pinned;
        let open = self.drawer.as_ref().or(self.docked.as_ref()).map(|drawer| drawer.sidebar.tab());
        if let Some(tab) = open {
            self.open_drawer(tab, None);
        }
        if self.preferences.sidebar_pinned && self.docked.is_none() {
            self.notice = Some(say::WINDOW_TOO_NARROW.into());
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.apply_preferences();
        if let Some(paged) = &mut self.pages {
            paged.view.set_scale(scale);
        }
    }

    fn apply_preferences(&mut self) {
        self.session.set_settings(self.preferences.view(self.scale));
        self.count_due = Instant::now() + COUNT_DELAY;
    }

    fn set_font(&mut self, px: f32) {
        // Round to half pixels so repeated steps return to the same sizes.
        self.preferences.font_px = Preferences::font_size((px * 2.0).round() / 2.0);
        self.apply_preferences();
    }

    fn next_theme(&mut self) {
        self.preferences.theme = (self.preferences.theme + 1) % THEMES.len();
        self.apply_preferences();
    }

    fn next_page_mode(&mut self) {
        self.set_page_mode(self.preferences.pages.next());
    }

    /// Text across the whole window, or in a column of comfortable width.
    fn set_text_width(&mut self, wide: bool) {
        self.preferences.wide = wide;
        self.apply_preferences();
        self.notice = Some(
            match (wide, self.session.pages_shown()) {
                (true, 1) => say::TEXT_ACROSS,
                (true, _) => say::TEXT_ACROSS_ONE_PAGE,
                (false, _) => say::TEXT_IN_COLUMN,
            }
            .into(),
        );
    }

    fn set_typeface(&mut self, typeface: Typeface) {
        self.preferences.typeface = typeface;
        self.session.set_fonts(typeface.dress(&self.fonts));
        self.count_due = Instant::now() + COUNT_DELAY;
    }

    /// Open the menu of what else there is to do, under its button.
    fn open_menu(&mut self) {
        let item =
            |label, written, command| MenuItem { label, keys: keys(written), command, new_group: false };
        let items = vec![
            item(say::SEARCH, "/", Command::Search),
            item(say::GO_TO_PAGE, "G", Command::GoToPage),
            item(say::OPEN_A_BOOK, "O", Command::Open),
            item(say::EXPORT_NOTES, "E", Command::Export),
            item(say::FULL_SCREEN, "F", Command::Fullscreen),
            item(say::HELP_TITLE, "?", Command::Help),
        ];
        // The bar is shown and stays while its menu is open.
        self.bar.show();
        let (right, top) = self.under_bar();
        self.menu = Some(Menu::new(items, right, top));
    }

    /// Where a menu or a panel of the bar hangs: its right edge and top.
    fn under_bar(&self) -> (f32, f32) {
        let (x, width) = self.bar.place_of(BarButton::Menu);
        (x + width, self.bar.height() + 6.0 * self.scale)
    }

    /// What there is to choose about how this book looks.
    fn looks(&self) -> Vec<Setting> {
        let preferences = &self.preferences;
        let theme = preferences.theme % THEMES.len();
        let themes = [say::THEME_LIGHT, say::THEME_SEPIA, say::THEME_DARK].into_iter().zip(0u8..);
        let mode = preferences.pages;
        let modes = [
            (say::PAGES_AUTO, PageMode::Auto),
            (say::PAGE_ONE, PageMode::One),
            (say::PAGE_TWO, PageMode::Two),
        ];
        let theme = Setting::one_of(
            say::LOOK_THEME,
            "C",
            themes.map(|(l, n)| (l, theme == n.into(), Command::SetTheme(n))),
        );
        let pages =
            Setting::one_of(say::LOOK_PAGES, "D", modes.map(|(l, m)| (l, mode == m, Command::Pages(m))));
        let (less, usual, more) = (Command::FontSmaller, Command::FontReset, Command::FontLarger);
        if let Some(paged) = &self.pages {
            let shown = paged.view.arrangement();
            let zoom = say::percent_is(percent(&paged.view));
            let fits = [
                (say::FIT_PAGE, Zoom::FitPage, Command::FitPage),
                (say::FIT_WIDTH, Zoom::FitWidth, Command::FitWidth),
            ];
            return vec![
                theme,
                Setting::stepped(say::LOOK_ZOOM, zoom, less, usual, more),
                Setting::one_of(
                    say::LOOK_FIT,
                    "W",
                    fits.map(|(l, zoom, command)| (l, shown.zoom == zoom, command)),
                ),
                Setting::one_of(
                    say::LOOK_MARGINS,
                    "X",
                    [
                        (say::MARGINS_WHOLE, !shown.trim, Command::Trim),
                        (say::MARGINS_TRIMMED, shown.trim, Command::Trim),
                    ],
                ),
                pages,
                Setting::one_of(
                    say::LOOK_COVER,
                    "Shift+D",
                    [
                        (say::COVER_PAIRED, !shown.cover, Command::Cover),
                        (say::COVER_ALONE, shown.cover, Command::Cover),
                    ],
                ),
            ];
        }
        let widths = [(say::WIDTH_NARROW, false), (say::WIDTH_FULL, true)];
        vec![
            theme,
            Setting::stepped(
                say::LOOK_TEXT_SIZE,
                decimal(&preferences.font_px.to_string()),
                less,
                usual,
                more,
            ),
            Setting::one_of(
                say::LOOK_FONT,
                "",
                Typeface::ALL.map(|v| (v.label(), v == preferences.typeface, Command::Typeface(v))),
            ),
            Setting::one_of(
                say::LOOK_LINE_SPACING,
                "",
                Spacing::ALL.map(|v| (v.label(), v == preferences.spacing, Command::Spacing(v))),
            ),
            Setting::one_of(
                say::LOOK_MARGINS,
                "",
                Margins::ALL.map(|v| (v.label(), v == preferences.margins, Command::Margins(v))),
            ),
            Setting::one_of(
                say::LOOK_TEXT_WIDTH,
                "W",
                widths.map(|(l, wide)| (l, wide == preferences.wide, Command::TextWidth(wide))),
            ),
            pages,
        ]
    }

    /// A command while the panel of looks is open. What changes the
    /// looks leaves it open, to be seen at once; anything else closes it.
    fn execute_in_look(&mut self, command: Command) -> Effect {
        let Some(mut look) = self.look.take() else {
            return Effect::None;
        };
        let wanted = match command {
            Command::Cancel | Command::Appearance => return Effect::Redraw,
            Command::LineDown | Command::LineUp => {
                look.move_by(if command == Command::LineDown { 1 } else { -1 });
                None
            }
            Command::Right | Command::Left => look.beside(command == Command::Right),
            Command::Confirm => None,
            other => Some(other),
        };
        let effect = wanted.map_or(Effect::Redraw, |command| self.run_command(command));
        if wanted.is_none_or(Command::is_about_looks) {
            look.set(self.looks());
            self.look = Some(look);
        }
        effect
    }

    /// Whether a menu or the panel of looks is over the page.
    fn popup_open(&self) -> bool {
        self.menu.is_some() || self.look.is_some()
    }

    fn set_page_mode(&mut self, mode: PageMode) {
        self.preferences.pages = mode;
        self.apply_preferences();
        if let Some(view) = self.pages.as_mut().map(|paged| &mut paged.view) {
            view.set_mode(self.preferences.pages);
            self.notice = Some(
                match (self.preferences.pages, view.pages_per_row()) {
                    (PageMode::Auto, 2) => say::PAGES_AUTO_TWO,
                    (PageMode::Auto, _) => say::PAGES_AUTO_ONE,
                    (PageMode::One, _) => say::PAGES_ONE,
                    (PageMode::Two, _) => say::PAGES_TWO,
                }
                .into(),
            );
            return;
        }
        let message = match (self.preferences.pages, self.session.pages_shown()) {
            (PageMode::Auto, _) => say::PAGES_AUTO_WHEN_WIDE,
            (PageMode::One, _) => say::PAGES_ALWAYS_ONE,
            (PageMode::Two, 2) => say::PAGES_ALWAYS_TWO,
            (PageMode::Two, _) => say::PAGES_TWO_ONCE_WIDER,
        };
        self.notice = Some(message.into());
    }

    /// Report a failed save in the status line instead of losing it.
    fn check<T: Default>(&mut self, result: std::io::Result<T>) -> T {
        result.unwrap_or_else(|error| {
            self.notice = Some(say::cannot_save(trouble(&error)));
            T::default()
        })
    }

    // ----- Commands --------------------------------------------------------

    /// Carry out a command that came from the keyboard or the wheel.
    pub fn execute(&mut self, command: Command) -> Effect {
        // Reading with the keyboard: the bar steps aside - unless its
        // menu is open, or is being opened.
        let keep = self.popup_open() || matches!(command, Command::Menu | Command::Appearance);
        let hidden = !keep && self.bar.hide();
        match self.run(command) {
            Effect::None if hidden => Effect::Redraw,
            effect => effect,
        }
    }

    fn run(&mut self, command: Command) -> Effect {
        let effect = self.run_command(command);
        // Wherever the command took the session, the pages follow.
        self.follow_session();
        self.follow_reading();
        effect
    }

    /// The docked panel's "you are here" follows the reading.
    fn follow_reading(&mut self) {
        let Some(drawer) = &self.docked else { return };
        let here = self.session.current_toc_index();
        if drawer.sidebar.tab() == Tab::Contents && here != self.docked_at {
            self.open_drawer(Tab::Contents, None);
        }
    }

    /// The page view goes to where the session has gone (by the table
    /// of contents, a bookmark, "back").
    pub fn follow_session(&mut self) {
        let now = self.session.locator();
        if now == self.synced {
            return;
        }
        self.synced = now;
        if let (Some(paged), Some(source)) = (&mut self.pages, self.session.book().pages()) {
            paged.view.go_to_page(source.page_at(&now));
        }
    }

    /// The session goes to where the page view has been scrolled, so
    /// that bookmarks, the contents and the saved place know of it.
    fn lead_session(&mut self) {
        let page = match (&self.pages, self.session.book().pages()) {
            (Some(paged), Some(source)) => source.locator(paged.view.current_page()),
            _ => return,
        };
        if page != self.synced {
            self.session.restore(page);
            self.synced = self.session.locator();
        }
    }

    /// Commands that mean something else for fixed pages than for
    /// text. `None`: not one of them.
    fn run_in_pages(&mut self, command: Command) -> Option<Effect> {
        let source = self.session.book().pages()?;
        let paged = self.pages.as_mut()?;
        let zoomed = |view: &PageView| Some(say::zoom_is(percent(view)));
        // While a search is in hand, some keys step through what it found.
        let stepping = match command {
            Command::Confirm | Command::NextChapter => Some(true),
            Command::PrevChapter => Some(false),
            _ => None,
        };
        let stepping = stepping.filter(|_| paged.searching());
        match (command, stepping) {
            (_, Some(forward)) => {
                let status = paged.search_next(source, forward);
                self.search_status = paged.searching().then(|| status.clone());
                self.notice = Some(status);
            }
            (Command::Cancel, _) if paged.searching() => {
                paged.end_search();
                self.search_status = None;
            }
            (Command::Cancel, _) if paged.clear_selection() => {}
            (Command::PageDown, _) => drop(paged.view.step(true, true)),
            (Command::PageUp, _) => drop(paged.view.step(false, true)),
            (Command::LineDown, _) => drop(paged.view.step(true, false)),
            (Command::LineUp, _) => drop(paged.view.step(false, false)),
            (Command::First, _) => paged.view.go_to_page(0),
            (Command::Last, _) => paged.view.go_to_end(),
            (Command::FontLarger, _) => {
                paged.view.zoom_by(ZOOM_STEP);
                self.notice = zoomed(&paged.view);
            }
            (Command::FontSmaller, _) => {
                paged.view.zoom_by(1.0 / ZOOM_STEP);
                self.notice = zoomed(&paged.view);
            }
            (Command::FontReset, _) => {
                paged.view.set_zoom(Zoom::FitPage);
                self.notice = Some(say::FITTED_PAGE.into());
            }
            (Command::Fit, _) => self.notice = Some(paged.view.next_fit().into()),
            (Command::FitPage, _) => {
                paged.view.set_zoom(Zoom::FitPage);
                self.notice = Some(say::FITTED_PAGE.into());
            }
            (Command::FitWidth, _) => {
                paged.view.set_zoom(Zoom::FitWidth);
                self.notice = Some(say::FITTED_WIDTH.into());
            }
            (Command::Trim, _) => {
                let on = !paged.view.arrangement().trim;
                self.notice = Some(paged.view.set_trim(on, source).into());
            }
            (Command::Cover, _) => {
                let cover = !paged.view.arrangement().cover;
                self.notice = Some(paged.view.set_cover(cover).into());
            }
            (Command::GoToPage, _) => {
                self.entry = Some((EntryKind::Page, String::new()));
                return Some(Effect::Redraw);
            }
            (Command::Search, _) => {
                self.entry = Some((EntryKind::Search, String::new()));
                return Some(Effect::Redraw);
            }
            (Command::Copy, _) => {
                let focused = self.focused.and_then(|id| self.session.annotations().get(id));
                let text = paged.selected_text(source).or_else(|| focused.map(|a| a.quote.clone()));
                self.copy(text);
                return Some(Effect::Redraw);
            }
            _ => return None,
        }
        let arrangement = paged.view.arrangement();
        (self.preferences.zoom, self.preferences.trim, self.preferences.cover) =
            (arrangement.zoom, arrangement.trim, arrangement.cover);
        self.focused = None;
        self.lead_session();
        if stepping.is_some() || command == Command::Cancel {
            self.follow_search();
        }
        Some(Effect::Redraw)
    }

    /// While a page number or a search is being typed: Enter acts on
    /// it, Esc gives up.
    fn execute_in_entry(&mut self, command: Command) -> Effect {
        let Some((kind, typed)) = self.entry.take() else {
            return Effect::None;
        };
        if command != Command::Confirm {
            return Effect::Redraw;
        }
        let (Some(paged), Some(source)) = (self.pages.as_mut(), self.session.book().pages()) else {
            match kind {
                EntryKind::Search => self.search(typed),
                EntryKind::Page => self.go_to_typed(&typed),
            }
            return Effect::Redraw;
        };
        match kind {
            EntryKind::Search => self.search(typed),
            EntryKind::Page => match typed.parse::<usize>() {
                Ok(number) if (1..=paged.view.page_count()).contains(&number) => {
                    // "Back" returns to where the jump was made from.
                    let target = source.locator(number - 1);
                    self.session.go_to_locator(target);
                }
                _ if typed.is_empty() => {}
                _ => self.notice = Some(say::pages_up_to(paged.view.page_count())),
            },
        }
        Effect::Redraw
    }

    /// Look for words from here on, in the pages or in the text.
    fn search(&mut self, query: String) {
        let (Some(paged), Some(source)) = (self.pages.as_mut(), self.session.book().pages()) else {
            return self.search_text(query, true);
        };
        let status = paged.search(source, &query);
        self.search_status = paged.searching().then(|| status.clone());
        self.notice = Some(status);
        self.lead_session();
        self.follow_search();
    }

    /// Whether a page in view has a bookmark.
    fn bookmarked(&self) -> bool {
        let bookmark = match &self.pages {
            Some(paged) => {
                let (first, last) = paged.view.pages_in_view();
                self.session.bookmark_on_pages(first, last)
            }
            None => self.session.bookmark_in_view(),
        };
        bookmark.is_some()
    }

    /// Bookmark what is in view, or remove its bookmark. Returns whether
    /// it has one afterwards.
    fn toggle_bookmark(&mut self) -> std::io::Result<bool> {
        match &self.pages {
            Some(paged) => {
                let (first, last) = paged.view.pages_in_view();
                self.session.toggle_bookmark_on_pages(first, last)
            }
            None => self.session.toggle_bookmark(),
        }
    }

    /// The words being looked for, on fixed pages or in the text.
    fn query(&self) -> Option<&str> {
        match &self.pages {
            Some(paged) => paged.query(),
            None => self.text_search.as_deref(),
        }
    }

    /// The side panel, wherever it is.
    fn panel(&self) -> Option<&Drawer> {
        self.drawer.as_ref().or(self.docked.as_ref())
    }

    /// The search has gone on to another place, or to other words, or
    /// has ended: a list of the places beside the page follows.
    fn follow_search(&mut self) {
        let searching = self.query().is_some();
        if !searching {
            self.results = None;
        }
        let Some(sidebar) = self.panel().map(|drawer| &drawer.sidebar) else { return };
        if sidebar.tab() == Tab::Search || sidebar.searching() != searching {
            self.open_drawer(sidebar.tab(), None);
        }
    }

    /// Look through a little more of the book for the list of places, if
    /// it is in view and not finished. `false`: there was nothing to do.
    fn list_more(&mut self) -> bool {
        let shown = self.panel().is_some_and(|drawer| drawer.sidebar.tab() == Tab::Search);
        let Some(results) = self.results.as_mut().filter(|results| shown && !results.done()) else {
            return false;
        };
        // A list that was empty shows its first places at once.
        let first = results.places().is_empty();
        let found = results.look_on(&self.session);
        if results.done() || (found && first) || self.listed.elapsed() >= LIST_INTERVAL {
            self.listed = Instant::now();
            self.refresh_drawer();
            self.repaint = true;
        }
        true
    }

    /// The place in the list that the search is at.
    fn current_result(&self) -> Option<usize> {
        let places = self.results.as_ref()?.places();
        match &self.pages {
            Some(paged) => {
                let at = paged.current_hit()?;
                places.iter().position(|p| matches!(p, Place::Page { page, nth, .. } if (*page, *nth) == at))
            }
            None => places
                .iter()
                .position(|place| matches!(place, Place::Text(found) if self.session.is_at(found))),
        }
    }

    /// Go to one of the places in the list; the search goes on from it.
    fn go_to_result(&mut self, index: usize) {
        let Some(place) = self.results.as_ref().and_then(|results| results.places().get(index)) else {
            return;
        };
        match place {
            Place::Text(found) => {
                self.session.go_to_found(found);
            }
            &Place::Page { page, nth, .. } => {
                if let (Some(paged), Some(source)) = (&mut self.pages, self.session.book().pages()) {
                    let status = paged.go_to_hit(source, page, nth);
                    self.search_status = Some(status);
                }
                self.lead_session();
            }
        }
    }

    /// What is selected, on a fixed page or in the text.
    fn selected_text(&mut self) -> Option<String> {
        match (self.pages.as_mut(), self.session.book().pages()) {
            (Some(paged), Some(source)) => paged.selected_text(source),
            _ => self.session.selected_text(),
        }
    }

    /// The highlight at a point of the page.
    fn highlight_at(&mut self, x: f32, y: f32) -> Option<AnnotationId> {
        if self.pages.is_none() {
            return self.session.annotation_at(x, y).map(|annotation| annotation.id);
        }
        let highlights = self.page_highlights(&Theme::LIGHT);
        let (paged, source) = (self.pages.as_mut()?, self.session.book().pages()?);
        let (page, at) = paged.char_at(source, x, y)?;
        let on = |(_, s, _): &&(AnnotationId, Stretch, Color)| s.page == page && (s.from..s.to).contains(&at);
        highlights.iter().find(on).map(|(id, ..)| *id)
    }

    /// The address a link at a point of the page leads to, if it leads
    /// out of the book; and whether there is a link there at all.
    fn link_at(&self, x: f32, y: f32) -> Option<Option<String>> {
        match (&self.pages, self.session.book().pages()) {
            (Some(paged), Some(source)) => match paged.link_at(source, x, y)? {
                PageAim::Url(url) => Some(Some(url)),
                PageAim::Page(_) => Some(None),
            },
            _ => match self.session.link_at(x, y)? {
                cogitata_model::LinkTarget::External(url) => Some(Some(url.clone())),
                cogitata_model::LinkTarget::Internal(_) => Some(None),
            },
        }
    }

    // ----- The menu of the right button ------------------------------------

    /// The secondary button was pressed at a point of the window: a
    /// menu comes up there with what can be done to what is under the
    /// pointer - a selection, a highlight, a link - and to the page.
    pub fn context(&mut self, x: f32, y: f32) -> Effect {
        // Not over a panel, a note or the help, nor while something is typed.
        if self.covered() || self.entry.is_some() || x < self.panel_reach() {
            return Effect::None;
        }
        let (x, y) = (x - self.dock(), y);
        self.notice = None;
        self.note_box = None;
        self.note_due = None;
        let item =
            |label, written, command, new_group| MenuItem { label, keys: keys(written), command, new_group };
        let mut items = Vec::new();
        let selected = match &self.pages {
            Some(paged) => paged.has_selection(),
            None => self.session.selection().is_some(),
        };
        let highlight = if selected { None } else { self.highlight_at(x, y) };
        if selected {
            items.extend([
                item(say::COPY, "Ctrl+C", Command::Copy, false),
                item(say::HIGHLIGHT, "H", Command::Highlight, false),
                item(say::HIGHLIGHT_WITH_NOTE, "M", Command::Note, false),
                item(say::SEARCH_FOR_THIS, "", Command::SearchSelection, false),
            ]);
        } else if let Some(id) = highlight {
            // As a click on it does: it is the one the keys act on.
            self.focused = Some(id);
            let noted = self.session.annotations().get(id).is_some_and(|annotation| annotation.has_note());
            items.extend([
                item(say::CHANGE_COLOUR, "H", Command::Highlight, false),
                item(if noted { say::EDIT_NOTE } else { say::WRITE_NOTE }, "M", Command::Note, false),
                item(say::COPY_TEXT, "Ctrl+C", Command::Copy, false),
                item(say::REMOVE_HIGHLIGHT, "Del", Command::Delete, false),
            ]);
        } else {
            self.focused = None;
        }
        if let Some(address) = self.link_at(x, y) {
            items.push(item(say::FOLLOW_LINK, "", Command::FollowLink, !items.is_empty()));
            if address.is_some() {
                items.push(item(say::COPY_ADDRESS, "", Command::CopyLink, false));
            }
        }
        let bookmarked = self.bookmarked();
        let bookmark = if bookmarked { say::REMOVE_BOOKMARK } else { say::BOOKMARK_THIS_PAGE };
        items.push(item(bookmark, "B", Command::Bookmark, !items.is_empty()));
        if self.session.can_go_back() {
            items.push(item(say::BACK, "Backspace", Command::Back, false));
        }
        if self.session.can_go_forward() {
            items.push(item(say::FORWARD, "Shift+Backspace", Command::Forward, false));
        }
        items.extend([
            item(say::CONTENTS, "T", Command::Contents, true),
            item(say::SEARCH, "/", Command::Search, false),
            item(say::GO_TO_PAGE, "G", Command::GoToPage, false),
            item(say::OPEN_A_BOOK, "O", Command::Open, false),
            item(say::APPEARANCE, "V", Command::Appearance, false),
        ]);
        self.bar.hide();
        self.look = None;
        self.aimed = Some((x, y));
        self.menu = Some(Menu::at(items, x, y));
        Effect::Redraw
    }

    /// Choices of that menu which are about the place it came up at.
    /// `None`: the command is not one of them.
    fn run_at_aim(&mut self, command: Command) -> Option<Effect> {
        match command {
            Command::SearchSelection => {
                // A line of it at most: words, not a passage.
                let text = self.selected_text().unwrap_or_default();
                let words: String = text.lines().next().unwrap_or_default().trim().chars().take(80).collect();
                match words.is_empty() {
                    true => self.notice = Some(say::SELECT_FIRST.into()),
                    false => self.search(words),
                }
            }
            Command::FollowLink => {
                let (x, y) = self.aimed?;
                self.follow_at(x, y);
            }
            Command::CopyLink => {
                let (x, y) = self.aimed?;
                let address = self.link_at(x, y).flatten();
                match address {
                    Some(address) => self.copy(Some(address)),
                    None => self.notice = Some(say::LINK_INSIDE.into()),
                }
            }
            _ => return None,
        }
        Some(Effect::Redraw)
    }

    /// Go where the link at a point of the page leads, as a click on
    /// it does.
    fn follow_at(&mut self, x: f32, y: f32) {
        if self.pages.is_some() {
            self.click_on_page(x, y);
        } else if !self.open_note_page(x, y) {
            if let Activation::External(url) = self.session.activate(x, y) {
                self.notice = Some(say::external_link(url));
            }
        }
    }

    /// Go to a page of a book of text by its number, or to a share of
    /// the book ("40%"). "Back" returns from there.
    fn go_to_typed(&mut self, typed: &str) {
        if typed.is_empty() {
            return;
        }
        match self.session.go_to_typed(typed) {
            Ok(()) => self.focused = None,
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    /// What the status line says of a search in hand; with the list of
    /// places in view, how many there are.
    fn search_words(&self) -> Option<String> {
        let list = self.panel().is_some_and(|drawer| drawer.sidebar.tab() == Tab::Search);
        let listed = self.results.as_ref().filter(|_| list).map(Results::summary);
        listed.or_else(|| self.search_status.clone())
    }

    /// What the status line says while something is typed into it.
    fn prompt(&self) -> Option<String> {
        let (kind, typed) = self.entry.as_ref()?;
        Some(match kind {
            EntryKind::Page => {
                let count = match &self.pages {
                    Some(paged) => paged.view.page_count(),
                    None => self.session.book_pages().count,
                };
                say::ask_page(typed, count)
            }
            EntryKind::Search => say::ask_search(typed),
        })
    }

    /// Look for words in a book of text, onwards or back from where
    /// the last were found.
    fn search_text(&mut self, query: String, forward: bool) {
        let found = self.session.find(&query, forward);
        self.focused = None;
        self.notice = Some(match found {
            true => say::keys_found(&query),
            false => say::not_found(&query),
        });
        self.search_status = if found { self.notice.clone() } else { None };
        self.text_search = found.then_some(query);
        self.follow_search();
    }

    /// The highlights on the pages in view, as stretches of their text.
    fn page_highlights(&self, theme: &Theme) -> Vec<(AnnotationId, Stretch, Color)> {
        let (Some(paged), Some(source)) = (&self.pages, self.session.book().pages()) else {
            return Vec::new();
        };
        let (first, last) = paged.view.pages_in_view();
        let on_page = |annotation: &cogitata_annotations::Annotation| {
            let stretch = Stretch::of(annotation, source)?;
            let color = theme.highlights[annotation.color.index()];
            (first..=last).contains(&stretch.page).then_some((annotation.id, stretch, color))
        };
        self.session.annotations().iter().filter_map(on_page).collect()
    }

    /// Highlight what is selected on a fixed page. `None`: nothing is.
    fn highlight_page_selection(&mut self) -> Option<Option<AnnotationId>> {
        let source = self.session.book().pages()?;
        let paged = self.pages.as_mut()?;
        // A highlight is of one page: a selection that runs over
        // several makes one on each.
        let stretches = paged.stretches(source);
        if stretches.is_empty() {
            return None;
        }
        let quote = |s: &Stretch| (*s, paged.text(source, s.page).slice(s.from, s.to));
        let parts: Vec<(Stretch, String)> = stretches.iter().map(quote).collect();
        paged.clear_selection();
        let mut first = None;
        for (stretch, quote) in parts {
            let created = self.session.highlight_stretch(stretch, self.color, quote);
            let created = self.check(created);
            first = first.or(created);
        }
        Some(first)
    }

    fn run_command(&mut self, command: Command) -> Effect {
        self.notice = None;
        // The arrows to the sides turn pages, except in a list, which
        // has its own use for them.
        let over =
            self.entry.is_some() || self.editor.is_some() || self.help.is_some() || self.note_page.is_some();
        let in_list = self.opener.is_some() || ((self.drawer.is_some() || self.look.is_some()) && !over);
        let command = match command {
            Command::Right if !in_list => Command::PageDown,
            Command::Left if !in_list => Command::PageUp,
            other => other,
        };
        if self.entry.is_some() {
            return self.execute_in_entry(command);
        }
        if self.editor.is_some() {
            return self.execute_in_editor(command);
        }
        if self.opener.is_some() {
            return self.execute_in_opener(command);
        }
        if self.help.is_some() {
            return self.execute_in_help(command);
        }
        if self.note_page.is_some() {
            return self.execute_in_note(command);
        }
        // What is selected in a note's box is copied from there, and
        // the box stays; any other key is for the page, and closes it.
        let in_box = self.note_box.as_ref().and_then(NoteBox::selected_text);
        if let (Command::Copy, Some(text)) = (&command, in_box) {
            self.copy(Some(text));
            return Effect::Redraw;
        }
        self.note_box = None;
        if self.drawer.is_some() {
            return self.execute_in_drawer(command);
        }
        if self.look.is_some() {
            return self.execute_in_look(command);
        }
        // The menu, while open, takes the keys that move in it.
        if let Some(menu) = &mut self.menu {
            match command {
                Command::LineDown => menu.move_by(1),
                Command::LineUp => menu.move_by(-1),
                Command::Confirm => {
                    let chosen = menu.chosen();
                    self.menu = None;
                    return chosen.map_or(Effect::Redraw, |command| self.run_command(command));
                }
                // Any other key closes it; a command key then acts.
                Command::Cancel | Command::Menu => {
                    self.menu = None;
                    return Effect::Redraw;
                }
                _ => self.menu = None,
            }
            if self.menu.is_some() {
                return Effect::Redraw;
            }
        }
        if let Some(effect) = self.run_at_aim(command) {
            return effect;
        }
        // Choices that mean the same for every kind of book.
        match command {
            Command::Menu => {
                self.open_menu();
                return Effect::Redraw;
            }
            Command::Appearance => {
                self.bar.show();
                self.look = Some(Appearance::new(self.looks()));
                return Effect::Redraw;
            }
            Command::SetTheme(index) => {
                self.preferences.theme = usize::from(index) % THEMES.len();
                self.apply_preferences();
                return Effect::Redraw;
            }
            Command::Pages(mode) => {
                self.set_page_mode(mode);
                return Effect::Redraw;
            }
            _ => {}
        }
        if let Some(effect) = self.run_in_pages(command) {
            return effect;
        }
        // While a search through text is in hand, some keys step
        // through what it finds.
        if let Some(query) = self.text_search.clone() {
            match command {
                Command::Confirm | Command::NextChapter => {
                    self.search_text(query, true);
                    return Effect::Redraw;
                }
                Command::PrevChapter => {
                    self.search_text(query, false);
                    return Effect::Redraw;
                }
                Command::Cancel => {
                    self.text_search = None;
                    self.search_status = None;
                    self.follow_search();
                }
                _ => {}
            }
        }
        match command {
            Command::PageDown => self.turn(|session| session.next_page()),
            Command::PageUp => self.turn(|session| session.prev_page()),
            Command::LineDown => self.turn(|session| session.scroll_lines(1)),
            Command::LineUp => self.turn(|session| session.scroll_lines(-1)),
            // The start and the end of the book; Backspace returns.
            Command::First => self.turn(|session| session.go_to_fraction(0.0)),
            Command::Last => self.turn(|session| session.go_to_fraction(1.0)),
            Command::PrevChapter => self.turn(|session| session.prev_chapter()),
            Command::NextChapter => self.turn(|session| session.next_chapter()),
            Command::Back => {
                if !self.session.back() {
                    self.notice = Some(say::NOTHING_TO_GO_BACK_TO.into());
                }
                self.focused = None;
            }
            Command::Forward => {
                if !self.session.forward() {
                    self.notice = Some(say::NOTHING_TO_GO_FORWARD_TO.into());
                }
                self.focused = None;
            }
            // (A panel lying over the page takes these keys itself; here
            // it is closed, or docked beside the page.)
            Command::Sidebar if self.docked.is_some() => self.close_sidebar(),
            Command::Sidebar => self.open_drawer(self.last_tab, None),
            Command::NextTab => {
                let searching = self.query().is_some();
                let next = |drawer: &Drawer| drawer.sidebar.tab().next(searching);
                let tab = self.docked.as_ref().map_or(self.last_tab, next);
                self.open_drawer(tab, None);
            }
            Command::Contents => self.toggle_tab(Tab::Contents),
            Command::Bookmarks => self.toggle_tab(Tab::Bookmarks),
            Command::Highlights => self.toggle_tab(Tab::Highlights),
            Command::Results if self.query().is_some() => self.toggle_tab(Tab::Search),
            // Nothing is looked for yet: that comes first.
            Command::Results => self.entry = Some((EntryKind::Search, String::new())),
            Command::Bookmark => {
                let toggled = self.toggle_bookmark();
                let message = if self.check(toggled) { say::PAGE_BOOKMARKED } else { say::BOOKMARK_REMOVED };
                // A failed save has already left its own message.
                self.notice.get_or_insert_with(|| message.into());
            }
            Command::Highlight => self.highlight(),
            Command::Note => self.note(),
            Command::Export => self.export(),
            Command::Delete => match self.focused.take() {
                Some(id) => {
                    let removed = self.session.remove_annotation(id);
                    if self.check(removed) {
                        self.notice = Some(say::HIGHLIGHT_REMOVED.into());
                    }
                }
                None => self.notice = Some(say::CLICK_HIGHLIGHT_FIRST.into()),
            },
            Command::FontLarger => self.set_font(self.preferences.font_px * FONT_STEP),
            Command::FontSmaller => self.set_font(self.preferences.font_px / FONT_STEP),
            Command::FontReset => self.set_font(DEFAULT_FONT_PX),
            Command::NextTheme => self.next_theme(),
            Command::PageMode => self.next_page_mode(),
            Command::Fit => self.set_text_width(!self.preferences.wide),
            Command::TextWidth(wide) => self.set_text_width(wide),
            Command::Typeface(typeface) => self.set_typeface(typeface),
            Command::Spacing(spacing) => {
                self.preferences.spacing = spacing;
                self.apply_preferences();
            }
            Command::Margins(margins) => {
                self.preferences.margins = margins;
                self.apply_preferences();
            }
            Command::FitPage | Command::FitWidth => self.notice = Some(say::FITTING_IS_FOR_PAGES.into()),
            // Handled before this point.
            Command::Menu | Command::Appearance | Command::SetTheme(_) | Command::Pages(_) => {}
            Command::Right | Command::Left => {}
            Command::SearchSelection | Command::FollowLink | Command::CopyLink => {}
            Command::GoToPage => self.entry = Some((EntryKind::Page, String::new())),
            Command::Trim | Command::Cover => self.notice = Some(say::ONLY_FOR_PDF.into()),
            Command::Search => self.entry = Some((EntryKind::Search, String::new())),
            Command::Copy => {
                // What is selected, or the highlight in focus.
                let focused = self.focused.and_then(|id| self.session.annotations().get(id));
                let text = self.session.selected_text().or_else(|| focused.map(|a| a.quote.clone()));
                self.copy(text);
            }
            Command::Help => self.help = Some(0),
            Command::Open => {
                self.menu = None;
                self.opener = Some(Opener::new(&*self.library, self.file.as_deref()));
            }
            Command::Fullscreen => return Effect::ToggleFullscreen,
            Command::Quit => return Effect::Quit,
            Command::Cancel => {
                self.session.clear_selection();
                self.focused = None;
            }
            Command::Confirm => return Effect::None,
        }
        Effect::Redraw
    }

    /// Page turning dismisses whatever was attached to the old page.
    fn turn(&mut self, movement: impl FnOnce(&mut Session) -> bool) {
        self.focused = None;
        movement(&mut self.session);
    }

    /// Open the sidebar on a tab, with `selected` or the entry nearest
    /// to the reading position selected.
    fn open_drawer(&mut self, tab: Tab, selected: Option<usize>) {
        self.menu = None;
        let query = self.query().map(str::to_owned);
        // (The list of places goes with the search it is of.)
        let tab = if tab == Tab::Search && query.is_none() { Tab::Contents } else { tab };
        if let Some(query) = query.as_deref().filter(|_| tab == Tab::Search) {
            if self.results.as_ref().is_none_or(|results| results.query() != query) {
                self.results = Some(Results::new(query));
            }
        }
        let theme = self.session.settings().theme;
        // Where a place in the book is, as rows say it: its page.
        let pages = self.session.book().pages();
        let session = &self.session;
        let place = |chapter: usize, position: Position, anchor: Option<&str>| -> String {
            match pages {
                Some(source) => {
                    let named = anchor
                        .and_then(|anchor| cogitata_model::paged::page_of_key(anchor, source.page_count()));
                    let page = named.unwrap_or_else(|| source.page_at(&Locator { chapter, position }));
                    (page + 1).to_string()
                }
                None => (session.book_page_of(&Locator { chapter, position }) + 1).to_string(),
            }
        };
        let here = self.session.locator();
        let mut rows = Vec::new();
        let mut entries = Vec::new();
        let mut nodes = Vec::new();
        let mut nearest = None;
        match tab {
            Tab::Contents => {
                let reading = self.session.current_toc_index();
                // Coming up, the panel shows where the reader is; while
                // it stays, branches are as the reader left them.
                if let (Some(reading), true) = (reading, self.drawer.is_none() && self.docked.is_none()) {
                    self.outline.reveal(reading);
                }
                let mut all = Vec::with_capacity(self.outline.len());
                TocEntry::walk(self.session.toc(), &mut |_, entry| all.push(entry));
                for node in self.outline.visible() {
                    let Some(entry) = all.get(node) else { break };
                    let detail = match pages {
                        Some(_) => {
                            place(entry.target.chapter, Position::default(), entry.target.anchor.as_deref())
                        }
                        None => (session.book_page_of_entry(node, &entry.target) + 1).to_string(),
                    };
                    rows.push(Row {
                        depth: self.outline.depth(node),
                        title: entry.title.clone(),
                        swatch: None,
                        detail: Some(detail),
                        fold: self.outline.branch(node),
                    });
                    entries.push(Entry::Section(entry.target.clone()));
                    nodes.push(node);
                }
                // Inside a closed branch, the branch is where the reader is.
                let shown = reading.map(|reading| self.outline.shown_for(reading));
                nearest = shown.and_then(|shown| nodes.iter().position(|&node| node == shown));
            }
            Tab::Bookmarks | Tab::Highlights => {
                let bookmarks = tab == Tab::Bookmarks;
                for annotation in self.session.annotations().iter().filter(|a| a.is_bookmark() == bookmarks) {
                    // The last one at or before the page being read.
                    if (annotation.chapter, annotation.start) <= (here.chapter, here.position) {
                        nearest = Some(rows.len());
                    }
                    let quote = annotation.quote.replace('\n', " ");
                    let title = if annotation.has_note() {
                        format!("{}  —  {}", annotation.note.replace('\n', " "), quote)
                    } else if quote.is_empty() && pages.is_some() {
                        say::page_number(place(annotation.chapter, annotation.start, None))
                    } else if quote.is_empty() {
                        say::section_number(annotation.chapter + 1)
                    } else {
                        quote
                    };
                    let swatch = (!bookmarks).then(|| theme.highlights[annotation.color.index()]);
                    let detail = place(annotation.chapter, annotation.start, None);
                    rows.push(Row { depth: 0, title, swatch, detail: Some(detail), fold: None });
                    entries.push(Entry::Annotation(annotation.id));
                }
            }
            Tab::Search => {
                for found in self.results.iter().flat_map(|results| results.places()) {
                    let page = match found {
                        Place::Text(found) => session.book_page_of(&found.start),
                        Place::Page { page, .. } => *page,
                    };
                    let title = found.context().to_owned();
                    let detail = Some((page + 1).to_string());
                    entries.push(Entry::Found(rows.len()));
                    rows.push(Row { depth: 0, title, swatch: None, detail, fold: None });
                }
                nearest = self.current_result();
            }
        }
        // The contents have a "you are here" entry, and so have the
        // places found.
        let here = nearest.filter(|_| matches!(tab, Tab::Contents | Tab::Search));
        let mut sidebar = Sidebar::new(tab, rows, here);
        sidebar.set_searching(query.is_some());
        if let Some(results) = self.results.as_ref().filter(|_| tab == Tab::Search) {
            sidebar.set_hint(results.summary());
        }
        sidebar.select(selected.or(nearest).unwrap_or(0));
        self.last_tab = tab;
        let drawer = Drawer { sidebar, entries, nodes };
        if self.preferences.sidebar_pinned && self.can_dock() {
            // Beside the page, which gets the rest of the window.
            self.docked_at = self.session.current_toc_index();
            (self.docked, self.drawer) = (Some(drawer), None);
        } else {
            self.bar.hide();
            (self.drawer, self.docked) = (Some(drawer), None);
        }
        self.apply_dock();
    }

    /// The key of a tab: opens it, or closes the sidebar if it is the
    /// tab already showing.
    fn toggle_tab(&mut self, tab: Tab) {
        let showing = self.drawer.as_ref().or(self.docked.as_ref()).map(|drawer| drawer.sidebar.tab());
        if showing == Some(tab) {
            self.close_sidebar();
        } else {
            self.open_drawer(tab, None);
        }
    }

    /// The contents again after a branch was opened or closed, scrolled
    /// as they were, with the row of an entry (or of the closed branch
    /// it is in) selected.
    fn refold(&mut self, entry: usize) {
        let scroll = self.drawer.as_ref().or(self.docked.as_ref()).map(|drawer| drawer.sidebar.scroll());
        self.open_drawer(Tab::Contents, None);
        let shown = self.outline.shown_for(entry);
        if let Some(drawer) = self.drawer.as_mut().or(self.docked.as_mut()) {
            if let Some(row) = drawer.nodes.iter().position(|&node| node == shown) {
                drawer.sidebar.select(row);
            }
            if let Some(scroll) = scroll {
                drawer.sidebar.keep_scroll(scroll);
            }
        }
    }

    /// A click on the arrow of a row of the contents: its branch opens,
    /// or closes.
    fn toggle_fold(&mut self, row: usize) {
        let open = self.drawer.as_ref().or(self.docked.as_ref());
        let Some(&entry) = open.and_then(|drawer| drawer.nodes.get(row)) else {
            return;
        };
        if self.outline.toggle(entry) {
            self.refold(entry);
        }
    }

    /// The arrow keys in the contents, as in any tree: to the right
    /// opens the selected branch, and then steps into it; to the left
    /// closes it, and from an entry inside goes up to its branch.
    fn fold_selected(&mut self, open: bool) {
        let Some(drawer) = &mut self.drawer else { return };
        let Some(&entry) = drawer.nodes.get(drawer.sidebar.selected()) else {
            return;
        };
        match (open, self.outline.branch(entry)) {
            (true, Some(true)) => drawer.sidebar.move_by(1),
            (true, Some(false)) | (false, Some(true)) => {
                self.outline.set_open(entry, open);
                self.refold(entry);
            }
            (false, _) => {
                let above = self.outline.parent(entry);
                if let Some(row) = above.and_then(|above| drawer.nodes.iter().position(|&node| node == above))
                {
                    drawer.sidebar.select(row);
                }
            }
            (true, None) => {}
        }
    }

    /// Rebuild the sidebar's rows after something they show has changed.
    fn refresh_drawer(&mut self) {
        if let Some(drawer) = self.panel() {
            let scroll = drawer.sidebar.scroll();
            // A list still being made keeps to where the search is, until
            // the reader moves in it.
            let list = &drawer.sidebar;
            if list.tab() == Tab::Search && scroll.1 && list.selected() == list.current().unwrap_or(0) {
                return self.open_drawer(Tab::Search, None);
            }
            self.open_drawer(drawer.sidebar.tab(), Some(drawer.sidebar.selected()));
            if let Some(drawer) = self.drawer.as_mut().or(self.docked.as_mut()) {
                drawer.sidebar.keep_scroll(scroll);
            }
        }
    }

    /// `H`: highlight the selection, or recolour the focused highlight.
    fn highlight(&mut self) {
        if let Some(created) = self.highlight_page_selection() {
            self.focused = created;
        } else if self.session.selection().is_some() {
            let created = self.session.highlight_selection(self.color);
            self.focused = self.check(created);
        } else if let Some(id) = self.focused {
            if let Some(color) = self.session.annotations().get(id).map(|a| a.color.next()) {
                self.color = color;
                let changed = self.session.set_highlight_color(id, color);
                self.check(changed);
            }
        } else {
            self.notice = Some(say::SELECT_FIRST.into());
        }
    }

    /// `M`: write a note on the selection (highlighting it) or on the
    /// focused highlight.
    fn note(&mut self) {
        let on_page = self.pages.as_ref().is_some_and(Paged::has_selection);
        if on_page || self.session.selection().is_some() {
            self.highlight();
        }
        match self.focused.and_then(|id| self.session.annotations().get(id)) {
            Some(annotation) => {
                self.editor = Some(NoteEditor { id: annotation.id, text: annotation.note.clone() })
            }
            None if self.notice.is_none() => self.notice = Some(say::SELECT_OR_CLICK_FIRST.into()),
            None => {}
        }
    }

    fn execute_in_editor(&mut self, command: Command) -> Effect {
        match command {
            Command::Confirm => {
                if let Some(editor) = self.editor.take() {
                    let saved = self.session.set_note(editor.id, &editor.text);
                    self.check(saved);
                }
            }
            Command::Cancel => self.editor = None,
            _ => return Effect::None,
        }
        Effect::Redraw
    }

    /// The screen a book is opened from: the keys move in its list, go
    /// into folders and out of them, and choose a book.
    fn execute_in_opener(&mut self, command: Command) -> Effect {
        let Some(opener) = &mut self.opener else {
            return Effect::None;
        };
        let page = opener.page_len() as isize;
        match command {
            Command::LineDown => opener.move_by(1),
            Command::LineUp => opener.move_by(-1),
            Command::PageDown => opener.move_by(page),
            Command::PageUp => opener.move_by(-page),
            Command::First => opener.select(0),
            Command::Last => opener.select(usize::MAX),
            Command::Confirm | Command::Right => return self.enter_opener(),
            // Out of a folder; out of the list, back to the book.
            Command::Back | Command::Left => {
                if !opener.leave(&*self.library) {
                    self.opener = None;
                }
            }
            Command::Cancel | Command::Open => self.opener = None,
            Command::NextTheme => self.next_theme(),
            Command::Fullscreen => return Effect::ToggleFullscreen,
            Command::Quit => return Effect::Quit,
            _ => return Effect::None,
        }
        Effect::Redraw
    }

    /// Go where the selected row of that screen leads: into a folder,
    /// or to a book, which the window is then asked to open.
    fn enter_opener(&mut self) -> Effect {
        let Some(opener) = &mut self.opener else {
            return Effect::None;
        };
        match opener.enter(&*self.library) {
            Some(book) => {
                self.opener = None;
                self.wanted = Some(book);
                Effect::Open
            }
            None => Effect::Redraw,
        }
    }

    /// The help screen scrolls; any other key closes it.
    fn execute_in_help(&mut self, command: Command) -> Effect {
        let Some(scroll) = &mut self.help else {
            return Effect::None;
        };
        // `draw_help` limits the scroll position to the rows there are.
        match command {
            Command::LineDown => *scroll += 1,
            Command::LineUp => *scroll = scroll.saturating_sub(1),
            Command::PageDown => *scroll += 10,
            Command::PageUp => *scroll = scroll.saturating_sub(10),
            Command::First => *scroll = 0,
            Command::Last => *scroll = usize::MAX / 2,
            Command::NextTheme => self.next_theme(),
            Command::Fullscreen => return Effect::ToggleFullscreen,
            Command::Quit => return Effect::Quit,
            _ => self.help = None,
        }
        Effect::Redraw
    }

    /// The page of a note scrolls; Enter goes to the note's own place
    /// in the book, and any other key returns to the page.
    fn execute_in_note(&mut self, command: Command) -> Effect {
        let Some(note) = &mut self.note_page else {
            return Effect::None;
        };
        let line = self.session.settings().font_px * self.session.settings().line_height;
        match command {
            Command::LineDown => note.scroll_by(line, false),
            Command::LineUp => note.scroll_by(-line, false),
            Command::PageDown => note.scroll_by(1.0, true),
            Command::PageUp => note.scroll_by(-1.0, true),
            Command::First => note.scroll_by(f32::MIN, false),
            Command::Last => note.scroll_by(f32::MAX, false),
            Command::NextTheme => self.next_theme(),
            Command::Fullscreen => return Effect::ToggleFullscreen,
            Command::Quit => return Effect::Quit,
            Command::Copy => {
                let text = note.selected_text();
                self.copy(text);
            }
            // Escape drops a selection first; then it, like "back",
            // returns to the note this one was reached from, or to the
            // text of the book.
            Command::Cancel if note.text().clear_selection() => {}
            Command::Cancel | Command::Back if note.back() => {}
            Command::Confirm => {
                // As a click on the reference did before there was this
                // page: the note where it stands, and "back" returns.
                let link = note.from();
                self.note_page = None;
                self.session.follow_link(link);
                self.follow_session();
            }
            _ => self.note_page = None,
        }
        Effect::Redraw
    }

    /// Show the note of the reference at a point of the page in place
    /// of the page. `false` if there is no reference there, or its note
    /// cannot be found.
    fn open_note_page(&mut self, x: f32, y: f32) -> bool {
        let Some(link) = self.session.reference_at(x, y) else {
            return false;
        };
        let Some(note) = self.session.note(link) else {
            return false;
        };
        self.show_note_page(note, link);
        true
    }

    /// Show a note on a page of its own; `from` is the reference in the
    /// page of the book that led to it.
    fn show_note_page(&mut self, note: Chapter, from: LinkId) {
        let width = self.session.pages_in_view().next().map_or(1.0, |(rect, _)| rect.w);
        self.note_page = Some(NotePage::new(self.session.excerpt(note, width), from));
        self.note_box = None;
    }

    /// The pointer is at a point of a page of text: bring up the note
    /// of a reference there, keep the one in view while the pointer is
    /// on its reference or on its box, and take it away otherwise.
    /// `true` if what is in view changed.
    fn watch_reference(&mut self, x: f32, y: f32) -> bool {
        // (Not a reference of the page that the box lies over.)
        let under_box = self.note_box.as_ref().is_some_and(|note| note.covers(x, y));
        let reference =
            if self.pages.is_some() || under_box { None } else { self.session.reference_at(x, y) };
        let shown = self.note_box.as_ref().map(NoteBox::link);
        match reference {
            Some(link) if shown == Some(link) => false,
            Some(link) => {
                // Its note comes when the pointer has stayed a moment;
                // another reference's goes at once.
                if self.note_due.map(|(due, _)| due) != Some(link) {
                    self.note_due = Some((link, Instant::now() + NOTE_DELAY));
                }
                self.note_box.take().is_some()
            }
            None => {
                self.note_due = None;
                let kept = self.note_box.as_ref().is_some_and(|note| note.holds(x, y));
                !kept && self.note_box.take().is_some()
            }
        }
    }

    /// The pointer has rested on a reference long enough: its note
    /// comes up in a box, if the pointer is still there and nothing has
    /// come over the page meanwhile. `true` if it did.
    fn show_due_note(&mut self, now: Instant) -> bool {
        let Some((link, _)) = self.note_due.filter(|(_, due)| now >= *due) else {
            return false;
        };
        self.note_due = None;
        let (x, y) = (self.pointer.0 - self.dock(), self.pointer.1);
        if self.covered() || self.popup_open() || self.session.reference_at(x, y) != Some(link) {
            return false;
        }
        let (width, height) = self.session.size();
        let view = (width as f32, height as f32);
        // With two pages in view, the box is in the column of the page
        // the reference is on: the one nearest to the pointer.
        let away = |&(left, wide): &(f32, f32)| (left - x).max(x - (left + wide)).max(0.0);
        let columns = self.session.pages_in_view().map(|(rect, _)| (rect.x, rect.w));
        let column = columns.min_by(|a, b| away(a).total_cmp(&away(b))).unwrap_or((0.0, view.0));
        let text_width = NoteBox::text_width(self.session.settings().font_px, column.1, self.scale);
        let note = self.session.note(link).map(|note| self.session.excerpt(note, text_width));
        self.note_box = note.map(|note| NoteBox::new(link, note, (x, y), view, column, self.scale));
        self.note_box.is_some()
    }

    fn execute_in_drawer(&mut self, command: Command) -> Effect {
        let Some(drawer) = &mut self.drawer else {
            return Effect::None;
        };
        let list = &mut drawer.sidebar;
        let page = list.page_len() as isize;
        let tab = list.tab();
        match command {
            Command::LineDown => list.move_by(1),
            Command::LineUp => list.move_by(-1),
            Command::PageDown => list.move_by(page),
            Command::PageUp => list.move_by(-page),
            Command::Right | Command::Left if tab == Tab::Contents && self.outline.has_branches() => {
                self.fold_selected(command == Command::Right)
            }
            Command::Right => list.move_by(page),
            Command::Left => list.move_by(-page),
            Command::First => list.select(0),
            Command::Last => list.select_last(),
            Command::Confirm => self.open_selected(),
            Command::Delete => self.delete_selected(),
            Command::Export => self.export(),
            // The page being read can be bookmarked from here too.
            Command::Bookmark => {
                let toggled = self.toggle_bookmark();
                let message = if self.check(toggled) { say::PAGE_BOOKMARKED } else { say::BOOKMARK_REMOVED };
                self.notice.get_or_insert_with(|| message.into());
                self.open_drawer(tab, None);
            }
            Command::NextTab => self.open_drawer(tab.next(self.query().is_some()), None),
            Command::Contents => self.toggle_tab(Tab::Contents),
            Command::Bookmarks => self.toggle_tab(Tab::Bookmarks),
            Command::Highlights => self.toggle_tab(Tab::Highlights),
            Command::Results if self.query().is_some() => self.toggle_tab(Tab::Search),
            Command::Sidebar | Command::Cancel | Command::Back => self.close_sidebar(),
            Command::NextTheme => {
                self.next_theme();
                self.refresh_drawer();
            }
            Command::Help => self.help = Some(0),
            Command::Fullscreen => return Effect::ToggleFullscreen,
            Command::Quit => return Effect::Quit,
            _ => return Effect::None,
        }
        Effect::Redraw
    }

    /// Close the sidebar and go where its selected row points.
    fn open_selected(&mut self) {
        let Some(drawer) = self.drawer.take() else {
            return;
        };
        self.focused = None;
        match drawer.entries.get(drawer.sidebar.selected()) {
            Some(Entry::Section(target)) => {
                self.session.go_to(target);
            }
            Some(&Entry::Annotation(id)) => {
                self.session.go_to_annotation(id);
                // Arriving at a highlight shows its note.
                let highlight = self.session.annotations().get(id).is_some_and(|a| !a.is_bookmark());
                self.focused = highlight.then_some(id);
            }
            Some(&Entry::Found(index)) => self.go_to_result(index),
            None => {}
        }
    }

    /// Remove the bookmark or highlight selected in the sidebar.
    fn delete_selected(&mut self) {
        let Some(drawer) = &self.drawer else {
            return;
        };
        if let Some(&Entry::Annotation(id)) = drawer.entries.get(drawer.sidebar.selected()) {
            let removed = self.session.remove_annotation(id);
            self.check(removed);
            if self.focused == Some(id) {
                self.focused = None;
            }
            self.refresh_drawer();
        }
    }

    // ----- Text input ------------------------------------------------------

    /// Whether typed characters should go to [`Reader::insert_text`]
    /// instead of being treated as shortcuts.
    pub fn wants_text(&self) -> bool {
        self.editor.is_some() || self.entry.is_some()
    }

    pub fn insert_text(&mut self, text: &str) -> Effect {
        if let Some((kind, typed)) = &mut self.entry {
            match kind {
                EntryKind::Page => {
                    // In a book of text a share of it can be given too.
                    let share = self.pages.is_none();
                    let part = |ch: &char| ch.is_ascii_digit() || (share && matches!(ch, '.' | ',' | '%'));
                    let room = 7usize.saturating_sub(typed.len());
                    typed.extend(text.chars().filter(part).take(room));
                }
                EntryKind::Search => typed.extend(text.chars().filter(|ch| !ch.is_control())),
            }
            return Effect::Redraw;
        }
        let Some(editor) = &mut self.editor else {
            return Effect::None;
        };
        editor.text.extend(text.chars().filter(|ch| !ch.is_control()));
        Effect::Redraw
    }

    /// Insert a line break into the note.
    pub fn insert_newline(&mut self) -> Effect {
        let Some(editor) = &mut self.editor else {
            return Effect::None;
        };
        editor.text.push('\n');
        Effect::Redraw
    }

    pub fn backspace(&mut self) -> Effect {
        if let Some((_, typed)) = &mut self.entry {
            typed.pop();
            return Effect::Redraw;
        }
        let Some(editor) = &mut self.editor else {
            return Effect::None;
        };
        editor.text.pop();
        Effect::Redraw
    }

    // ----- Pointer ---------------------------------------------------------
    //
    // The window is the page and, when the side panel is docked, the
    // panel to its left. These entry points take what belongs to the
    // panel (and to its edge, which can be dragged) and hand the rest to
    // the page, in the page's own coordinates.

    /// The x of the side panel's right edge, if the panel is open.
    fn sidebar_edge(&self) -> Option<f32> {
        if self.help.is_some() || self.editor.is_some() || self.opener.is_some() {
            return None;
        }
        let open = self.drawer.as_ref().or(self.docked.as_ref())?;
        Some(open.sidebar.width())
    }

    /// Whether a point is on the edge of the side panel (the pointer
    /// then shows that the edge can be dragged).
    pub fn on_sidebar_edge(&self, x: f32) -> bool {
        self.resizing || self.sidebar_edge().is_some_and(|edge| (x - edge).abs() <= 5.0 * self.scale)
    }

    /// Primary button pressed.
    pub fn press(&mut self, x: f32, y: f32) -> Effect {
        if self.on_sidebar_edge(x) {
            self.resizing = true;
            return Effect::None;
        }
        // (While a screen has the whole window, none of it is the panel's.)
        let dock = self.panel_reach();
        self.press_in_dock = x < dock;
        if self.press_in_dock {
            return Effect::None;
        }
        self.press_page(x - dock, y)
    }

    /// Pointer moved with the button held.
    pub fn pointer_moved(&mut self, x: f32, y: f32) -> Effect {
        if self.resizing {
            // The panel is as wide as the pointer is far from the left.
            let most = (self.window.0 as f32 * 0.6 / self.scale).max(sidebar::MIN_WIDTH);
            self.preferences.sidebar_width = (x / self.scale).clamp(sidebar::MIN_WIDTH, most);
            self.apply_dock();
            return Effect::Redraw;
        }
        if self.press_in_dock {
            return Effect::None;
        }
        self.drag_page(x - self.panel_reach(), y)
    }

    /// Primary button released.
    pub fn release(&mut self, x: f32, y: f32) -> Effect {
        if std::mem::take(&mut self.resizing) {
            return Effect::Redraw;
        }
        if std::mem::take(&mut self.press_in_dock) {
            return self.click_in_dock(x, y);
        }
        self.release_page(x - self.panel_reach(), y)
    }

    /// A click on the docked panel: a tab, a row to go to, the pin.
    fn click_in_dock(&mut self, x: f32, y: f32) -> Effect {
        let Some(drawer) = &mut self.docked else {
            return Effect::None;
        };
        match drawer.sidebar.hit(x, y) {
            Hit::Tab(tab) => self.open_drawer(tab, None),
            Hit::Row(row) => {
                drawer.sidebar.select(row);
                let tab = drawer.sidebar.tab();
                // Go there; the panel stays.
                self.drawer = self.docked.take();
                self.open_selected();
                self.follow_session();
                self.open_drawer(tab, None);
            }
            Hit::Fold(row) => self.toggle_fold(row),
            Hit::Pin => self.toggle_pin(),
            _ => return Effect::None,
        }
        Effect::Redraw
    }

    /// Pointer moved, no button held.
    pub fn hover(&mut self, x: f32, y: f32) -> Effect {
        self.pointer = (x, y);
        let dock = self.panel_reach();
        let over_panel = x < dock;
        let panel = self
            .docked
            .as_mut()
            .is_some_and(|drawer| drawer.sidebar.hover(if over_panel { x } else { f32::MAX }, y));
        // Over the panel, the page is told the pointer has left it.
        let page = if over_panel { self.hover_page(-1.0, -1.0) } else { self.hover_page(x - dock, y) };
        if panel {
            Effect::Redraw
        } else {
            page
        }
    }

    /// Whether the pointer is over something clickable.
    pub fn is_clickable(&self, x: f32, y: f32) -> bool {
        let dock = self.panel_reach();
        match &self.docked {
            Some(drawer) if x < self.panel_reach() => {
                matches!(drawer.sidebar.hit(x, y), Hit::Tab(_) | Hit::Row(_) | Hit::Fold(_) | Hit::Pin)
            }
            _ => self.clickable_page(x - dock, y),
        }
    }

    /// Primary button pressed.
    fn press_page(&mut self, x: f32, y: f32) -> Effect {
        self.press = Some((x, y));
        self.dragging = false;
        self.edge = None;
        self.note_due = None;
        // On a note, in its box or on its page, a drag selects its text.
        self.note_press = true;
        let on_box = self.note_box.as_ref().is_some_and(|note| note.covers(x, y));
        if self.note_page.is_some() || on_box {
            let shown = self.note_text().is_some_and(|(text, session)| text.press(session, x, y));
            return if shown { Effect::Redraw } else { Effect::None };
        }
        self.note_press = false;
        self.note_box = None;
        // A press on the page dismisses the bar shown at start-up.
        let dismissed = !self.bar.contains(y) && self.drawer.is_none() && self.bar.hide();
        self.selecting = false;
        // (A press while a menu is open is for the menu, or closes it:
        // what is selected stays, for the menu's choice to act on.)
        let aside = self.covered() || self.bar.contains(y) || self.popup_open();
        if let (Some(paged), Some(source), false) = (self.pages.as_mut(), self.session.book().pages(), aside)
        {
            // On text, a drag selects; beside it, it moves the page.
            let had_selection = paged.clear_selection();
            self.selecting = paged.begin_selection(source, x, y);
            if had_selection {
                return Effect::Redraw;
            }
        } else if !aside && self.pages.is_none() {
            let had_selection = self.session.selection().is_some();
            self.session.begin_selection(x, y);
            if had_selection {
                return Effect::Redraw;
            }
        }
        if dismissed {
            Effect::Redraw
        } else {
            Effect::None
        }
    }

    /// Pointer moved. Extends the selection while the button is held.
    fn drag_page(&mut self, x: f32, y: f32) -> Effect {
        let Some((x0, y0)) = self.press else {
            return Effect::None;
        };
        if self.note_press {
            self.dragging |= (x - x0).abs().max((y - y0).abs()) >= DRAG_THRESHOLD;
            let changed =
                self.dragging && self.note_text().is_some_and(|(text, session)| text.drag(session, x, y));
            return if changed { Effect::Redraw } else { Effect::None };
        }
        if self.covered() || self.popup_open() {
            return Effect::None;
        }
        self.dragging |= (x - x0).abs().max((y - y0).abs()) >= DRAG_THRESHOLD;
        if let (Some(paged), Some(source), true) =
            (self.pages.as_mut(), self.session.book().pages(), self.dragging)
        {
            if self.selecting {
                self.focused = None;
                let changed = paged.extend_selection(source, x, y);
                self.watch_edge(x, y);
                return if changed { Effect::Redraw } else { Effect::None };
            }
            // Fixed pages are moved by dragging, like paper under a hand.
            let moved = !self.bar.contains(y0) && paged.view.scroll_by(x0 - x, y0 - y);
            self.press = Some((x, y));
            if moved {
                self.lead_session();
                return Effect::Redraw;
            }
            return Effect::None;
        }
        if self.dragging && self.pages.is_none() {
            let changed = self.extend_text_selection(x, y);
            self.watch_edge(x, y);
            if changed {
                self.focused = None;
                return Effect::Redraw;
            }
        }
        Effect::None
    }

    /// Extend the selection in a book of text to the pointer; a pointer
    /// outside the text (in a margin, or past the window's edge) counts
    /// as at the nearest place in it.
    fn extend_text_selection(&mut self, x: f32, y: f32) -> bool {
        let area = self.session.text_area();
        let within = |value: f32, from: f32, size: f32| value.clamp(from, (from + size - 1.0).max(from));
        self.session.extend_selection(within(x, area.x, area.w), within(y, area.y, area.h))
    }

    /// While a selection is dragged: note where the pointer is, and
    /// whether it is at (or past) the top or bottom edge of the view -
    /// the text then moves along ([`Reader::tick`]).
    fn watch_edge(&mut self, x: f32, y: f32) {
        self.drag_at = (x, y);
        let (zone, height) = (EDGE_ZONE * self.scale, self.session.size().1 as f32);
        let past = if y < zone {
            Some((false, (zone - y) / zone))
        } else if y >= height - zone {
            Some((true, (y - (height - zone)) / zone))
        } else {
            None
        };
        self.edge = past.map(|(forward, depth)| EdgeScroll {
            forward,
            depth: depth.clamp(0.0, 4.0),
            // Once the text moves, moving the pointer does not hold it up.
            due: self.edge.map_or_else(|| Instant::now() + EDGE_DELAY, |edge| edge.due),
        });
    }

    /// What is due by itself at this moment, done: with a selection held
    /// at an edge of the view, the text moves a step and the selection
    /// takes in what has come under the pointer. Says whether the view
    /// changed.
    pub fn tick(&mut self, now: Instant) -> Effect {
        let note = self.show_due_note(now);
        match self.move_at_edge(now) {
            Effect::None if note => Effect::Redraw,
            effect => effect,
        }
    }

    fn move_at_edge(&mut self, now: Instant) -> Effect {
        let Some(edge) = self.edge.filter(|edge| now >= edge.due) else {
            return Effect::None;
        };
        if self.press.is_none() || self.covered() {
            self.edge = None;
            return Effect::None;
        }
        let (x, y) = self.drag_at;
        let direction = if edge.forward { 1.0 } else { -1.0 };
        let (moved, again) = match (self.pages.as_mut(), self.session.book().pages()) {
            (Some(paged), Some(source)) => {
                let by_pages = paged.view.arrangement().zoom == Zoom::FitPage;
                let moved = if by_pages {
                    paged.view.step(edge.forward, true)
                } else {
                    // Faster, the further out the pointer is.
                    let distance = (4.0 + 14.0 * edge.depth) * self.scale;
                    paged.view.scroll_by(0.0, direction * distance)
                };
                if moved {
                    let height = self.session.size().1 as f32;
                    paged.extend_selection(source, x, y.clamp(0.0, (height - 1.0).max(0.0)));
                }
                (moved, if by_pages { EDGE_PAGE } else { EDGE_FRAME })
            }
            _ => {
                let by_pages = self.session.pages_shown() > 1;
                let moved = self.session.scroll_selecting(edge.forward);
                if moved {
                    self.extend_text_selection(x, y);
                }
                let line = EDGE_LINE.div_f32(1.0 + edge.depth);
                (moved, if by_pages { EDGE_PAGE } else { line })
            }
        };
        if !moved {
            // The end of what can be selected: nothing more is due.
            self.edge = None;
            return Effect::None;
        }
        self.edge = Some(EdgeScroll { due: now + again, ..edge });
        self.lead_session();
        self.notice = None;
        Effect::Redraw
    }

    /// Primary button released: ends a selection drag, or is a click.
    fn release_page(&mut self, x: f32, y: f32) -> Effect {
        if std::mem::take(&mut self.note_press) {
            return self.release_on_note(x, y);
        }
        let pressed = self.press.take().is_some();
        self.edge = None;
        if !std::mem::take(&mut self.dragging) {
            return if pressed { self.click(x, y) } else { Effect::None };
        }
        if self.pages.is_some() {
            return self.selection_made();
        }
        // What was selected is what the middle mouse button pastes.
        let selected = self.session.selected_text();
        if let Some(text) = &selected {
            self.clipboard.copy(text, clipboard::Selection::Primary);
        }
        self.notice = selected.map(|_| say::KEYS_SELECTED.into());
        Effect::Redraw
    }

    /// The text of the note in view, on its page or else in its box,
    /// with the session that reads it.
    fn note_text(&mut self) -> Option<(&mut NoteText, &Session)> {
        let text = match (&mut self.note_page, &mut self.note_box) {
            (Some(page), _) => page.text(),
            (None, Some(note)) => note.text(),
            (None, None) => return None,
        };
        Some((text, &self.session))
    }

    /// A click on a note that is more than a click on its text: on the
    /// page, "Back" and the margins return - to the note this one was
    /// reached from, or to the text of the book; and a reference in a
    /// note, in its box or on its page, shows the note it leads to on
    /// the page. `None` if the click is for the text.
    fn click_on_note(&mut self, x: f32, y: f32) -> Option<Effect> {
        if let Some(page) = &mut self.note_page {
            if page.closes_at(x, y) {
                if !page.back() {
                    self.note_page = None;
                }
                return Some(Effect::Redraw);
            }
            let note = page.note_at(&self.session, x, y)?;
            let excerpt = self.session.excerpt(note, page.text_width());
            page.open(excerpt);
            return Some(Effect::Redraw);
        }
        let in_box = self.note_box.as_ref()?;
        let note = in_box.note_at(&self.session, x, y)?;
        let from = in_box.link();
        self.show_note_page(note, from);
        Some(Effect::Redraw)
    }

    /// The button was released after going down on a note. A drag has
    /// selected text of it, which the middle button now pastes. A click
    /// drops the selection, and the second of two selects a word - the
    /// same in the box and on the page. On the page, a click on "Back"
    /// or beside the note returns to the text.
    fn release_on_note(&mut self, x: f32, y: f32) -> Effect {
        self.press = None;
        let dragged = std::mem::take(&mut self.dragging);
        if !dragged {
            if let Some(effect) = self.click_on_note(x, y) {
                return effect;
            }
        }
        let now = Instant::now();
        let double = !dragged
            && self.last_click.is_some_and(|(at, x0, y0)| {
                now.duration_since(at) < DOUBLE_CLICK && (x - x0).abs().max((y - y0).abs()) < DRAG_THRESHOLD
            });
        if !dragged {
            self.last_click = Some((now, x, y));
        }
        let text = self.note_text().and_then(|(text, session)| {
            if double {
                text.select_word(session, x, y);
            }
            text.selected_text()
        });
        if let Some(text) = &text {
            self.clipboard.copy(text, clipboard::Selection::Primary);
            self.notice = Some(say::KEYS_COPY.into());
        }
        Effect::Redraw
    }

    /// Text on a fixed page has just been selected: offer what can be
    /// done with it, and let the middle mouse button paste it elsewhere.
    fn selection_made(&mut self) -> Effect {
        let text = match (self.pages.as_mut(), self.session.book().pages()) {
            (Some(paged), Some(source)) => paged.selected_text(source),
            _ => None,
        };
        let Some(text) = text else {
            return Effect::None;
        };
        self.clipboard.copy(&text, clipboard::Selection::Primary);
        self.notice = Some(say::KEYS_SELECTED.into());
        Effect::Redraw
    }

    /// A click on a fixed page: a link, a highlight, a word (clicked
    /// twice).
    fn click_on_page(&mut self, x: f32, y: f32) -> Effect {
        let now = Instant::now();
        let double = self.last_click.is_some_and(|(at, x0, y0)| {
            now.duration_since(at) < DOUBLE_CLICK && (x - x0).abs().max((y - y0).abs()) < DRAG_THRESHOLD
        });
        self.last_click = Some((now, x, y));
        let (Some(paged), Some(source)) = (self.pages.as_mut(), self.session.book().pages()) else {
            return Effect::None;
        };
        let had_selection = paged.clear_selection();
        match paged.link_at(source, x, y) {
            Some(PageAim::Page(page)) => {
                let target = source.locator(page);
                self.session.go_to_locator(target);
                return Effect::Redraw;
            }
            // Never opened automatically: the reader stays offline.
            Some(PageAim::Url(url)) => {
                self.notice = Some(say::external_link(url));
                return Effect::Redraw;
            }
            None => {}
        }
        if double && paged.select_word(source, x, y) {
            return self.selection_made();
        }
        let was_focused = self.focused.take().is_some();
        let hit = self.highlight_at(x, y);
        if hit.is_some() || was_focused || had_selection {
            self.focused = hit;
            return Effect::Redraw;
        }
        Effect::None
    }

    /// A click on one of the bands at the side edges: the next page (or
    /// pair of pages), or the one before.
    fn turn_page(&mut self, forward: bool) -> Effect {
        self.focused = None;
        match self.pages.as_mut() {
            Some(paged) => {
                paged.clear_selection();
                paged.view.step(forward, true);
                self.lead_session();
            }
            None => {
                self.session.clear_selection();
                if forward {
                    self.session.next_page();
                } else {
                    self.session.prev_page();
                }
            }
        }
        Effect::Redraw
    }

    fn click(&mut self, x: f32, y: f32) -> Effect {
        let effect = self.click_at(x, y);
        self.follow_session();
        effect
    }

    fn click_at(&mut self, x: f32, y: f32) -> Effect {
        self.notice = None;
        if self.editor.is_some() {
            return Effect::None;
        }
        if let Some(opener) = &mut self.opener {
            // A click on a row goes where it leads.
            return match opener.hit(x, y) {
                Some(row) => {
                    opener.select(row);
                    self.enter_opener()
                }
                None => Effect::None,
            };
        }
        if self.help.take().is_some() || self.note_page.take().is_some() {
            return Effect::Redraw;
        }
        if let Some(drawer) = &mut self.drawer {
            match drawer.sidebar.hit(x, y) {
                Hit::Tab(tab) => self.open_drawer(tab, None),
                Hit::Row(row) => {
                    drawer.sidebar.select(row);
                    self.open_selected();
                }
                Hit::Fold(row) => self.toggle_fold(row),
                Hit::Pin => self.toggle_pin(),
                Hit::Background | Hit::Edge => return Effect::None,
                Hit::Outside => self.close_sidebar(),
            }
            return Effect::Redraw;
        }
        if let Some(menu) = self.menu.take() {
            // A click on a choice makes it; anywhere else closes the menu.
            return match menu.hit(x, y) {
                MenuHit::Item(item) => menu.command(item).map_or(Effect::Redraw, |command| self.run(command)),
                MenuHit::Inside => {
                    self.menu = Some(menu);
                    Effect::None
                }
                MenuHit::Outside => self.click_beside(BarButton::Menu, x, y),
            };
        }
        if let Some(look) = &self.look {
            return match look.hit(x, y) {
                LookHit::Choice(setting, choice) => match look.command(setting, choice) {
                    Some(command) => self.run(command),
                    None => Effect::None,
                },
                LookHit::Inside => Effect::None,
                LookHit::Outside => {
                    self.look = None;
                    self.click_beside(BarButton::Appearance, x, y)
                }
            };
        }
        if let Some(at) = self.progress.pointed() {
            // A click on the progress line goes to that place; "back"
            // returns from it.
            match (&self.pages, self.session.book().pages()) {
                (Some(paged), Some(source)) => {
                    let count = paged.view.page_count();
                    let page = ((at * count as f32) as usize).min(count.saturating_sub(1));
                    let target = source.locator(page);
                    self.session.go_to_locator(target);
                }
                _ => drop(self.session.go_to_fraction(at)),
            }
            self.focused = None;
            return Effect::Redraw;
        }
        if self.bar.contains(y) {
            return match self.bar.button_at(x, y) {
                Some(button) => self.run(button.command()),
                None => Effect::None,
            };
        }
        if let Some(forward) = self.turner.aimed() {
            return self.turn_page(forward);
        }
        if self.pages.is_some() {
            return self.click_on_page(x, y);
        }
        let now = Instant::now();
        let double = self.last_click.is_some_and(|(at, x0, y0)| {
            now.duration_since(at) < DOUBLE_CLICK && (x - x0).abs().max((y - y0).abs()) < DRAG_THRESHOLD
        });
        self.last_click = Some((now, x, y));
        self.session.clear_selection();
        // A reference shows its note on a page of its own, and the
        // place in the text is kept.
        if self.open_note_page(x, y) {
            return Effect::Redraw;
        }
        // Clicked twice, a word is selected.
        if double && self.session.select_word(x, y) {
            if let Some(text) = self.session.selected_text() {
                self.clipboard.copy(&text, clipboard::Selection::Primary);
            }
            self.focused = None;
            self.notice = Some(say::KEYS_SELECTED.into());
            return Effect::Redraw;
        }
        let was_focused = self.focused.take().is_some();
        match self.session.activate(x, y) {
            Activation::Navigated => {}
            // Never opened automatically: the reader stays offline.
            Activation::External(url) => self.notice = Some(say::external_link(url)),
            Activation::Nothing => {
                if let Some(annotation) = self.session.annotation_at(x, y) {
                    self.focused = Some(annotation.id);
                } else if !was_focused {
                    return Effect::None;
                }
            }
        }
        Effect::Redraw
    }

    /// A click beside an open menu or panel closes it, and does no more
    /// - unless it is on another button of the bar.
    fn click_beside(&mut self, own: BarButton, x: f32, y: f32) -> Effect {
        match self.bar.button_at(x, y) {
            Some(button) if button != own => self.run(button.command()),
            _ => Effect::Redraw,
        }
    }

    /// The wheel (or a two-finger swipe) moved by `notches`, positive
    /// towards the end of the book; fractions come from touchpads and
    /// high-resolution wheels.
    ///
    /// A book of text scrolls a line per notch, with one page in view
    /// or two, and lists move a few rows per notch. Fixed pages shown
    /// whole turn with a full notch, and what is left of a faster spin
    /// or swipe is dropped: a page is too big a step to follow the
    /// wheel one-to-one.
    pub fn wheel(&mut self, notches: f32, now: Instant) -> Effect {
        // (The panel as wide as it is drawn, which is not always as wide
        // as it was last made.)
        let reach = self.panel_reach();
        let wheel = &mut self.wheel;
        // A new gesture starts after a pause or a change of direction.
        let stale = wheel.last_event.is_some_and(|last| now.duration_since(last) > WHEEL_GESTURE_GAP);
        if stale || wheel.pending * notches < 0.0 {
            wheel.pending = 0.0;
        }
        wheel.last_event = Some(now);
        wheel.pending += notches;
        if let Some(drawer) = self.docked.as_mut().filter(|_| self.pointer.0 < reach) {
            let rows = wheel.pending.trunc();
            wheel.pending -= rows;
            drawer.sidebar.scroll_by((rows * WHEEL_LINES) as isize);
            return if rows != 0.0 { Effect::Redraw } else { Effect::None };
        }

        if let Some(opener) = &mut self.opener {
            let rows = wheel.pending.trunc();
            wheel.pending -= rows;
            opener.scroll_by((rows * WHEEL_LINES) as isize);
            return if rows != 0.0 { Effect::Redraw } else { Effect::None };
        }

        // A note in its box by the pointer moves, not the page under it.
        let (x, y) = (self.pointer.0 - reach, self.pointer.1);
        if let Some(note) = self.note_box.as_mut().filter(|note| note.holds(x, y)) {
            let rows = wheel.pending.trunc();
            wheel.pending -= rows;
            let line = self.session.settings().font_px * self.session.settings().line_height;
            let moved = note.text().scroll_by(rows * WHEEL_TEXT_LINES * line);
            return if moved { Effect::Redraw } else { Effect::None };
        }
        self.note_box = None;
        // The page is to be read on: what hangs over it goes.
        (self.menu, self.look) = (None, None);

        let forward = wheel.pending > 0.0;
        let (down, up) = (Command::LineDown, Command::LineUp);
        if self.drawer.is_some() || self.help.is_some() || self.note_page.is_some() {
            let rows = wheel.pending.abs().floor();
            wheel.pending -= rows.copysign(wheel.pending);
            let mut effect = Effect::None;
            for _ in 0..rows.min(WHEEL_MAX_ROWS) as usize {
                effect = self.execute(if forward { down } else { up });
            }
            return effect;
        }
        let scrolling = |paged: &&mut Paged| paged.view.arrangement().zoom != Zoom::FitPage;
        if let Some(view) = self.pages.as_mut().filter(scrolling).map(|paged| &mut paged.view) {
            // Fixed pages follow the wheel smoothly.
            let distance = wheel.pending * WHEEL_LINES * 48.0 * self.scale;
            wheel.pending = 0.0;
            let moved = view.scroll_by(0.0, distance);
            let hidden = self.bar.hide();
            self.notice = None;
            self.lead_session();
            return if moved || hidden { Effect::Redraw } else { Effect::None };
        }
        if self.pages.is_none() {
            let notches = wheel.pending.abs().floor();
            if notches < 1.0 {
                return Effect::None;
            }
            wheel.pending -= notches.copysign(wheel.pending);
            let lines = (notches.min(WHEEL_MAX_ROWS) * WHEEL_TEXT_LINES) as i32;
            self.bar.hide();
            self.notice = None;
            self.turn(|session| session.scroll_lines(if forward { lines } else { -lines }));
            return Effect::Redraw;
        }
        let rested = wheel.last_turn.is_none_or(|last| now.duration_since(last) >= WHEEL_PAGE_INTERVAL);
        if wheel.pending.abs() < 1.0 || !rested {
            // Movement during the rest after a turn does not add up to
            // the next one.
            if !rested {
                wheel.pending = 0.0;
            }
            return Effect::None;
        }
        wheel.pending = 0.0;
        wheel.last_turn = Some(now);
        self.execute(if forward { down } else { up })
    }

    /// The wheel moved with Ctrl held: zoom fixed pages.
    pub fn zoom_wheel(&mut self, notches: f32) -> Effect {
        let Some(view) = self.pages.as_mut().filter(|_| notches != 0.0).map(|paged| &mut paged.view) else {
            return Effect::None;
        };
        view.zoom_by(1.1f32.powf(-notches.clamp(-4.0, 4.0)));
        self.preferences.zoom = view.arrangement().zoom;
        self.notice = Some(say::zoom_is(percent(view)));
        self.lead_session();
        Effect::Redraw
    }

    /// Whether the pointer is over something clickable.
    fn clickable_page(&self, x: f32, y: f32) -> bool {
        if let Some(note) = &self.note_page {
            return note.on_back(x, y) || note.note_at(&self.session, x, y).is_some();
        }
        if let Some(note) = self.note_box.as_ref().filter(|note| note.covers(x, y)) {
            return note.note_at(&self.session, x, y).is_some();
        }
        if let Some(opener) = &self.opener {
            return opener.hit(x, y).is_some();
        }
        if self.editor.is_some() || self.help.is_some() {
            return false;
        }
        match &self.drawer {
            Some(drawer) => {
                matches!(drawer.sidebar.hit(x, y), Hit::Tab(_) | Hit::Row(_) | Hit::Fold(_) | Hit::Pin)
            }
            None if self.menu.as_ref().is_some_and(|menu| matches!(menu.hit(x, y), MenuHit::Item(_))) => true,
            None if self.look.as_ref().is_some_and(|look| look.hit(x, y) != LookHit::Outside) => {
                matches!(self.look.as_ref().map(|look| look.hit(x, y)), Some(LookHit::Choice(..)))
            }
            None if self.progress.pointed().is_some() || self.turner.aimed().is_some() => true,
            None if self.bar.contains(y) => self.bar.button_at(x, y).is_some(),
            None => match (&self.pages, self.session.book().pages()) {
                (Some(paged), Some(source)) => paged.link_at(source, x, y).is_some(),
                _ => self.session.link_at(x, y).is_some() || self.session.annotation_at(x, y).is_some(),
            },
        }
    }

    /// The pointer moved with no button held: the top bar comes and goes,
    /// and what is under the pointer lights up. Asks for a redraw only
    /// when something visibly changed, so moving the mouse over the page
    /// costs nothing.
    fn hover_page(&mut self, x: f32, y: f32) -> Effect {
        if let Some(opener) = &mut self.opener {
            return if opener.hover(x, y) { Effect::Redraw } else { Effect::None };
        }
        if self.editor.is_some() || self.help.is_some() || self.note_page.is_some() {
            return Effect::None;
        }
        let changed = match &mut self.drawer {
            Some(drawer) => drawer.sidebar.hover(x, y) | self.turner.leave() | self.note_box.take().is_some(),
            // Both are told, so that each can step back for the other.
            None => {
                let over_menu = self.menu.as_mut().is_some_and(|menu| menu.hover(x, y));
                let over_look = self.look.as_mut().is_some_and(|look| look.hover(x, y));
                let chrome = over_menu
                    | over_look
                    | self.bar.pointer(x, y, Instant::now())
                    | self.progress.pointer(x, y);
                // The arrows keep out of the way of what is drawn over
                // the page.
                let taken = self.popup_open() || self.bar.contains(y) || self.progress.pointed().is_some();
                let notes = if taken { self.note_box.take().is_some() } else { self.watch_reference(x, y) };
                // (A box by the edge has the pointer, not the band under it.)
                let boxed = self.note_box.as_ref().is_some_and(|note| note.holds(x, y));
                let bands = if taken || boxed { self.turner.leave() } else { self.turner.pointer(x, y) };
                chrome | notes | bands
            }
        };
        if changed {
            Effect::Redraw
        } else {
            Effect::None
        }
    }

    /// The pointer left the window.
    pub fn pointer_left(&mut self) -> Effect {
        let hovering = self.drawer.as_mut().is_some_and(|drawer| drawer.sidebar.hover(f32::MAX, 0.0));
        let gone = self.note_box.take().is_some();
        if self.bar.hide() | self.progress.leave() | self.turner.leave() | gone || hovering {
            Effect::Redraw
        } else {
            Effect::None
        }
    }

    /// When the view will next change by itself (the page number in
    /// the corner going away), if it will.
    pub fn next_wake(&self) -> Option<Instant> {
        // The page number in the corner going away; a button's name
        // coming up - on the bar, which is not there under the panel or
        // the help.
        let covered = self.drawer.is_some() || self.help.is_some() || self.opener.is_some();
        let naming = if covered { None } else { self.bar.tooltip_due() };
        // And the text moving on under a selection held at an edge.
        let moving = self.edge.map(|edge| edge.due);
        // And the note of a reference the pointer rests on, coming up.
        let note = self.note_due.map(|(_, due)| due);
        // And the pages of a book of text being counted.
        let counting = (self.pages.is_none() && !self.session.pages_counted()).then_some(self.count_due);
        [self.indicator.1, naming, moving, note, counting].into_iter().flatten().min()
    }

    /// Use a quiet moment: draw the page that will be wanted next.
    /// `true` if something was done (and more may be left to do).
    pub fn idle(&mut self) -> bool {
        // What the reader is waiting for comes first.
        if self.list_more() {
            return true;
        }
        if self.pages.is_none() {
            return self.count_pages();
        }
        if self.covered() {
            return false;
        }
        let theme = self.session.settings().theme;
        let (Some(paged), Some(source)) = (&mut self.pages, self.session.book().pages()) else {
            return false;
        };
        // First finish deciding how the pages are trimmed: a page drawn
        // ahead before that might have to be drawn again.
        if paged.view.measuring() {
            if paged.view.measure_more(source) {
                self.repaint = true;
            }
            return true;
        }
        paged.view.draw_ahead(source, &theme)
    }

    /// Count the pages of one more chapter of a book of text, if its
    /// layout has come to rest. Once all are known the numbers on screen
    /// are brought up to date.
    fn count_pages(&mut self) -> bool {
        if self.session.pages_counted() || Instant::now() < self.count_due {
            return false;
        }
        self.session.count_pages();
        if self.session.pages_counted() {
            self.refresh_drawer();
            self.repaint = true;
        }
        true
    }

    /// Whether quiet-moment work changed what is on screen, once.
    pub fn take_repaint(&mut self) -> bool {
        std::mem::take(&mut self.repaint)
    }

    /// Show the top bar until the pointer or a key dismisses it.
    pub fn show_bar(&mut self) {
        self.bar.show();
    }

    /// Whether the sidebar, the help screen or the note editor is over the page.
    fn covered(&self) -> bool {
        self.drawer.is_some()
            || self.editor.is_some()
            || self.help.is_some()
            || self.note_page.is_some()
            || self.opener.is_some()
    }

    /// How much of a view `width` pixels wide is empty to the left and
    /// to the right of what is read: the margins of the text, or what
    /// the pages in view leave free.
    fn side_margins(&self, width: f32) -> (f32, f32) {
        let (left, right) = match &self.pages {
            Some(paged) => {
                let frames = paged.view.visible();
                let left = frames.iter().map(|frame| frame.x).fold(f32::MAX, f32::min);
                let right = frames.iter().map(|frame| frame.x + frame.width).fold(f32::MIN, f32::max);
                (left, right)
            }
            None => {
                let area = self.session.text_area();
                (area.x, area.x + area.w)
            }
        };
        if left > right {
            return (0.0, 0.0);
        }
        (left.max(0.0), (width - right).max(0.0))
    }

    // ----- Painting --------------------------------------------------------

    pub fn paint(&mut self, canvas: &mut Canvas<'_>) {
        let dock = self.panel_reach();
        if dock <= 0.0 {
            return self.paint_page(canvas);
        }
        // The page is drawn into a buffer of its own size and set to
        // the right of the panel.
        let (width, height) = self.session.size();
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.resize(width as usize * height as usize, 0);
        if let Some(mut page) = Canvas::new(&mut scratch, width, height) {
            self.paint_page(&mut page);
        }
        canvas.blit(&scratch, width, dock as i32, 0);
        self.scratch = scratch;
        let theme = self.session.settings().theme;
        let fonts = Rc::clone(&self.fonts);
        if let Some(drawer) = &mut self.docked {
            drawer.sidebar.draw(canvas, &*fonts, &theme, self.scale, dock, true);
        }
    }

    fn paint_page(&mut self, canvas: &mut Canvas<'_>) {
        let theme = self.session.settings().theme;
        let fonts = Rc::clone(&self.fonts);
        // The page number in the corner has had its time, whatever is
        // over the page meanwhile: a time that has passed is not left
        // standing, to be woken up for again and again.
        if self.indicator.1.is_some_and(|until| Instant::now() >= until) {
            self.indicator.1 = None;
        }
        if let Some(opener) = &mut self.opener {
            opener.draw(canvas, &*fonts, &theme, self.scale);
            return;
        }
        if let Some(scroll) = &mut self.help {
            draw_help(canvas, &*fonts, &theme, self.scale, HELP, scroll);
            return;
        }
        if let Some(note) = &mut self.note_page {
            note.draw(canvas, &mut self.session, &*fonts, &theme, self.scale);
            return;
        }
        let (width, height) = (canvas.width() as f32, canvas.height() as f32);
        let prompt = self.prompt();
        let searching = self.search_words();
        let highlights: Vec<(Stretch, Color)> =
            self.page_highlights(&theme).into_iter().map(|(_, stretch, color)| (stretch, color)).collect();
        // What the bar's worded buttons say, and how far the reader is.
        let mut page_words: Option<String> = None;
        let progress;
        let pointed = self.progress.pointed();
        let pointed_title = pointed.and_then(|at| self.progress.title_at(at)).map(str::to_owned);
        let column = match (&mut self.pages, self.session.book().pages()) {
            (Some(paged), Some(source)) => {
                paged.view.paint(canvas, source, &theme);
                paged.paint_marks(canvas, source, &theme, &highlights);
                let view = &paged.view;
                let in_view = view.pages_in_view();
                let (first, last) = in_view;
                let pages = BookPages { first, last, count: view.page_count(), exact: true }.to_string();
                // After a page turn its number shows in the corner for
                // a moment; it is always on the bar.
                let now = Instant::now();
                if self.indicator.0 != Some(in_view) {
                    let first_look = self.indicator.0.is_none();
                    self.indicator = (Some(in_view), (!first_look).then(|| now + INDICATOR_TIME));
                }
                if self.indicator.1.is_some_and(|until| now >= until) {
                    self.indicator.1 = None;
                }
                page_words = Some(pages.clone());
                progress = (in_view.1 + 1) as f32 / view.page_count().max(1) as f32;
                // Pointing at the progress line says what is there.
                let pointing = pointed.map(|at| {
                    let page = ((at * view.page_count() as f32) as usize).min(view.page_count() - 1) + 1;
                    say::title_and_page(pointed_title.as_deref().unwrap_or_default(), page)
                });
                // The pages have the whole window. A status line is laid
                // over them only when there is something to say.
                if self.notice.is_some() || prompt.is_some() || pointing.is_some() || searching.is_some() {
                    let right = format!("{pages}  ·  {}", say::percent_is(percent(view)));
                    let left = prompt
                        .clone()
                        .or(pointing)
                        .or_else(|| self.notice.clone())
                        .or(searching)
                        .unwrap_or_default();
                    // Above the progress line, raised or not.
                    let strip = (26.0 * self.scale).round();
                    let lift = if pointed.is_some() { 14.0 * self.scale } else { 4.0 * self.scale };
                    let height = height - lift.round();
                    canvas.fill_rect(0, (height - strip) as i32, width as u32, strip as u32, surface(&theme));
                    let column = (12.0 * self.scale, width - 24.0 * self.scale);
                    let baseline = height - strip * 0.32;
                    draw_status(canvas, &*fonts, &theme, self.scale, column, baseline, &left, &right);
                } else if self.indicator.1.is_some() && !self.bar.is_shown() {
                    let px = 12.5 * self.scale;
                    let (w, h) =
                        (fonts.text_width(UI_FONT, px, &pages) + 16.0 * self.scale, 22.0 * self.scale);
                    let (x, y) = (width - w - 10.0 * self.scale, height - h - 10.0 * self.scale);
                    let round = 6.0 * self.scale;
                    fill_shape(canvas, (x, y), (w, h), surface(&theme), |px, py| {
                        in_rounded_rect(px, py, (0.0, 0.0, w, h), round)
                    });
                    let baseline = y + h * 0.7;
                    draw_text(
                        canvas,
                        &*fonts,
                        UI_FONT,
                        px,
                        x + 8.0 * self.scale,
                        baseline,
                        &pages,
                        theme.muted,
                    );
                }
                // Sheets over the pages keep a little off the window's edge.
                (12.0 * self.scale, width - 24.0 * self.scale)
            }
            _ => {
                self.session.paint(canvas);
                let area = self.session.text_area();
                let info = self.session.page_info();
                let right = self.session.book_pages().to_string();
                progress = info.progress;
                let pointing = pointed.map(|at| {
                    let page = self.session.book_page_at(at) + 1;
                    say::title_and_page(pointed_title.as_deref().unwrap_or_default(), page)
                });
                let left = prompt
                    .clone()
                    .or(pointing)
                    .or_else(|| self.notice.clone())
                    .or(searching)
                    .unwrap_or_else(|| self.section_title());
                let baseline = height - self.session.settings().margin_bottom * 0.42;
                draw_status(canvas, &*fonts, &theme, self.scale, (area.x, area.w), baseline, &left, &right);
                (area.x, area.w)
            }
        };
        // A ribbon at the top of the page marks a bookmarked page.
        let bookmarked = self.bookmarked();
        if bookmarked {
            let (w, h) = (11.0 * self.scale, 24.0 * self.scale);
            let corner = ((column.0 + column.1 - w - 4.0 * self.scale).round(), 0.0);
            fill_shape(canvas, corner, (w, h), theme.link, |x, y| {
                in_ribbon(x, y, (0.0, -1.0, w, h), 5.0 * self.scale)
            });
        }

        // The note card: being edited, or shown for the focused highlight.
        let shown = self.editor.as_ref().map(|editor| editor.id).or(self.focused);
        if let Some(annotation) = shown.and_then(|id| self.session.annotations().get(id)) {
            let editing = self.editor.as_ref().map(|editor| editor.text.as_str());
            let sheet = Sheet {
                accent: theme.highlights[annotation.color.index()],
                quote: &annotation.quote,
                body: editing.unwrap_or(&annotation.note),
                editing: editing.is_some(),
                hint: match editing {
                    Some(_) => say::KEYS_WRITING.text(),
                    None => say::KEYS_HIGHLIGHT.text(),
                },
            };
            draw_sheet(canvas, &*fonts, &theme, self.scale, column, &sheet);
        }

        match &mut self.drawer {
            Some(drawer) => {
                let width = (self.preferences.sidebar_width * self.scale).round();
                drawer.sidebar.draw(canvas, &*fonts, &theme, self.scale, width, false);
            }
            None => {
                self.progress.draw(canvas, &theme, self.scale, progress);
                let margins = self.side_margins(canvas.width() as f32);
                self.turner.draw(canvas, &theme, self.scale, margins);
                let title = self.title();
                // Text has its page number under it; the bar says the section.
                let place = match page_words {
                    Some(pages) => pages,
                    None if self.bar.is_shown() => self.section_title(),
                    None => String::new(),
                };
                let place = if place == title { "" } else { &place };
                let pressed = match (&self.look, &self.menu) {
                    (Some(_), _) => Some(BarButton::Appearance),
                    (None, Some(menu)) if menu.hangs() => Some(BarButton::Menu),
                    _ => None,
                };
                let state = BarState { title: &title, place, bookmarked, pressed };
                if self.popup_open() {
                    self.bar.hold_tooltip();
                }
                self.bar.draw(canvas, &*fonts, &theme, self.scale, &state, Instant::now());
                if let Some(menu) = &mut self.menu {
                    menu.draw(canvas, &*fonts, &theme, self.scale);
                }
                let under = self.under_bar();
                if let Some(look) = &mut self.look {
                    look.draw(canvas, &*fonts, &theme, self.scale, under);
                }
                if let Some(note) = &self.note_box {
                    note.draw(canvas, &mut self.session, &theme);
                }
            }
        }
    }

    /// Title of the contents entry being read, or of the book.
    fn section_title(&self) -> String {
        self.session.section_title().map_or_else(|| self.title(), str::to_owned)
    }
}

/// Where the book's chapters and parts begin, for the progress line:
/// the first two levels of its table of contents.
fn chapter_marks(session: &Session) -> Vec<Mark> {
    let pages = session.book().pages();
    let mut marks = Vec::new();
    TocEntry::walk(session.toc(), &mut |depth, entry| {
        let at = match pages {
            // Fixed pages: the page the entry leads to ("page-12").
            Some(source) => {
                let named = entry.target.anchor.as_deref().and_then(|anchor| anchor.strip_prefix("page-"));
                let page = named.and_then(|number| number.parse::<usize>().ok()).map_or_else(
                    || source.page_at(&Locator::chapter_start(entry.target.chapter)),
                    |n| n.saturating_sub(1),
                );
                page as f32 / source.page_count().max(1) as f32
            }
            None => session.chapter_fraction(entry.target.chapter),
        };
        marks.push(Mark { at, depth, title: entry.title.clone() });
    });
    marks
}

/// How large fixed pages are shown, in percent of their size on paper.
fn percent(view: &PageView) -> i32 {
    (view.zoom_factor() * 100.0).round() as i32
}

#[cfg(test)]
mod tests {
    use cogitata_bundled_fonts::BundledFonts;
    use cogitata_fonts::{FontNames, FontSet};
    use cogitata_model::{BookError, BookSource, Chapter, Metadata, PageSource};

    use super::*;

    /// A book of blank fixed pages, 600 x 800 points, with an entry in
    /// its contents for every page.
    struct Sheets {
        metadata: Metadata,
        toc: Vec<TocEntry>,
        pages: usize,
        /// All pages are in one chapter, not each in its own.
        together: bool,
    }

    impl Sheets {
        fn new(pages: usize) -> Self {
            let entry = |page| TocEntry {
                title: format!("Section {}", page + 1),
                target: Target { chapter: page, anchor: None },
                children: Vec::new(),
            };
            Self {
                metadata: Metadata::default(),
                toc: (0..pages).map(entry).collect(),
                pages,
                together: false,
            }
        }
    }

    impl BookSource for Sheets {
        fn metadata(&self) -> &Metadata {
            &self.metadata
        }
        fn toc(&self) -> &[TocEntry] {
            &self.toc
        }
        fn chapter_count(&self) -> usize {
            if self.together {
                1
            } else {
                self.pages
            }
        }
        fn chapter(&self, _: usize) -> cogitata_model::Result<Chapter> {
            let blocks =
                if self.together { vec![cogitata_model::Block::Rule; self.pages] } else { Vec::new() };
            Ok(Chapter { blocks, ..Chapter::default() })
        }
        fn chapter_weight(&self, _: usize) -> u64 {
            1
        }
        fn resource(&self, path: &str) -> cogitata_model::Result<Vec<u8>> {
            Err(BookError::NotFound(path.to_owned()))
        }
        fn pages(&self) -> Option<&dyn PageSource> {
            Some(self)
        }
    }

    impl PageSource for Sheets {
        fn page_count(&self) -> usize {
            self.pages
        }
        fn page_size(&self, _: usize) -> Option<(f32, f32)> {
            Some((600.0, 800.0))
        }
        fn draw_page(&self, _: usize, width: u32, height: u32) -> Option<Vec<u8>> {
            Some(vec![255; width as usize * height as usize * 3])
        }
        /// Twenty lines a page, 30 points apart from 100 down.
        fn page_text(&self, page: usize) -> Vec<cogitata_model::PageRun> {
            let line = |line: usize| {
                let text = format!("page {} line {line}", page + 1);
                cogitata_model::PageRun {
                    x: 50.0,
                    y: 100.0 + 30.0 * line as f32,
                    width: 8.0 * text.len() as f32,
                    height: 20.0,
                    text,
                    offsets: Vec::new(),
                }
            };
            (0..20).map(line).collect()
        }
        fn locator(&self, page: usize) -> Locator {
            if self.together {
                let position = Position { block: page as u32, ..Position::default() };
                return Locator { chapter: 0, position };
            }
            Locator::chapter_start(page)
        }
        fn page_at(&self, locator: &Locator) -> usize {
            locator.chapter + locator.position.block as usize
        }
    }

    /// A book of text: one chapter of 300 short paragraphs.
    struct Prose(Metadata);

    impl BookSource for Prose {
        fn metadata(&self) -> &Metadata {
            &self.0
        }
        fn toc(&self) -> &[TocEntry] {
            &[]
        }
        fn chapter_count(&self) -> usize {
            1
        }
        fn chapter(&self, _: usize) -> cogitata_model::Result<Chapter> {
            use cogitata_model::{Block, BlockStyle, Inline, Paragraph, TextRun, TextStyle};
            let paragraph = |number: usize| {
                let run =
                    TextRun { text: format!("Paragraph {number}."), style: TextStyle::default(), link: None };
                Block::Paragraph(Paragraph { style: BlockStyle::default(), inlines: vec![Inline::Text(run)] })
            };
            Ok(Chapter { blocks: (0..300).map(paragraph).collect(), links: Vec::new() })
        }
        fn chapter_weight(&self, _: usize) -> u64 {
            3_000
        }
        fn resource(&self, path: &str) -> cogitata_model::Result<Vec<u8>> {
            Err(BookError::NotFound(path.to_owned()))
        }
    }

    /// A book of text with notes: a chapter with two references in one
    /// paragraph, after so many others, and a chapter of the notes - the
    /// first of them long, the second a line.
    struct Noted(Metadata, usize);

    impl BookSource for Noted {
        fn metadata(&self) -> &Metadata {
            &self.0
        }
        fn toc(&self) -> &[TocEntry] {
            &[]
        }
        fn chapter_count(&self) -> usize {
            2
        }
        fn chapter(&self, index: usize) -> cogitata_model::Result<Chapter> {
            use cogitata_model::{Block, BlockStyle, Inline, LinkId, LinkTarget, Paragraph, Target, TextRun};
            let text = |text: &str, link: Option<u32>| {
                Inline::Text(TextRun { text: text.into(), style: Default::default(), link: link.map(LinkId) })
            };
            let block =
                |inlines: Vec<Inline>| Block::Paragraph(Paragraph { style: BlockStyle::default(), inlines });
            let to = |anchor: &str| LinkTarget::Internal(Target { chapter: 1, anchor: Some(anchor.into()) });
            let links = vec![to("n1"), to("n2")];
            let mut blocks = Vec::new();
            if index == 0 {
                blocks.extend((0..self.1).map(|n| block(vec![text(&format!("Before, {n}."), None)])));
                blocks.push(block(vec![text("1", Some(0)), text(" and ", None), text("2", Some(1))]));
                blocks.extend((0..40).map(|n| block(vec![text(&format!("Reading matter {n}."), None)])));
            } else {
                blocks.push(block(vec![
                    Inline::Anchor("n1".into()),
                    text("1", None),
                    text(" A long note.", None),
                ]));
                blocks.extend((0..30).map(|n| block(vec![text(&format!("It goes on, {n}."), None)])));
                blocks.push(block(vec![
                    Inline::Anchor("n2".into()),
                    text("2", None),
                    // It refers to the first.
                    text(" A short one, see ", None),
                    text("1", Some(0)),
                ]));
            }
            Ok(Chapter { blocks, links })
        }
        fn chapter_weight(&self, _: usize) -> u64 {
            1
        }
        fn resource(&self, path: &str) -> cogitata_model::Result<Vec<u8>> {
            Err(BookError::NotFound(path.to_owned()))
        }
    }

    /// Where on the page the references are, left to right.
    fn references(reader: &Reader) -> Vec<(f32, f32)> {
        let area = reader.session.text_area();
        let mut found: Vec<(cogitata_model::LinkId, f32, f32)> = Vec::new();
        for y in (0..area.h as u32).step_by(6).map(|y| area.y + y as f32 + 0.5) {
            for x in (0..reader.session.size().0).map(|x| x as f32 + 0.5) {
                if let Some(link) = reader.session.reference_at(x, y) {
                    if found.iter().all(|(known, ..)| *known != link) {
                        found.push((link, x + 1.0, y + 2.0));
                    }
                }
            }
        }
        found.into_iter().map(|(_, x, y)| (x, y)).collect()
    }

    #[test]
    fn a_reference_shows_its_note_in_a_box_under_the_pointer() {
        let mut reader =
            reader_of(Box::new(Noted(Metadata::default(), 0)), Zoom::FitPage, PageMode::One, 320.0, false);
        paint(&mut reader);
        let spots = references(&reader);
        assert_eq!(spots.len(), 2);
        let (long, short) = (spots[0], spots[1]);
        // Nothing until the pointer is on a reference.
        assert_eq!(reader.hover(long.0 + 200.0, long.1 + 200.0), Effect::None);
        assert!(reader.note_box.is_none());
        // On one, and not at once: the pointer may only be passing.
        assert_eq!(reader.hover(long.0, long.1), Effect::None);
        let due = reader.next_wake().unwrap();
        assert!(due > Instant::now() + Duration::from_millis(100));
        assert_eq!(reader.tick(Instant::now()), Effect::None);
        assert!(reader.note_box.is_none());
        assert_eq!(reader.tick(due), Effect::Redraw);
        assert!(reader.note_box.is_some());
        assert_eq!(reader.next_wake(), None, "and that is all: nothing more is due");
        assert_eq!(reader.hover(long.0 + 1.0, long.1), Effect::None, "the same reference: the same box");
        // As wide as some fifty characters of the book's text, within
        // the column; no higher than two fifths of the window.
        let (left, top, width, height) = reader.note_box.as_ref().unwrap().rect();
        let area = reader.session.text_area();
        assert!((width - (26.0 * 19.0 + 28.0)).abs() <= 1.0, "{width}");
        assert!(left >= area.x && left + width <= area.x + area.w + 0.5);
        assert!(top > long.1 && height <= WINDOW.1 as f32 * 0.4 + 0.5);
        let before = {
            let mut pixels = vec![0u32; WINDOW.0 as usize * WINDOW.1 as usize];
            reader.paint(&mut Canvas::new(&mut pixels, WINDOW.0, WINDOW.1).unwrap());
            pixels
        };
        // The box is below the pointer, and the pointer can go to it.
        assert!(reader.note_box.as_ref().unwrap().holds(long.0, long.1 + 60.0));
        assert_eq!(reader.hover(long.0, long.1 + 60.0), Effect::None);
        assert!(reader.note_box.is_some());
        // The note is longer than the box: the wheel moves it, and the
        // page under it stays.
        let place = reader.session.locator();
        assert_eq!(reader.wheel(1.0, Instant::now()), Effect::Redraw);
        assert_eq!(reader.session.locator(), place);
        let after = {
            let mut pixels = vec![0u32; WINDOW.0 as usize * WINDOW.1 as usize];
            reader.paint(&mut Canvas::new(&mut pixels, WINDOW.0, WINDOW.1).unwrap());
            pixels
        };
        assert_ne!(before, after, "the note has moved in its box");
        // The other reference: the first note goes at once, and its own
        // comes after the moment - a short one that does not move.
        assert_eq!(reader.hover(short.0, short.1), Effect::Redraw);
        assert!(reader.note_box.is_none());
        assert_eq!(reader.tick(reader.next_wake().unwrap()), Effect::Redraw);
        assert_eq!(reader.wheel(1.0, Instant::now() + Duration::from_secs(1)), Effect::None);
        // Away from both, the box goes; then the wheel moves the page.
        assert_eq!(reader.hover(short.0 + 200.0, short.1 + 400.0), Effect::Redraw);
        assert!(reader.note_box.is_none());
        // A pointer that passes over a reference and goes on: nothing.
        reader.hover(long.0, long.1);
        let due = reader.next_wake().unwrap();
        reader.hover(long.0 + 200.0, long.1 + 300.0);
        assert_eq!((reader.tick(due), reader.note_box.is_none()), (Effect::None, true));
        reader.hover(long.0, long.1);
        reader.tick(reader.next_wake().unwrap());
        assert_eq!(reader.pointer_left(), Effect::Redraw);
        assert!(reader.note_box.is_none());
    }

    #[test]
    fn with_two_pages_in_view_the_box_is_in_the_column_of_its_reference() {
        // The references are on the second page: the right one of two.
        let book = Noted(Metadata::default(), 22);
        let mut reader = reader_of(Box::new(book), Zoom::FitPage, PageMode::Two, 320.0, false);
        reader.resize(1400, 600);
        while reader.session.count_pages() {}
        paint(&mut reader);
        let columns: Vec<_> = reader.session.pages_in_view().map(|(rect, _)| rect).collect();
        assert_eq!(columns.len(), 2);
        let (x, y) = references(&reader)[0];
        assert!(x > columns[1].x, "{x}: on the right page");
        reader.hover(x, y);
        reader.tick(reader.next_wake().unwrap());
        let (left, _, width, _) = reader.note_box.as_ref().unwrap().rect();
        assert!(left >= columns[1].x - 0.5 && left + width <= columns[1].x + columns[1].w + 0.5, "{left}");
        // And on the left page, in the left column.
        let book = Noted(Metadata::default(), 0);
        let mut reader = reader_of(Box::new(book), Zoom::FitPage, PageMode::Two, 320.0, false);
        reader.resize(1400, 600);
        while reader.session.count_pages() {}
        paint(&mut reader);
        let (x, y) = references(&reader)[0];
        reader.hover(x, y);
        reader.tick(reader.next_wake().unwrap());
        let (left, _, width, _) = reader.note_box.as_ref().unwrap().rect();
        assert!(left >= columns[0].x - 0.5 && left + width <= columns[0].x + columns[0].w + 0.5, "{left}");
    }

    #[test]
    fn a_reference_clicked_shows_its_note_on_a_page_of_its_own() {
        let mut reader =
            reader_of(Box::new(Noted(Metadata::default(), 0)), Zoom::FitPage, PageMode::One, 320.0, false);
        paint(&mut reader);
        let (x, y) = references(&reader)[0];
        let place = reader.session.locator();
        let page = {
            let mut pixels = vec![0u32; WINDOW.0 as usize * WINDOW.1 as usize];
            reader.paint(&mut Canvas::new(&mut pixels, WINDOW.0, WINDOW.1).unwrap());
            pixels
        };
        let shot = |reader: &mut Reader| {
            let mut pixels = vec![0u32; WINDOW.0 as usize * WINDOW.1 as usize];
            reader.paint(&mut Canvas::new(&mut pixels, WINDOW.0, WINDOW.1).unwrap());
            pixels
        };
        click_at(&mut reader, x, y);
        assert!(reader.note_page.is_some() && reader.note_box.is_none());
        assert_eq!(reader.session.locator(), place, "the place in the text is kept");
        let note = shot(&mut reader);
        assert_ne!(note, page);
        // It scrolls with the keys and the wheel.
        reader.execute(Command::LineDown);
        let lower = shot(&mut reader);
        assert_ne!(lower, note);
        reader.wheel(-1.0, Instant::now());
        assert_eq!(shot(&mut reader), note, "and back up");
        reader.execute(Command::Last);
        reader.execute(Command::First);
        assert_eq!(shot(&mut reader), note);
        // Escape returns to the page as it was.
        reader.execute(Command::Cancel);
        assert!(reader.note_page.is_none());
        assert_eq!((reader.session.locator(), shot(&mut reader) == page), (place, true));
        // A click on the note is for its text: the page stays.
        click_at(&mut reader, x, y);
        paint(&mut reader);
        let area = reader.session.text_area();
        reader.press(area.x + 40.0, area.y + 12.0);
        reader.release(area.x + 40.0, area.y + 12.0);
        assert!(reader.note_page.is_some());
        // A click beside it, in a margin, returns to the text...
        reader.press(area.x / 2.0, 300.0);
        reader.release(area.x / 2.0, 300.0);
        assert!(reader.note_page.is_none());
        assert_eq!(reader.session.locator(), place);
        // ...and so does "Back", at the top left of the column, which
        // the pointer shows as something to click.
        click_at(&mut reader, x, y);
        paint(&mut reader);
        let back = (area.x + 20.0, area.y / 2.0);
        assert!(reader.is_clickable(back.0, back.1) && !reader.is_clickable(area.x + 40.0, area.y + 12.0));
        reader.press(back.0, back.1);
        reader.release(back.0, back.1);
        assert!(reader.note_page.is_none());
        assert_eq!(reader.session.locator(), place);
        // Enter goes to where the note stands in the book.
        click_at(&mut reader, x, y);
        reader.execute(Command::Confirm);
        assert!(reader.note_page.is_none());
        assert_eq!(reader.session.locator().chapter, 1);
        assert!(reader.session.can_go_back());
    }

    #[test]
    fn text_of_a_note_is_selected_and_copied_in_its_box_and_on_its_page() {
        use clipboard::Selection::{Clipboard as ForPasting, Primary};
        let mut reader =
            reader_of(Box::new(Noted(Metadata::default(), 0)), Zoom::FitPage, PageMode::One, 320.0, false);
        let copies = Copies::default();
        let copied = Rc::clone(&copies.0);
        reader.set_clipboard(Box::new(copies));
        paint(&mut reader);
        let (x, y) = references(&reader)[0];
        let place = reader.session.locator();
        let last = |copied: &Rc<std::cell::RefCell<Vec<(clipboard::Selection, String)>>>| {
            copied.borrow().last().cloned()
        };

        // In the box: a drag over its first line selects text of the
        // note, which the middle button then pastes. The box stays, and
        // nothing of the page under it is selected.
        reader.hover(x, y);
        reader.tick(reader.next_wake().unwrap());
        let (left, top, ..) = reader.note_box.as_ref().unwrap().rect();
        let line = (left + 16.0, top + 14.0 + 12.0);
        reader.hover(line.0, line.1);
        assert_eq!(reader.press(line.0, line.1), Effect::None);
        assert_eq!(reader.pointer_moved(line.0 + 60.0, line.1), Effect::Redraw);
        reader.pointer_moved(line.0 + 400.0, line.1);
        reader.release(line.0 + 400.0, line.1);
        assert_eq!(last(&copied), Some((Primary, "1 A long note.".to_owned())));
        assert!(reader.note_box.is_some());
        assert_eq!(reader.session.selected_text(), None);
        // Ctrl+C copies it, and the box is still there.
        reader.execute(Command::Copy);
        assert_eq!(last(&copied), Some((ForPasting, "1 A long note.".to_owned())));
        assert!(reader.note_box.is_some());
        // Scrolled, the selection is of what is under the pointer now.
        reader.wheel(1.0, Instant::now());
        reader.press(line.0, line.1);
        reader.pointer_moved(line.0 + 400.0, line.1);
        reader.release(line.0 + 400.0, line.1);
        assert!(last(&copied).is_some_and(|(_, text)| text.starts_with("It goes on")), "{:?}", last(&copied));
        // A click drops the selection; two select a word.
        let word = (line.0 + 30.0, line.1);
        reader.press(word.0, word.1);
        reader.release(word.0, word.1);
        assert_eq!(reader.note_box.as_ref().unwrap().selected_text(), None);
        reader.press(word.0, word.1);
        reader.release(word.0, word.1);
        let selected = reader.note_box.as_ref().unwrap().selected_text().unwrap();
        assert!(["It", "goes", "on"].contains(&selected.as_str()), "{selected}");
        assert_eq!(last(&copied), Some((Primary, selected)));
        // With nothing selected in it, a key is for the page again.
        reader.press(word.0 + 300.0, word.1 + 5.0);
        reader.release(word.0 + 300.0, word.1 + 5.0);
        reader.hover(x + 300.0, y + 500.0);
        assert!(reader.note_box.is_none());

        // On the note's page: the same drag, and the page stays.
        click_at(&mut reader, x, y);
        paint(&mut reader);
        let area = reader.session.text_area();
        let line = (area.x + 4.0, area.y + 12.0);
        reader.press(line.0, line.1);
        reader.pointer_moved(line.0 + 60.0, line.1);
        reader.pointer_moved(line.0 + 500.0, line.1);
        reader.release(line.0 + 500.0, line.1);
        assert!(reader.note_page.is_some());
        assert_eq!(last(&copied), Some((Primary, "1 A long note.".to_owned())));
        reader.execute(Command::Copy);
        assert_eq!(last(&copied), Some((ForPasting, "1 A long note.".to_owned())));
        assert_eq!(reader.notice.as_deref(), Some("Copied"));
        // As in the box, a click drops the selection and two select a
        // word; the page stays through both.
        let word = (line.0 + 60.0, line.1);
        reader.press(word.0, word.1);
        reader.release(word.0, word.1);
        assert_eq!(reader.note_page.as_ref().unwrap().selected_text(), None);
        reader.press(word.0, word.1);
        reader.release(word.0, word.1);
        let selected = reader.note_page.as_ref().unwrap().selected_text().unwrap();
        assert!(["A", "long", "note"].contains(&selected.as_str()), "{selected}");
        assert_eq!(last(&copied), Some((Primary, selected)));
        // Escape drops the selection first, and then closes the page.
        reader.execute(Command::Cancel);
        assert!(reader.note_page.is_some());
        reader.execute(Command::Copy);
        assert_eq!(reader.notice.as_deref(), Some("Select text with the mouse first"));
        reader.execute(Command::Cancel);
        assert!(reader.note_page.is_none());
        assert_eq!(reader.session.locator(), place);
    }

    #[test]
    fn a_reference_in_a_note_leads_to_its_note_and_back_returns_through_them() {
        let mut reader =
            reader_of(Box::new(Noted(Metadata::default(), 0)), Zoom::FitPage, PageMode::One, 320.0, false);
        paint(&mut reader);
        let (x, y) = references(&reader)[1];
        let place = reader.session.locator();
        let shot = |reader: &mut Reader| {
            let mut pixels = vec![0u32; WINDOW.0 as usize * WINDOW.1 as usize];
            reader.paint(&mut Canvas::new(&mut pixels, WINDOW.0, WINDOW.1).unwrap());
            pixels
        };
        // Where, in a row of the window, a note in view has a reference.
        let inner = |reader: &Reader, row: f32| {
            (0..WINDOW.0).map(|x| x as f32 + 0.5).find(|x| reader.is_clickable(*x, row)).map(|x| x + 1.0)
        };

        // On the page of the short note, its reference to the long one
        // is something to click...
        click_at(&mut reader, x, y);
        let short = shot(&mut reader);
        let area = reader.session.text_area();
        let row = area.y + 12.0;
        let at = inner(&reader, row).expect("a reference in the note");
        // ...and the click shows the long note in its place.
        reader.press(at, row);
        reader.release(at, row);
        assert!(reader.note_page.is_some());
        let long = shot(&mut reader);
        assert_ne!(long, short);
        assert_eq!(inner(&reader, row), None, "the long note refers to nothing");
        // Back, by the key: the short note again; and once more, the book.
        reader.execute(Command::Back);
        assert!(shot(&mut reader) == short);
        reader.execute(Command::Back);
        assert!(reader.note_page.is_none());
        assert_eq!(reader.session.locator(), place);
        // The same with "Back" at the top of the page, and with Escape.
        click_at(&mut reader, x, y);
        paint(&mut reader);
        reader.press(at, row);
        reader.release(at, row);
        reader.press(area.x + 20.0, area.y / 2.0);
        reader.release(area.x + 20.0, area.y / 2.0);
        assert!(shot(&mut reader) == short);
        reader.press(at, row);
        reader.release(at, row);
        reader.execute(Command::Cancel);
        assert!(shot(&mut reader) == short);
        reader.execute(Command::Cancel);
        assert!(reader.note_page.is_none());

        // In the box of the short note, the reference is clicked too:
        // the long note comes on a page of its own.
        reader.hover(x, y);
        reader.tick(reader.next_wake().unwrap());
        let (_, top, ..) = reader.note_box.as_ref().unwrap().rect();
        let row = top + 14.0 + 12.0;
        let at = inner(&reader, row).expect("a reference in the box");
        reader.hover(at, row);
        reader.press(at, row);
        reader.release(at, row);
        assert!(reader.note_box.is_none() && reader.note_page.is_some());
        assert!(shot(&mut reader) == long);
        // From there Enter goes to the place in the book of the note
        // that the reference in the text leads to.
        reader.execute(Command::Confirm);
        assert!(reader.note_page.is_none());
        assert_eq!(reader.session.locator().chapter, 1);
    }

    #[test]
    fn a_word_clicked_twice_is_selected() {
        use clipboard::Selection::Primary;
        let mut reader =
            reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::One, 320.0, false);
        let copies = Copies::default();
        let copied = Rc::clone(&copies.0);
        reader.set_clipboard(Box::new(copies));
        paint(&mut reader);
        let area = reader.session.text_area();
        let (x, y) = (area.x + 30.0, area.y + 12.0);
        // Once: nothing.
        reader.press(x, y);
        reader.release(x, y);
        assert_eq!(reader.session.selected_text(), None);
        // Twice: the word, which the middle button then pastes.
        reader.press(x, y);
        reader.release(x, y);
        assert_eq!(reader.session.selected_text().as_deref(), Some("Paragraph"));
        assert_eq!(copied.borrow().last(), Some(&(Primary, "Paragraph".to_owned())));
        // It stays while the text is scrolled.
        reader.wheel(1.0, Instant::now());
        reader.wheel(-1.0, Instant::now());
        assert_eq!(reader.session.selected_text().as_deref(), Some("Paragraph"));
        // Twice on the space beyond the end of a line: no word, nothing.
        let far = area.x + area.w - 4.0;
        for _ in 0..2 {
            reader.press(far, y + 200.0);
            reader.release(far, y + 200.0);
        }
        assert_eq!(reader.session.selected_text(), None);
    }

    const WINDOW: (u32, u32) = (820, 600);

    /// A reader of such a book in a window, as the program sets one up.
    fn reader(sidebar_width: f32, sidebar_pinned: bool) -> Reader {
        reader_of(Box::new(Sheets::new(40)), Zoom::FitPage, PageMode::One, sidebar_width, sidebar_pinned)
    }

    /// Quiet moments, until nothing is left to do in them.
    fn rest(reader: &mut Reader) {
        for _ in 0..10_000 {
            if !reader.idle() {
                return;
            }
        }
        panic!("never at rest");
    }

    fn typed_search(reader: &mut Reader, words: &str) {
        reader.execute(Command::Search);
        reader.insert_text(words);
        reader.execute(Command::Confirm);
    }

    #[test]
    fn the_places_found_in_a_text_are_listed_and_gone_to() {
        let mut reader =
            reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::One, 320.0, true);
        // Nothing is looked for: L asks for words first.
        reader.execute(Command::Results);
        assert!(reader.wants_text() && reader.panel().is_none());
        reader.execute(Command::Cancel);
        // "Paragraph 1", 1x, 1xx: 1 + 10 + 100 places.
        typed_search(&mut reader, "paragraph 1");
        assert!(reader.results.is_none(), "no list is made until it is asked for");
        reader.execute(Command::Results);
        rest(&mut reader);
        let results = reader.results.as_ref().unwrap();
        assert_eq!((results.places().len(), results.done()), (111, true));
        assert_eq!(results.places()[1].context(), "Paragraph 10.");
        assert_eq!(reader.search_words().unwrap(), "\u{201c}paragraph 1\u{201d}: 111 places");
        let row = |reader: &Reader| reader.panel().map(|drawer| drawer.sidebar.selected());
        assert_eq!(row(&reader), Some(0), "the one the search is at");
        // The search goes on, and the list beside the page with it.
        reader.execute(Command::Confirm);
        assert_eq!(row(&reader), Some(1));
        // A row is gone to; the search goes on from there.
        reader.docked.as_mut().unwrap().sidebar.select(50);
        reader.drawer = reader.docked.take();
        reader.open_selected();
        assert_eq!(reader.session.selected_text().as_deref(), Some("Paragraph 139"));
        reader.open_drawer(Tab::Search, None);
        assert_eq!(row(&reader), Some(50));
        reader.execute(Command::Confirm);
        assert_eq!(row(&reader), Some(51));
        // The end of the search takes its tab along.
        reader.execute(Command::Cancel);
        assert_eq!(reader.panel().map(|drawer| drawer.sidebar.tab()), Some(Tab::Contents));
        assert!(reader.results.is_none());
    }

    #[test]
    fn a_bookmark_is_on_the_page_in_view_however_pages_make_chapters() {
        for together in [false, true] {
            let book = Sheets { together, ..Sheets::new(9) };
            let mut reader = reader_of(Box::new(book), Zoom::FitPage, PageMode::One, 320.0, false);
            let marked = |reader: &Reader| -> Vec<usize> {
                let source = reader.session.book().pages().unwrap();
                let place =
                    |a: &cogitata_annotations::Annotation| Locator { chapter: a.chapter, position: a.start };
                reader.session.annotations().iter().map(|a| source.page_at(&place(a))).collect()
            };
            reader.execute(Command::PageDown);
            reader.execute(Command::PageDown);
            assert!(!reader.bookmarked());
            reader.execute(Command::Bookmark);
            assert_eq!((marked(&reader), reader.bookmarked()), (vec![2], true), "{together}");
            reader.execute(Command::PageUp);
            assert!(!reader.bookmarked(), "the page before has none");
            reader.execute(Command::Bookmark);
            assert_eq!(marked(&reader), [1, 2]);
            reader.execute(Command::PageDown);
            reader.execute(Command::Bookmark);
            assert_eq!(marked(&reader), [1], "that of the page in view is removed");
        }
    }

    #[test]
    fn the_places_found_on_fixed_pages_are_listed_and_gone_to() {
        let mut reader = reader_of(Box::new(Sheets::new(30)), Zoom::FitPage, PageMode::One, 320.0, false);
        typed_search(&mut reader, "line 1");
        // A panel over the page: made while it is there.
        reader.execute(Command::Results);
        assert!(reader.drawer.is_some());
        rest(&mut reader);
        // "line 1" and "line 10" to "line 19" on each page.
        let places = reader.results.as_ref().unwrap().places();
        assert_eq!(places.len(), 30 * 11);
        assert!(
            matches!(&places[12], Place::Page { page: 1, nth: 1, context } if context.contains("line 10"))
        );
        // The second place of page 2: gone to, and the search goes on.
        reader.execute(Command::LineDown);
        reader.drawer.as_mut().unwrap().sidebar.select(12);
        reader.execute(Command::Confirm);
        assert!(reader.drawer.is_none());
        let hit = |reader: &Reader| reader.pages.as_ref().unwrap().current_hit();
        assert_eq!((hit(&reader), reader.session.locator().chapter), (Some((1, 1)), 1));
        reader.execute(Command::Confirm);
        assert_eq!(hit(&reader), Some((1, 2)));
        reader.execute(Command::Results);
        assert_eq!(reader.panel().unwrap().sidebar.selected(), 13);
    }

    fn reader_of(
        book: Box<dyn BookSource>,
        zoom: Zoom,
        pages: PageMode,
        sidebar_width: f32,
        sidebar_pinned: bool,
    ) -> Reader {
        let preferences = Preferences {
            font_px: 19.0,
            theme: 0,
            pages,
            zoom,
            trim: false,
            cover: false,
            wide: false,
            typeface: Typeface::default(),
            spacing: Spacing::default(),
            margins: Margins::default(),
            sidebar_width,
            sidebar_pinned,
        };
        let fonts: Rc<dyn FontBackend> = Rc::new(FontSet::new(BundledFonts, FontNames::default()));
        let settings = Reader::view_settings(&preferences, 1.0);
        let session = Session::open(book, Rc::clone(&fonts), settings, WINDOW, None);
        let mut reader = Reader::new(session, fonts, preferences, 1.0);
        reader.follow_session();
        // As after a quiet moment: nothing is left to wake up for.
        while reader.session.count_pages() {}
        reader
    }

    fn paint(reader: &mut Reader) {
        let mut pixels = vec![0u32; WINDOW.0 as usize * WINDOW.1 as usize];
        let mut canvas = Canvas::new(&mut pixels, WINDOW.0, WINDOW.1).unwrap();
        reader.paint(&mut canvas);
    }

    fn page(reader: &Reader) -> usize {
        reader.pages.as_ref().unwrap().view.current_page()
    }

    /// Where a row of the docked panel is, as it was last drawn.
    fn a_row(reader: &Reader, x: f32) -> f32 {
        let sidebar = &reader.docked.as_ref().unwrap().sidebar;
        let mut rows = (0..WINDOW.1).step_by(2).map(|y| y as f32);
        rows.find(|y| matches!(sidebar.hit(x, *y), Hit::Row(row) if row > 3)).unwrap()
    }

    #[test]
    fn nothing_asks_to_be_drawn_again_and_again_under_the_help() {
        let mut reader = reader(sidebar::DEFAULT_WIDTH, false);
        paint(&mut reader);
        assert_eq!(reader.next_wake(), None);
        // A page turn shows the page's number for a moment...
        reader.execute(Command::PageDown);
        paint(&mut reader);
        assert!(reader.next_wake().is_some_and(|at| at > Instant::now()));
        // ...and when the moment has passed with the help open over the
        // page, that is the end of it: no time in the past is left to
        // wake up for, over and over.
        reader.execute(Command::Help);
        assert!(reader.help.is_some());
        reader.indicator.1 = Some(Instant::now() - Duration::from_millis(1));
        paint(&mut reader);
        assert_eq!(reader.next_wake(), None);
        // The same for the name of a bar button the pointer rests on,
        // which the help hides.
        reader.execute(Command::Cancel);
        reader.hover(40.0, 2.0);
        reader.hover(40.0, 12.0);
        let due = reader.next_wake();
        reader.execute(Command::Help);
        paint(&mut reader);
        assert!(due.is_none() || reader.next_wake().is_none(), "nothing is due while the bar is not shown");
    }

    #[test]
    fn the_help_has_the_whole_window_when_a_panel_is_docked() {
        let mut reader = reader(sidebar::DEFAULT_WIDTH, true);
        reader.execute(Command::Contents);
        assert!(reader.sidebar_docked());
        paint(&mut reader);
        let y = a_row(&reader, 60.0);
        reader.execute(Command::Help);
        paint(&mut reader);
        // Nothing of the panel is there to be clicked or pointed at...
        assert!(!reader.is_clickable(60.0, y));
        reader.hover(60.0, y);
        // ...the wheel moves the help, not the list beneath it...
        let before = reader.docked.as_ref().unwrap().sidebar.hit(60.0, y);
        reader.wheel(3.0, Instant::now());
        assert_eq!(reader.help, Some(3), "the help moved");
        reader.execute(Command::Cancel);
        paint(&mut reader);
        assert_eq!(reader.docked.as_ref().unwrap().sidebar.hit(60.0, y), before, "the list did not");
        // ...and a click where a row lies beneath goes to the help.
        reader.execute(Command::Help);
        paint(&mut reader);
        reader.press(60.0, y);
        reader.release(60.0, y);
        assert_eq!(page(&reader), 0, "the book stayed where it was");
    }

    #[test]
    fn the_wheel_over_the_page_turns_it_however_wide_the_panel_would_be() {
        // A panel made 600 wide in a larger window: in this one it is
        // held to six tenths of the window, 492.
        let mut reader = reader(600.0, true);
        reader.execute(Command::Contents);
        assert!(reader.sidebar_docked());
        paint(&mut reader);
        assert_eq!(reader.dock(), 492.0);
        reader.hover(550.0, 300.0);
        reader.wheel(1.0, Instant::now());
        assert_eq!(page(&reader), 1, "over the page: the page turns");
        // Over the panel the list moves and the page stays.
        reader.hover(100.0, 300.0);
        reader.wheel(1.0, Instant::now() + Duration::from_secs(2));
        assert_eq!(page(&reader), 1);
    }

    /// Hold the selection that is being dragged at a point for a while:
    /// time (`now`, which only goes forward) passes in steps, and each
    /// moment's due work is done. Returns how often the view moved.
    fn hold(reader: &mut Reader, now: &mut Instant, x: f32, y: f32, steps: usize) -> usize {
        reader.pointer_moved(x, y);
        let mut moved = 0;
        for _ in 0..steps {
            *now += Duration::from_millis(900);
            if reader.tick(*now) == Effect::Redraw {
                moved += 1;
            }
            // Nothing is due sooner than the reader says.
            assert!(reader.tick(*now) == Effect::None, "one step at a time");
        }
        moved
    }

    #[test]
    fn a_selection_held_at_the_edge_of_fixed_pages_runs_on_to_the_next_page() {
        // Pages as wide as the window, one below the other.
        let mut reader = reader_of(Box::new(Sheets::new(40)), Zoom::FitWidth, PageMode::One, 320.0, false);
        paint(&mut reader);
        let scale = 820.0 / 600.0;
        // From the first line of the first page, down a few lines...
        reader.press(51.0 * scale, 110.0 * scale);
        reader.pointer_moved(200.0 * scale, 200.0 * scale);
        assert_eq!(reader.next_wake(), None, "in the middle of the view nothing moves");
        assert_eq!(reader.tick(Instant::now() + Duration::from_secs(5)), Effect::None);
        // ...and to the bottom edge of the window, held there.
        reader.pointer_moved(200.0 * scale, 596.0);
        let due = reader.next_wake().expect("the text is about to move");
        assert!(due > Instant::now(), "after a moment, not at once");
        assert_eq!(reader.tick(Instant::now()), Effect::None, "not before");
        let top = reader.pages.as_ref().unwrap().view.pages_in_view();
        let mut now = Instant::now();
        assert!(hold(&mut reader, &mut now, 200.0 * scale, 596.0, 400) > 50);
        let source = Sheets::new(40);
        let paged = reader.pages.as_mut().unwrap();
        assert!(paged.view.pages_in_view().1 > top.1, "further pages have come into view");
        let stretches = paged.stretches(&source);
        assert!(stretches.len() >= 2 && stretches[0].page == 0, "{stretches:?}");
        let text = paged.selected_text(&source).unwrap();
        assert!(text.starts_with("page 1 line 0") && text.contains("page 2 line 3"), "{text}");
        // Back in the middle of the view: it stops. Released: over.
        reader.pointer_moved(200.0 * scale, 300.0);
        assert_eq!(reader.next_wake(), None);
        reader.pointer_moved(200.0 * scale, 596.0);
        reader.release(200.0 * scale, 596.0);
        assert_eq!(reader.tick(now + Duration::from_secs(5)), Effect::None);
        // Highlighted, it is a highlight on each of its pages.
        reader.execute(Command::Highlight);
        assert_eq!(reader.session.annotations().iter().count(), stretches.len());
    }

    #[test]
    fn a_selection_held_at_the_edge_of_a_page_of_text_runs_on_through_the_chapter() {
        let mut reader =
            reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::One, 320.0, false);
        paint(&mut reader);
        let area = reader.session.text_area();
        reader.press(area.x + 40.0, area.y + 12.0);
        reader.pointer_moved(area.x + 60.0, area.y + area.h / 2.0);
        let on_one_page = reader.session.selected_text().unwrap().lines().count();
        assert!(on_one_page >= 2);
        // Down past the bottom of the window, held there.
        let mut now = Instant::now();
        assert!(hold(&mut reader, &mut now, area.x + 60.0, WINDOW.1 as f32 + 40.0, 60) >= 50);
        let text = reader.session.selected_text().unwrap();
        assert!(
            text.starts_with("Paragraph 0.") && text.lines().count() > on_one_page + 50,
            "{}",
            text.len()
        );
        assert!(reader.session.locator().position.block > 20, "the text has moved on");
        // Up past the top: back again, the selection shrinking.
        let before = text.lines().count();
        assert!(hold(&mut reader, &mut now, area.x + 60.0, -30.0, 20) >= 15);
        assert!(reader.session.selected_text().unwrap().lines().count() < before);
        reader.release(area.x + 60.0, -30.0);
        assert_eq!(reader.next_wake(), None);
        // To the end of the chapter, it comes to rest by itself.
        reader.press(area.x + 40.0, area.y + 12.0);
        reader.pointer_moved(area.x + 60.0, area.y + 40.0);
        hold(&mut reader, &mut now, area.x + 60.0, WINDOW.1 as f32 - 2.0, 400);
        assert_eq!(reader.next_wake(), None, "nothing more to move to");
        assert!(reader.session.selected_text().unwrap().ends_with("Paragraph 299."));
    }

    #[test]
    fn a_page_of_a_book_of_text_is_gone_to_by_its_number_and_back_and_forward_return() {
        let mut reader =
            reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::One, 320.0, false);
        let start = reader.session.locator();
        let count = reader.session.book_pages().count;
        assert!(count > 10);
        assert_eq!(reader.session.book_pages().to_string(), format!("1 / {count}"));
        let go = |reader: &mut Reader, typed: &str| {
            reader.execute(Command::GoToPage);
            assert!(reader.wants_text());
            reader.insert_text(typed);
            reader.execute(Command::Confirm);
        };
        // Only what a number is made of is taken.
        go(&mut reader, "x5");
        assert_eq!(reader.session.book_pages().to_string(), format!("5 / {count}"));
        let fifth = reader.session.locator();
        assert_eq!(reader.execute(Command::Back), Effect::Redraw);
        assert_eq!(reader.session.locator(), start);
        reader.execute(Command::Forward);
        assert_eq!(reader.session.locator(), fifth);
        reader.execute(Command::Forward);
        assert_eq!(reader.notice.as_deref(), Some("Nothing to go forward to"));
        // What is no page is said to be none, and nothing moves.
        for typed in ["0", "9999", "250%"] {
            go(&mut reader, typed);
            assert!(reader.notice.as_deref().unwrap().starts_with("There are pages 1 to "), "{typed}");
            assert_eq!(reader.session.locator(), fifth);
        }
        // A share of the book will do as well.
        go(&mut reader, "50%");
        assert!((0.45..0.55).contains(&reader.session.page_info().progress));
    }

    /// Click the choice `label` of the setting `setting` in the open panel.
    fn set_look(reader: &mut Reader, setting: &str, label: &str) {
        paint(reader);
        let look = reader.look.as_ref().expect("the panel is open");
        let row = look.settings().iter().position(|known| known.label.text() == setting).expect(setting);
        let choice = look.settings()[row].choices.iter().position(|known| known.label == label).expect(label);
        let mut points = (0..WINDOW.0).step_by(6).flat_map(|x| (0..WINDOW.1).step_by(6).map(move |y| (x, y)));
        let wanted = LookHit::Choice(row, choice);
        let (x, y) = points.find(|&(x, y)| look.hit(x as f32, y as f32) == wanted).unwrap();
        click_at(reader, x as f32, y as f32);
    }

    /// The choice in force of each setting in the open panel.
    fn looks_in_force(reader: &Reader) -> Vec<String> {
        let look = reader.look.as_ref().expect("the panel is open");
        let on = |setting: &Setting| setting.choices.iter().find(|choice| choice.on).unwrap().label.clone();
        look.settings().iter().map(on).collect()
    }

    #[test]
    fn the_panel_of_looks_stays_open_and_shows_what_is_chosen() {
        let mut reader =
            reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::One, 320.0, false);
        reader.execute(Command::Appearance);
        assert_eq!(looks_in_force(&reader), ["Light", "19", "Serif", "1.4", "Medium", "Narrow", "One"]);
        for (setting, label) in [
            ("Theme", "Dark"),
            ("Text size", "+"),
            ("Font", "Sans"),
            ("Line spacing", "1.6"),
            ("Margins", "Wide"),
            ("Text width", "Full"),
            ("Pages", "Two"),
        ] {
            set_look(&mut reader, setting, label);
        }
        assert_eq!(looks_in_force(&reader), ["Dark", "21", "Sans", "1.6", "Wide", "Full", "Two"]);
        let settings = reader.session.settings();
        assert_eq!((settings.font_px, settings.line_height, settings.margin_x), (21.0, 1.6, 80.0));
        // The keys: those of the settings themselves, and the arrows.
        reader.execute(Command::NextTheme);
        reader.execute(Command::LineDown);
        reader.execute(Command::Right);
        assert_eq!(looks_in_force(&reader)[0], "Sepia");
        // Another button of the bar leads on to its menu; reading on, or Esc, closes it.
        let (x, width) = reader.bar.place_of(BarButton::Menu);
        click_at(&mut reader, x + width / 2.0, 10.0);
        assert!(reader.look.is_none() && reader.menu.is_some());
        reader.execute(Command::Appearance);
        assert!(reader.look.is_some() && reader.menu.is_none());
        reader.execute(Command::PageDown);
        assert!(reader.look.is_none());
        reader.execute(Command::Appearance);
        reader.execute(Command::Cancel);
        assert!(reader.look.is_none());
    }

    #[test]
    fn the_panel_of_looks_of_fixed_pages_has_their_settings() {
        let mut reader = reader(320.0, false);
        reader.execute(Command::Appearance);
        set_look(&mut reader, "Fit", "Width");
        set_look(&mut reader, "Margins", "Trimmed");
        set_look(&mut reader, "Cover", "Alone");
        let shown = reader.pages.as_ref().unwrap().view.arrangement();
        assert_eq!((shown.zoom, shown.trim, shown.cover), (Zoom::FitWidth, true, true));
        // Zoomed by hand it fits neither way; the key to the side still chooses one.
        set_look(&mut reader, "Zoom", "+");
        let look = reader.look.as_ref().unwrap();
        assert!(look.settings()[2].choices.iter().all(|choice| !choice.on));
    }

    /// Forty blank pages in four parts of three chapters each: an entry
    /// for each part, and under it one for each chapter.
    fn in_parts() -> Sheets {
        let entry = |title: String, page, children| TocEntry {
            title,
            target: Target { chapter: page, anchor: None },
            children,
        };
        let part = |part: usize| {
            let chapters =
                (0..3).map(|n| entry(format!("Chapter {part}.{n}"), part * 10 + n * 3, Vec::new()));
            entry(format!("Part {part}"), part * 10, chapters.collect())
        };
        Sheets { metadata: Metadata::default(), toc: (0..4).map(part).collect(), pages: 40, together: false }
    }

    fn rows_shown(reader: &Reader) -> Vec<usize> {
        reader.drawer.as_ref().or(reader.docked.as_ref()).unwrap().nodes.clone()
    }

    #[test]
    fn the_arrow_keys_open_and_close_the_parts_of_the_contents() {
        let mut reader = reader_of(Box::new(in_parts()), Zoom::FitPage, PageMode::One, 320.0, false);
        // Beside the page the arrows turn it.
        reader.execute(Command::Right);
        assert_eq!(page(&reader), 1);
        reader.execute(Command::Left);
        assert_eq!(page(&reader), 0);
        reader.execute(Command::Contents);
        assert_eq!(rows_shown(&reader).len(), 16, "short contents are shown whole");
        let selected = |reader: &Reader| reader.drawer.as_ref().unwrap().sidebar.selected();
        // To the left on a part closes it; on a chapter, goes up to its part.
        reader.execute(Command::LineDown);
        reader.execute(Command::Left);
        assert_eq!((selected(&reader), rows_shown(&reader).len()), (0, 16));
        reader.execute(Command::Left);
        assert_eq!(rows_shown(&reader), [0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
        // To the right opens it, and then steps into it.
        reader.execute(Command::Right);
        assert_eq!((selected(&reader), rows_shown(&reader).len()), (0, 16));
        reader.execute(Command::Right);
        assert_eq!(selected(&reader), 1);
        reader.execute(Command::Right);
        assert_eq!(selected(&reader), 1, "nothing to open in a chapter");
        // Closed parts stay closed while the panel is away, except the
        // one the reader is in, which is opened to show the place.
        for part in [12, 8, 0] {
            reader.outline.set_open(part, false);
        }
        reader.execute(Command::Cancel);
        reader.execute(Command::GoToPage);
        reader.insert_text("25");
        reader.execute(Command::Confirm);
        reader.execute(Command::Contents);
        assert_eq!(rows_shown(&reader), [0, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        assert_eq!(selected(&reader), 7, "page 25 is in chapter 2.1");
        // The page is where it was: the keys moved in the list only.
        assert_eq!(page(&reader), 24);
    }

    #[test]
    fn a_click_on_the_arrow_of_a_part_closes_it_and_the_place_is_marked_on_the_part() {
        let mut reader = reader_of(Box::new(in_parts()), Zoom::FitPage, PageMode::One, 320.0, true);
        reader.execute(Command::Contents);
        paint(&mut reader);
        let arrow = |reader: &Reader, row: usize| {
            let sidebar = &reader.docked.as_ref().unwrap().sidebar;
            let mut points = (0..WINDOW.1).step_by(2).map(|y| (20.0, y as f32));
            points.find(|&(x, y)| sidebar.hit(x, y) == Hit::Fold(row)).unwrap()
        };
        let (x, y) = arrow(&reader, 0);
        assert!(reader.is_clickable(x, y));
        click_at(&mut reader, x, y);
        assert_eq!(rows_shown(&reader), [0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
        assert_eq!(page(&reader), 0, "the arrow goes nowhere");
        // The reader is on page 1, in chapter 0.0, which is out of view:
        // "you are here" is on its part.
        paint(&mut reader);
        let sidebar = &reader.docked.as_ref().unwrap().sidebar;
        assert_eq!(sidebar.selected(), 0);
        // Reading on does not open what was closed.
        reader.execute(Command::PageDown);
        reader.execute(Command::PageDown);
        reader.execute(Command::PageDown);
        reader.execute(Command::PageDown);
        assert_eq!(rows_shown(&reader).len(), 13);
        paint(&mut reader);
        let (x, y) = arrow(&reader, 0);
        click_at(&mut reader, x, y);
        assert_eq!(rows_shown(&reader).len(), 16);
    }

    /// Move the pointer to a place and click there.
    fn click_at(reader: &mut Reader, x: f32, y: f32) {
        reader.hover(x, y);
        paint(reader);
        reader.press(x, y);
        reader.release(x, y);
    }

    #[test]
    fn only_a_click_on_an_arrow_at_the_side_turns_fixed_pages() {
        let mut reader = reader(sidebar::DEFAULT_WIDTH, false);
        paint(&mut reader);
        let (width, middle) = (WINDOW.0 as f32, WINDOW.1 as f32 / 2.0);
        // A click on the page, even near its edge, leaves the page where
        // it is.
        click_at(&mut reader, width - 90.0, middle);
        click_at(&mut reader, width / 2.0, middle);
        // Nor does one at the very edge, above the band.
        click_at(&mut reader, width - 8.0, 40.0);
        assert_eq!(page(&reader), 0);
        assert!(!reader.is_clickable(width - 8.0, 40.0));
        // On the arrow: forward, and again; the left one goes back.
        assert_eq!(reader.hover(width - 8.0, middle), Effect::Redraw);
        assert!(reader.is_clickable(width - 8.0, middle));
        click_at(&mut reader, width - 8.0, middle);
        click_at(&mut reader, width - 8.0, middle);
        assert_eq!(page(&reader), 2);
        click_at(&mut reader, 8.0, middle);
        assert_eq!(page(&reader), 1);
        // With the pointer gone there is no arrow, and nothing to click.
        assert_eq!(reader.pointer_left(), Effect::Redraw);
        assert!(!reader.is_clickable(8.0, middle));
        // A panel docked at the left moves the page, and the left arrow
        // with it: where the arrow was is the panel now.
        reader.execute(Command::Contents);
        reader.toggle_pin();
        paint(&mut reader);
        let dock = reader.dock();
        assert!(dock > 100.0);
        assert!(!reader.is_clickable(dock + 8.0, middle), "no band until the pointer comes");
        click_at(&mut reader, dock + 8.0, middle);
        assert_eq!(page(&reader), 0);
        click_at(&mut reader, width - 8.0, middle);
        assert_eq!(page(&reader), 1);
    }

    #[test]
    fn only_a_click_on_an_arrow_at_the_side_turns_a_page_of_text() {
        let mut reader =
            reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::One, 320.0, false);
        paint(&mut reader);
        let (width, middle) = (WINDOW.0 as f32, WINDOW.1 as f32 / 2.0);
        let block = |reader: &Reader| reader.session.locator().position.block;
        click_at(&mut reader, width - 8.0, 60.0);
        click_at(&mut reader, width - 60.0, middle);
        click_at(&mut reader, 200.0, middle);
        assert_eq!(block(&reader), 0, "a click in the margin or on the text turns nothing");
        click_at(&mut reader, width - 8.0, middle);
        let second = block(&reader);
        assert!(second > 0);
        click_at(&mut reader, width - 8.0, middle);
        assert!(block(&reader) > second);
        click_at(&mut reader, 8.0, middle);
        assert_eq!(block(&reader), second);
        // The menu open over the page: the arrows keep out of its way.
        reader.execute(Command::Menu);
        assert!(reader.menu.is_some());
        click_at(&mut reader, width - 8.0, middle);
        assert_eq!(block(&reader), second, "that click only closed the menu");
    }

    /// Remembers what was copied, and where to.
    #[derive(Default)]
    struct Copies(Rc<std::cell::RefCell<Vec<(clipboard::Selection, String)>>>);

    impl Clipboard for Copies {
        fn copy(&self, text: &str, selection: clipboard::Selection) -> bool {
            self.0.borrow_mut().push((selection, text.to_owned()));
            true
        }
    }

    /// Remembers what was exported.
    #[derive(Default)]
    struct Exports(Rc<std::cell::RefCell<Vec<String>>>);

    impl Exporter for Exports {
        fn export(&self, text: &str) -> std::io::Result<PathBuf> {
            self.0.borrow_mut().push(text.to_owned());
            Ok("/books/Book - notes.md".into())
        }
    }

    #[test]
    fn notes_are_exported_with_the_pages_they_are_on() {
        let kept = Rc::new(std::cell::RefCell::new(Vec::new()));
        // A book of fixed pages: a page highlighted in its text, and one
        // bookmarked.
        let mut reader = reader_of(Box::new(Sheets::new(5)), Zoom::FitPage, PageMode::One, 320.0, false);
        // A book without a name is shown with words for that, and kept without them.
        assert_eq!((reader.title().as_str(), reader.given_title()), ("Untitled", ""));
        reader.set_fallback_title("Sheets of # paper".into());
        assert_eq!(
            (reader.title().as_str(), reader.given_title()),
            ("Sheets of # paper", "Sheets of # paper")
        );
        reader.execute(Command::Export);
        assert_eq!(reader.notice.as_deref(), Some("There is nowhere to export to"));
        reader.set_exporter(Box::new(Exports(Rc::clone(&kept))));
        reader.execute(Command::Export);
        assert_eq!(reader.notice.as_deref(), Some("No highlights, notes or bookmarks to export"));
        assert!(kept.borrow().is_empty());
        reader.execute(Command::PageDown);
        reader.execute(Command::Bookmark);
        let stretch = Stretch { page: 2, from: 0, to: 6 };
        reader.session.highlight_stretch(stretch, HighlightColor::Blue, "page 3".into()).unwrap();
        reader.execute(Command::Export);
        assert_eq!(reader.notice.as_deref(), Some("Exported to Book - notes.md  (in /books)"));
        let text = kept.borrow()[0].clone();
        assert!(text.starts_with("# Sheets of \\# paper\n"), "{text}");
        assert!(text.contains("### Section 3\n\n> page 3\n>\n> — page 3\n"), "{text}");
        assert!(text.ends_with("## Bookmarks\n\n- page 2\n"), "{text}");
        // From the list of highlights too, which stays.
        reader.execute(Command::Highlights);
        reader.execute(Command::Export);
        assert!(reader.drawer.is_some() && kept.borrow().len() == 2);
    }

    #[test]
    fn a_book_is_chosen_from_those_read_before_or_from_a_folder_or_dropped_on_the_window() {
        use crate::opener::tests::{read_before, Shelves};
        use crate::opener::Aim;
        let library = || Shelves {
            recent: vec![
                read_before("/home/me/books/a.epub", "Being read", 10, false),
                read_before("/home/me/books/b.pdf", "Read before", 3_600, false),
                read_before("/mnt/gone.fb2", "Gone", 86_400, true),
            ],
        };
        // With the panel beside the page: the screen has the whole window.
        let mut reader = reader(320.0, true);
        reader.set_library(Box::new(library()));
        reader.set_file(Path::new("/home/me/books/a.epub"));
        reader.execute(Command::Contents);
        assert!(reader.sidebar_docked());
        assert_eq!(reader.execute(Command::Open), Effect::Redraw);
        paint(&mut reader);
        let titles = |reader: &Reader| -> Vec<String> {
            reader.opener.as_ref().unwrap().listing().rows.iter().map(|row| row.title.clone()).collect()
        };
        assert_eq!(titles(&reader), ["Browse folders", "Read before", "Gone"]);
        // Enter opens the book read before this one: the window is asked to.
        assert_eq!(reader.execute(Command::Confirm), Effect::Open);
        assert_eq!(reader.take_wanted(), Some(PathBuf::from("/home/me/books/b.pdf")));
        assert!(reader.opener.is_none() && reader.take_wanted().is_none());
        // A book whose file is gone is not opened.
        reader.execute(Command::Open);
        reader.execute(Command::Last);
        assert_eq!(reader.execute(Command::Confirm), Effect::Redraw);
        assert!(reader.opener.is_some() && reader.take_wanted().is_none());
        // Into the folders with the keys, and out again; the page under
        // the screen does not move meanwhile.
        reader.execute(Command::First);
        reader.execute(Command::Right);
        assert_eq!(titles(&reader), ["Recent books", "Up", "old", "a.epub", "b.pdf"]);
        reader.execute(Command::Right);
        assert_eq!(titles(&reader), ["Recent books", "Up", "c.djvu"]);
        reader.execute(Command::Left);
        assert_eq!(reader.opener.as_ref().unwrap().selected(), 2, "the folder come out of");
        reader.execute(Command::Last);
        assert_eq!(reader.opener.as_ref().unwrap().selected(), 4);
        assert_eq!(page(&reader), 0);
        // A click on a row, anywhere in the window, panel or not.
        paint(&mut reader);
        let opener = reader.opener.as_ref().unwrap();
        let mut points = (0..WINDOW.1).step_by(2).map(|y| (WINDOW.0 as f32 / 2.0, y as f32));
        let (x, y) = points
            .find(|&(x, y)| opener.hit(x, y).is_some_and(|row| opener.listing().rows[row].title == "a.epub"))
            .unwrap();
        assert!(reader.is_clickable(x, y) && !reader.is_clickable(x, 4.0));
        reader.hover(x, y);
        reader.press(x, y);
        assert_eq!(reader.release(x, y), Effect::Open);
        assert_eq!(reader.take_wanted(), Some(PathBuf::from("/home/me/books/a.epub")));
        // The wheel moves the list; Esc and "back" out of the recent
        // books return to the page.
        reader.execute(Command::Open);
        assert_eq!(reader.wheel(1.0, Instant::now()), Effect::Redraw);
        assert_eq!(page(&reader), 0);
        reader.execute(Command::Back);
        assert!(reader.opener.is_none());
        reader.execute(Command::Open);
        assert_eq!(
            reader.opener.as_ref().unwrap().listing().rows[0].aim,
            Aim::Folder("/home/me/books".into())
        );
        reader.execute(Command::Cancel);
        assert!(reader.opener.is_none() && reader.sidebar_docked());
        // A file dropped on the window is asked for like any other; if
        // it cannot be opened, that is said and the book stays.
        assert_eq!(reader.dropped("/tmp/x.pdf".into()), Effect::Open);
        assert_eq!(reader.take_wanted(), Some(PathBuf::from("/tmp/x.pdf")));
        reader.notify("/tmp/x.pdf: not a PDF".into());
        assert_eq!(reader.notice.as_deref(), Some("/tmp/x.pdf: not a PDF"));
    }

    /// Click the item of the open menu that says `label`.
    fn choose(reader: &mut Reader, label: &str) {
        paint(reader);
        let menu = reader.menu.as_ref().expect("a menu is open");
        let item = menu.labels().iter().position(|&known| known == label).expect(label);
        let mut points = (0..WINDOW.0).step_by(6).flat_map(|x| (0..WINDOW.1).step_by(6).map(move |y| (x, y)));
        let (x, y) = points.find(|&(x, y)| menu.hit(x as f32, y as f32) == MenuHit::Item(item)).unwrap();
        reader.press(x as f32, y as f32);
        reader.release(x as f32, y as f32);
    }

    #[test]
    fn the_right_button_brings_a_menu_for_what_is_under_the_pointer() {
        use clipboard::Selection::Clipboard as ForPasting;
        let prose =
            reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::One, 320.0, false);
        let sheets = reader_of(Box::new(Sheets::new(40)), Zoom::FitPage, PageMode::One, 320.0, false);
        for (mut reader, expected) in [(prose, "Paragraph 0."), (sheets, "page 1 line 0")] {
            let copies = Copies::default();
            let copied = Rc::clone(&copies.0);
            reader.set_clipboard(Box::new(copies));
            paint(&mut reader);
            let labels = |reader: &Reader| reader.menu.as_ref().map(Menu::labels).unwrap_or_default();
            let (x, y) = match reader.pages.as_ref() {
                Some(paged) => {
                    let frame = paged.view.visible()[0];
                    (frame.origin.0 + 51.0 * frame.scale, frame.origin.1 + 110.0 * frame.scale)
                }
                None => (reader.session.text_area().x + 2.0, reader.session.text_area().y + 12.0),
            };
            // On the bare page: what can be done to the page.
            assert_eq!(reader.context(x + 20.0, y + 300.0), Effect::Redraw);
            assert_eq!(labels(&reader)[..2], ["Bookmark this page", "Contents"]);
            choose(&mut reader, "Bookmark this page");
            assert!(reader.menu.is_none() && reader.bookmarked());
            reader.context(x + 20.0, y + 300.0);
            assert_eq!(labels(&reader)[0], "Remove the bookmark");
            reader.execute(Command::Cancel);
            assert!(reader.menu.is_none());
            // On a selection: what can be done with it. The press on
            // the menu leaves the selection as it is.
            reader.press(x, y);
            reader.pointer_moved(x + 60.0, y);
            reader.pointer_moved(x + 500.0, y);
            reader.release(x + 500.0, y);
            reader.context(x + 30.0, y);
            assert_eq!(
                labels(&reader)[..4],
                ["Copy", "Highlight", "Highlight with a note", "Search for this text"]
            );
            choose(&mut reader, "Copy");
            assert_eq!(copied.borrow().last(), Some(&(ForPasting, expected.to_owned())));
            assert_eq!(reader.selected_text().as_deref(), Some(expected));
            reader.context(x + 30.0, y);
            choose(&mut reader, "Search for this text");
            assert!(reader.search_status.is_some(), "{:?}", reader.notice);
            reader.execute(Command::Cancel);
            // A highlight is made of it, and the menu on that is its own.
            reader.execute(Command::First);
            paint(&mut reader);
            reader.press(x, y);
            reader.pointer_moved(x + 60.0, y);
            reader.pointer_moved(x + 500.0, y);
            reader.release(x + 500.0, y);
            reader.context(x + 30.0, y);
            choose(&mut reader, "Highlight");
            assert_eq!(reader.session.annotations().iter().filter(|a| !a.is_bookmark()).count(), 1);
            reader.execute(Command::Cancel);
            paint(&mut reader);
            reader.context(x + 30.0, y);
            assert_eq!(labels(&reader)[..2], ["Change the colour", "Write a note"]);
            choose(&mut reader, "Remove the highlight");
            assert_eq!(reader.session.annotations().iter().filter(|a| !a.is_bookmark()).count(), 0);
            // Over the help there is no menu.
            reader.execute(Command::Help);
            assert_eq!(reader.context(x, y), Effect::None);
            assert!(reader.menu.is_none());
        }
    }

    #[test]
    fn selected_text_can_be_pasted_elsewhere() {
        use clipboard::Selection::{Clipboard as ForPasting, Primary};
        // A book of text, and one of fixed pages: in both, what is
        // selected with the mouse is what the middle button pastes, and
        // Ctrl+C copies it.
        let prose =
            reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::One, 320.0, false);
        let sheets = reader_of(Box::new(Sheets::new(40)), Zoom::FitPage, PageMode::One, 320.0, false);
        for (mut reader, expected) in [(prose, "Paragraph 0."), (sheets, "page 1 line 0")] {
            let copies = Copies::default();
            let copied = Rc::clone(&copies.0);
            reader.set_clipboard(Box::new(copies));
            paint(&mut reader);
            // Nothing selected: nothing to copy, and that is said.
            reader.execute(Command::Copy);
            assert!(copied.borrow().is_empty());
            assert_eq!(reader.notice.as_deref(), Some("Select text with the mouse first"));
            // Drag over the first line, wherever it is in this book.
            let (x, y) = match reader.pages.as_ref() {
                Some(paged) => {
                    let frame = paged.view.visible()[0];
                    (frame.origin.0 + 51.0 * frame.scale, frame.origin.1 + 110.0 * frame.scale)
                }
                None => (reader.session.text_area().x + 2.0, reader.session.text_area().y + 12.0),
            };
            reader.press(x, y);
            reader.pointer_moved(x + 60.0, y);
            reader.pointer_moved(x + 500.0, y);
            reader.release(x + 500.0, y);
            let primary: Vec<String> =
                copied.borrow().iter().filter(|copy| copy.0 == Primary).map(|copy| copy.1.clone()).collect();
            assert_eq!(primary, [expected], "what the middle button pastes");
            assert!(reader.notice.as_deref().is_some_and(|notice| notice.contains("Ctrl+C copy")));
            reader.execute(Command::Copy);
            assert_eq!(copied.borrow().last(), Some(&(ForPasting, expected.to_owned())));
            assert_eq!(reader.notice.as_deref(), Some("Copied"));
        }
    }

    #[test]
    fn any_saved_text_size_is_drawn_in_any_window() {
        for px in [-1000.0, -1.0, 0.0, 0.001, 5000.0, f32::MAX] {
            let mut reader =
                reader_of(Box::new(Prose(Metadata::default())), Zoom::FitPage, PageMode::Auto, 260.0, false);
            reader.preferences.font_px = Preferences::font_size(px);
            reader.apply_preferences();
            assert!(Preferences::FONT_SIZES.contains(&reader.preferences.font_px));
            for (width, height) in [(1, 1), (20, 20), (60, 60), (150, 60)] {
                reader.resize(width, height);
                let mut pixels = vec![0u32; width as usize * height as usize];
                reader.paint(&mut Canvas::new(&mut pixels, width, height).unwrap());
            }
        }
    }
}
