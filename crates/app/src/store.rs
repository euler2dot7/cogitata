//! Remembers preferences and where each book was left.
//!
//! One small tab-separated text file under the XDG state directory. A text
//! format keeps the file inspectable and fixable by hand and needs no
//! serialisation dependency.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use cogitata_model::{Locator, Position};

/// Everything that is persisted between runs.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct State {
    /// Font size in logical pixels.
    pub font_px: Option<f32>,
    pub theme: Option<String>,
    /// Page mode: `auto`, `1` or `2`.
    pub pages: Option<String>,
    /// How PDF pages are sized: `fit-page`, `fit-width`, `fit-text` or
    /// a percentage.
    pub zoom: Option<String>,
    /// PDF pages without their margins; pairs after a cover page.
    pub trim: Option<bool>,
    pub cover: Option<bool>,
    /// Text across the whole window rather than in a column.
    pub wide: Option<bool>,
    /// The typeface, the spacing of lines and the margins, by name.
    pub font: Option<String>,
    pub spacing: Option<String>,
    pub margins: Option<String>,
    /// The side panel: its width in logical pixels, and whether it is
    /// kept open beside the page.
    pub sidebar_width: Option<f32>,
    pub sidebar_pinned: Option<bool>,
    /// The pinned panel was open when the reader was last closed.
    pub sidebar_open: bool,
    /// How the terminal reader was left; it keeps its own look.
    pub terminal: Option<TerminalState>,
    /// Reading position by book (see [`book_key`]).
    pub books: BTreeMap<String, Locator>,
    /// How the pages of the books read last are trimmed, by book.
    pub trimmed: BTreeMap<String, Trimmed>,
    /// The books opened last, the latest first.
    pub recent: Vec<RecentBook>,
}

/// How the fixed pages of a book are trimmed: the page around which that
/// was measured, and the shares left out of even and odd pages (left,
/// top, right, bottom). It holds for the file as it was then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trimmed {
    pub stamp: Stamp,
    pub at: usize,
    pub margins: [[f32; 4]; 2],
}

/// What tells a file from the same file changed: its size, and when it
/// was last written (milliseconds since 1970).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub modified: u64,
}

/// How many books the list of those opened last holds.
const RECENT_LIMIT: usize = 30;

/// A book that was opened: where its file is, what it is called, and
/// when it was last opened (seconds since 1970).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentBook {
    pub path: PathBuf,
    pub title: String,
    pub opened: u64,
}

/// The terminal reader's own settings.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TerminalState {
    /// `terminal`, `light`, `sepia` or `dark`.
    pub theme: String,
    /// Page mode: `auto`, `1` or `2`.
    pub pages: String,
    pub wide: bool,
    /// The widest a column of text gets, in letters.
    pub column: u16,
}

impl State {
    /// A book was opened now: it becomes the first of the recent ones.
    pub fn remember(&mut self, path: &Path, title: &str, now: u64) {
        self.recent.retain(|book| book.path != path);
        // (What cannot be written on one line of the file is tidied.)
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        self.recent.insert(0, RecentBook { path: path.to_owned(), title, opened: now });
        self.recent.truncate(RECENT_LIMIT);
    }

    /// Keep how a book's pages are trimmed - for the books read last
    /// only: for others it is soon found out again.
    #[cfg(feature = "gui")]
    pub fn keep_trimmed(&mut self, key: &str, trimmed: Trimmed) {
        self.trimmed.insert(key.to_owned(), trimmed);
        let recent: Vec<String> = self.recent.iter().map(|book| text_of_path(&book.path)).collect();
        self.trimmed.retain(|book, _| book == key || recent.contains(book));
    }

    /// The book opened last whose file is still there and which `suits`
    /// (the terminal does not show every format).
    pub fn last_book(&self, suits: impl Fn(&Path) -> bool) -> Option<PathBuf> {
        self.recent.iter().map(|book| &book.path).find(|path| suits(path) && path.exists()).cloned()
    }

    fn parse(text: &str) -> Self {
        let mut state = Self::default();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields[..] {
                ["font_px", value] => state.font_px = value.parse().ok().filter(|px: &f32| px.is_finite()),
                ["theme", value] => state.theme = Some(value.to_owned()),
                ["pages", value] => state.pages = Some(value.to_owned()),
                ["zoom", value] => state.zoom = Some(value.to_owned()),
                ["trim", value] => state.trim = Some(value == "1"),
                ["cover", value] => state.cover = Some(value == "1"),
                ["wide", value] => state.wide = Some(value == "1"),
                ["font", value] => state.font = Some(value.to_owned()),
                ["spacing", value] => state.spacing = Some(value.to_owned()),
                ["margins", value] => state.margins = Some(value.to_owned()),
                ["sidebar", width, pinned, open] => {
                    state.sidebar_width = width.parse().ok().filter(|width: &f32| width.is_finite());
                    state.sidebar_pinned = Some(pinned == "1");
                    state.sidebar_open = open == "1";
                }
                ["terminal", theme, pages, wide, column] => {
                    if let Ok(column) = column.parse() {
                        let (theme, pages) = (theme.to_owned(), pages.to_owned());
                        state.terminal = Some(TerminalState { theme, pages, wide: wide == "1", column });
                    }
                }
                ["book", path, chapter, block, inline, byte] => {
                    let numbers = (chapter.parse(), block.parse(), inline.parse(), byte.parse());
                    if let (Ok(chapter), Ok(block), Ok(inline), Ok(byte)) = numbers {
                        let locator = Locator { chapter, position: Position { block, inline, byte } };
                        state.books.insert(path.to_owned(), locator);
                    }
                }
                ["trimmed", path, size, modified, at, ref margins @ ..] => {
                    let numbers = (size.parse(), modified.parse(), at.parse(), shares(margins));
                    if let (Ok(size), Ok(modified), Ok(at), Some(margins)) = numbers {
                        let stamp = Stamp { size, modified };
                        state.trimmed.insert(path.to_owned(), Trimmed { stamp, at, margins });
                    }
                }
                ["recent", opened, path, title] => {
                    if let Ok(opened) = opened.parse() {
                        let (path, title) = (path_of_text(path), title.to_owned());
                        state.recent.push(RecentBook { path, title, opened });
                    }
                }
                // Unknown lines (from a newer version) are ignored.
                _ => {}
            }
        }
        // In the file they are in order; a file put together by hand
        // may not be.
        state.recent.sort_by_key(|book| std::cmp::Reverse(book.opened));
        state.recent.truncate(RECENT_LIMIT);
        state
    }

    fn serialize(&self) -> String {
        let mut out = String::new();
        if let Some(px) = self.font_px {
            out.push_str(&format!("font_px\t{px}\n"));
        }
        if let Some(theme) = &self.theme {
            out.push_str(&format!("theme\t{theme}\n"));
        }
        if let Some(pages) = &self.pages {
            out.push_str(&format!("pages\t{pages}\n"));
        }
        if let Some(zoom) = &self.zoom {
            out.push_str(&format!("zoom\t{zoom}\n"));
        }
        for (name, value) in [("trim", self.trim), ("cover", self.cover), ("wide", self.wide)] {
            if let Some(value) = value {
                out.push_str(&format!("{name}\t{}\n", u8::from(value)));
            }
        }
        for (name, value) in [("font", &self.font), ("spacing", &self.spacing), ("margins", &self.margins)] {
            if let Some(value) = value {
                out.push_str(&format!("{name}\t{value}\n"));
            }
        }
        if let Some(width) = self.sidebar_width {
            let pinned = u8::from(self.sidebar_pinned.unwrap_or(false));
            out.push_str(&format!("sidebar\t{width}\t{pinned}\t{}\n", u8::from(self.sidebar_open)));
        }
        if let Some(t) = &self.terminal {
            out.push_str(&format!(
                "terminal\t{}\t{}\t{}\t{}\n",
                t.theme,
                t.pages,
                u8::from(t.wide),
                t.column
            ));
        }
        for (path, at) in &self.books {
            // A path containing our separators cannot be stored faithfully.
            if !path.contains(['\t', '\n']) {
                let p = at.position;
                out.push_str(&format!(
                    "book\t{path}\t{}\t{}\t{}\t{}\n",
                    at.chapter, p.block, p.inline, p.byte
                ));
            }
        }
        for (path, Trimmed { stamp, at, margins }) in &self.trimmed {
            if !path.contains(['\t', '\n']) {
                let margins: String = margins.iter().flatten().map(|share| format!("\t{share}")).collect();
                out.push_str(&format!(
                    "trimmed\t{path}\t{}\t{}\t{at}{margins}\n",
                    stamp.size, stamp.modified
                ));
            }
        }
        for book in &self.recent {
            let path = text_of_path(&book.path);
            if !path.contains(['\t', '\n']) {
                out.push_str(&format!("recent\t{}\t{path}\t{}\n", book.opened, book.title));
            }
        }
        out
    }
}

/// The margins of two kinds of page, as eight shares of a page's size.
fn shares(fields: &[&str]) -> Option<[[f32; 4]; 2]> {
    let shares: Vec<f32> = fields.iter().filter_map(|field| field.parse().ok()).collect();
    let sound = shares.len() == fields.len() && shares.iter().all(|share| (0.0..1.0).contains(share));
    let (kinds, rest) = shares.as_chunks::<4>();
    (sound && rest.is_empty()).then(|| kinds.try_into().ok())?
}

/// What a file's [`Stamp`] is now.
#[cfg(feature = "gui")]
pub fn stamp(path: &Path) -> Option<Stamp> {
    let about = fs::metadata(path).ok()?;
    let modified = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(Stamp { size: about.len(), modified: modified.as_millis() as u64 })
}

/// The time now, in seconds since 1970.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Loads and saves a [`State`] file.
#[derive(Debug)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    /// The store at its standard location:
    /// `$XDG_STATE_HOME/cogitata/state` or `~/.local/state/cogitata/state`.
    pub fn standard() -> Option<Self> {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
        Some(Self::at(base.join("cogitata/state")))
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// A missing or unreadable file is simply an empty state.
    pub fn load(&self) -> State {
        fs::read_to_string(&self.path).map(|text| State::parse(&text)).unwrap_or_default()
    }

    /// Write atomically: a crash mid-save never leaves a truncated file.
    pub fn save(&self, state: &State) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        // (A name of this process's own: two readers saving at once do
        // not write into each other's file.)
        let temporary = self.path.with_extension(format!("tmp{}", std::process::id()));
        fs::write(&temporary, state.serialize())?;
        fs::rename(&temporary, &self.path)
    }

    /// Change what is stored: the file as it is now, with `change` made
    /// to it. A reader saves this way, and changes only what is its own
    /// (its book's place, its settings) - so that two readers open at
    /// once do not undo each other's saving with what each read from
    /// the file when it started.
    pub fn update(&self, change: impl FnOnce(&mut State)) -> io::Result<()> {
        let mut state = match fs::read_to_string(&self.path) {
            Ok(text) => State::parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => State::default(),
            // Not to be read just now: better not saved than saved
            // without what the file holds.
            Err(error) => return Err(error),
        };
        change(&mut state);
        self.save(&state)
    }
}

/// The file holding a book's highlights and notes:
/// `$XDG_DATA_HOME/cogitata/annotations/<name>-<hash>.tsv` (default
/// `~/.local/share/...`). They are the user's own writing, so they live
/// with user data rather than with disposable state.
pub fn annotations_path(key: &str) -> Option<PathBuf> {
    let folder = data_folder()?.join("annotations");
    // A readable name for humans plus a hash of the full key for uniqueness.
    let stem = Path::new(key).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = stem.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(40).collect();
    // FNV-1a, 64 bit.
    let hash =
        key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    Some(folder.join(format!("{name}-{hash:016x}.tsv")))
}

/// The folder for exported notes that cannot be written beside their
/// book: `$XDG_DATA_HOME/cogitata/exports`.
pub fn exports_folder() -> Option<PathBuf> {
    Some(data_folder()?.join("exports"))
}

/// Where the program keeps the user's own writing.
fn data_folder() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(base.join("cogitata"))
}

/// Where the font lookup cache is kept, and the paths whose modification
/// invalidates it (font directories and fontconfig settings).
#[cfg(feature = "gui")]
pub fn font_cache() -> Option<(PathBuf, Vec<PathBuf>)> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".cache"));
    let watched = vec![
        PathBuf::from("/etc/fonts"),
        PathBuf::from("/etc/fonts/conf.d"),
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
        home.join(".config/fontconfig"),
        home.join(".config/fontconfig/fonts.conf"),
        home.join(".local/share/fonts"),
        home.join(".fonts"),
    ];
    Some((cache.join("cogitata/fonts.tsv"), watched))
}

/// Where a book's file really is, whatever links and folders it was
/// reached by.
pub fn full_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// The key under which a book's position is stored: its full path, as
/// text.
pub fn book_key(path: &Path) -> String {
    text_of_path(&full_path(path))
}

/// Marks a path written byte by byte. (No full path begins like this.)
const BYTES: &str = "bytes:";

/// A path as text that means this path and no other. That is the path
/// itself, but the system allows names that are not text (those of old
/// archives often are not): then what is not is written as `%CA`.
fn text_of_path(path: &Path) -> String {
    if let Some(text) = path.to_str() {
        return text.to_owned();
    }
    let mut out = BYTES.to_owned();
    for chunk in path.as_os_str().as_bytes().utf8_chunks() {
        out.push_str(&chunk.valid().replace('%', "%25"));
        chunk.invalid().iter().for_each(|byte| out.push_str(&format!("%{byte:02X}")));
    }
    out
}

/// The path that [`text_of_path`] wrote.
fn path_of_text(text: &str) -> PathBuf {
    let Some(coded) = text.strip_prefix(BYTES) else {
        return PathBuf::from(text);
    };
    let mut bytes = Vec::with_capacity(coded.len());
    let mut rest = coded.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let digit = |at: usize| after.get(at).and_then(|&digit| char::from(digit).to_digit(16));
        let (byte, used) = match (first, digit(0), digit(1)) {
            (b'%', Some(high), Some(low)) => ((high * 16 + low) as u8, 3),
            _ => (first, 1),
        };
        bytes.push(byte);
        rest = &rest[used..];
    }
    OsString::from_vec(bytes).into()
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn round_trips_and_tolerates_junk() {
        let mut state = State {
            font_px: Some(18.5),
            theme: Some("dark".into()),
            pages: Some("2".into()),
            zoom: Some("fit-width".into()),
            trim: Some(true),
            cover: Some(false),
            font: Some("sans".into()),
            spacing: Some("1.5".into()),
            margins: Some("wide".into()),
            wide: Some(true),
            sidebar_width: Some(380.0),
            sidebar_pinned: Some(true),
            sidebar_open: true,
            terminal: Some(TerminalState {
                theme: "sepia".into(),
                pages: "auto".into(),
                wide: true,
                column: 80,
            }),
            books: BTreeMap::new(),
            trimmed: BTreeMap::new(),
            recent: Vec::new(),
        };
        let at = Locator { chapter: 3, position: Position { block: 14, inline: 2, byte: 77 } };
        state.books.insert("/books/Война и мир.epub".into(), at);
        state.books.insert("/books/bad\tname.epub".into(), at);

        let text = state.serialize();
        let junk = format!("future_setting\t1\t2\n\nbook\t/x\tnot\ta\tnumber\t!\n{text}font_px\tNaN\n");
        let parsed = State::parse(&junk);
        assert_eq!(parsed.theme.as_deref(), Some("dark"));
        assert_eq!(parsed.pages.as_deref(), Some("2"));
        assert_eq!(parsed.zoom.as_deref(), Some("fit-width"));
        assert_eq!(parsed.terminal, state.terminal);
        assert_eq!(parsed.font_px, None, "the later, invalid value wins and is rejected");
        assert_eq!(parsed.books.len(), 1);
        assert_eq!(parsed.books["/books/Война и мир.epub"], at);
        assert_eq!(State::parse(&text).font_px, Some(18.5));
    }

    #[test]
    fn the_books_opened_last_are_kept_the_latest_first() {
        let mut state = State::default();
        state.remember(Path::new("/books/a.epub"), "A book", 100);
        state.remember(Path::new("/books/b.pdf"), "Another\tbook\n of two lines", 200);
        state.remember(Path::new("/books/a.epub"), "A book", 300);
        let paths: Vec<&Path> = state.recent.iter().map(|book| book.path.as_path()).collect();
        assert_eq!(
            paths,
            ["/books/a.epub", "/books/b.pdf"].map(Path::new),
            "one line a book, the latest first"
        );
        assert_eq!(state.recent[1].title, "Another book of two lines");
        let again = State::parse(&state.serialize());
        assert_eq!(again.recent, state.recent);
        // No more than thirty are kept.
        for n in 0..40 {
            state.remember(Path::new(&format!("/books/{n}.fb2")), "", 1000 + n);
        }
        assert_eq!((state.recent.len(), state.recent[0].path.as_path()), (30, Path::new("/books/39.fb2")));
        assert_eq!(State::parse(&state.serialize()).recent, state.recent, "a book without a title too");
    }

    #[cfg(feature = "gui")]
    #[test]
    fn how_pages_are_trimmed_is_kept_for_the_books_read_last() {
        let stamp = Stamp { size: 1234, modified: 1_766_000_000_123 };
        let margins = [[0.1, 0.05, 0.123_456_7, 0.0], [0.2, 0.1, 0.05, 0.3]];
        let trimmed = Trimmed { stamp, at: 41, margins };
        let mut state = State::default();
        state.remember(Path::new("/b/a.pdf"), "", 1);
        state.keep_trimmed("/b/a.pdf", trimmed);
        state.keep_trimmed("/b/bad\tname.pdf", trimmed);
        let text = state.serialize();
        let again = State::parse(&text);
        assert_eq!(again.trimmed, BTreeMap::from([("/b/a.pdf".to_owned(), trimmed)]));
        // A book no longer among those read last is let go of.
        let mut state = again;
        for n in 0..RECENT_LIMIT as u64 {
            state.remember(Path::new(&format!("/b/{n}.pdf")), "", 10 + n);
        }
        state.keep_trimmed("/b/5.pdf", trimmed);
        assert_eq!(state.trimmed.keys().collect::<Vec<_>>(), ["/b/5.pdf"]);
        // Nonsense is passed over: too few, too many, not shares.
        for margins in ["0.1", "", "0\t0\t0\t0\t0\t0\t0\t0\t0", "0\t0\t0\t0\t0\t0\t0\tNaN"]
            .into_iter()
            .chain(["0\t0\t0\t0\t0\t0\t0\tinf", "0\t0\t0\t0\t0\t0\t0\t-0.1", "0\t0\t0\t0\t0\t0\t0\tx"])
        {
            assert!(State::parse(&format!("trimmed\t/b/a.pdf\t1\t2\t3\t{margins}\n")).trimmed.is_empty());
        }
        assert!(State::parse("trimmed\t/b/a.pdf\n").trimmed.is_empty());
    }

    #[test]
    fn books_whose_names_are_not_text_are_told_apart_and_found_again() {
        let path = |bytes: &[u8]| PathBuf::from(OsStr::from_bytes(bytes));
        // Two names of five Cyrillic letters in Windows-1251, one with
        // a sign that the writing of them uses itself.
        let (first, second) =
            (path(b"/b/50%25 \xca\xed\xe8\xe3\xe0.epub"), path(b"/b/50%25 \xcf\xee\xe2\xe5\xf1.epub"));
        assert_ne!(book_key(&first), book_key(&second));
        assert_eq!(text_of_path(&first), "bytes:/b/50%2525 %CA%ED%E8%E3%E0.epub");
        let mut state = State::default();
        state.remember(&first, "", 1);
        state.remember(&second, "", 2);
        let again = State::parse(&state.serialize());
        assert_eq!(again.recent.iter().map(|book| &book.path).collect::<Vec<_>>(), [&second, &first]);
        // Names that are text stay as they are, and nonsense is no harm.
        assert_eq!(book_key(Path::new("/b/100%25 Книга.epub")), "/b/100%25 Книга.epub");
        assert_eq!(path_of_text("/b/100%25"), Path::new("/b/100%25"));
        assert_eq!(path_of_text("bytes:%zz%C"), Path::new("%zz%C"));
    }

    #[test]
    fn saves_and_loads_a_file() {
        let dir = std::env::temp_dir().join(format!("cogitata-store-test-{}", std::process::id()));
        let store = Store::at(dir.join("nested/state"));
        assert_eq!(store.load(), State::default());
        let state = State { font_px: Some(20.0), ..State::default() };
        store.save(&state).unwrap();
        assert_eq!(store.load(), state);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_readers_do_not_undo_each_others_saving() {
        let dir = std::env::temp_dir().join(format!("cogitata-store-test-two-{}", std::process::id()));
        let (first, second) = (Store::at(dir.join("state")), Store::at(dir.join("state")));
        let place = |chapter| Locator { chapter, position: Position::default() };
        let put = |store: &Store, book: &str, chapter| {
            store.update(|state| {
                state.books.insert(book.into(), place(chapter));
            })
        };
        put(&first, "/books/old", 1).unwrap();
        // Both start, and read the file; then each saves as it goes.
        let (_, _) = (first.load(), second.load());
        first
            .update(|state| {
                state.books.insert("/books/a".into(), place(5));
                state.theme = Some("dark".into());
            })
            .unwrap();
        second
            .update(|state| {
                state.books.insert("/books/b".into(), place(7));
                state.terminal = Some(TerminalState { column: 60, ..TerminalState::default() });
            })
            .unwrap();
        put(&first, "/books/a", 6).unwrap();
        let saved = first.load();
        let places: Vec<_> = saved.books.iter().map(|(book, at)| (book.as_str(), at.chapter)).collect();
        assert_eq!(places, [("/books/a", 6), ("/books/b", 7), ("/books/old", 1)]);
        assert_eq!((saved.theme.as_deref(), saved.terminal.map(|t| t.column)), (Some("dark"), Some(60)));
        fs::remove_dir_all(&dir).unwrap();
    }
}
