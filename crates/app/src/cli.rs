//! Command-line arguments.

use std::ffi::OsString;
use std::path::PathBuf;

use cogitata_locale::Language;

/// What `--help` prints: for the window, for the terminal, or for both,
/// as the program was built.
pub fn usage() -> String {
    let codes: Vec<&str> = Language::all().iter().map(|language| language.code).collect();
    let usage = match (cfg!(feature = "gui"), cfg!(feature = "tui")) {
        (true, true) => format!("{WINDOW}\n{TERMINAL_TOO}{TERMINAL_KEYS}"),
        (true, false) => WINDOW.to_owned(),
        (false, _) => format!("{TERMINAL_ONLY}{TERMINAL_KEYS}"),
    };
    usage.replace("@codes", &codes.join(", "))
}

/// Added to the window's help when the terminal reader is built in.
const TERMINAL_TOO: &str = "\
IN A TERMINAL:
    -t, --tui            Read in the terminal instead of a window (EPUB and FB2).
                         This is also what happens where there is no display,
                         as over SSH
    --gui                Open the window even so
    --no-mouse           Leave the mouse to the terminal (its own selection)
    --theme <NAME>       terminal (its own colours, the default), light, sepia
                         or dark (remembered apart from the window's)

    The place in the book, the bookmarks, the highlights and the notes are
    the same in the window and in the terminal.

";

/// The help of a program built for the terminal alone.
const TERMINAL_ONLY: &str = "\
cogitata - a fast, small reader for EPUB and FB2 books, in the terminal

USAGE:
    cogitata [OPTIONS] <BOOK>          (.epub, .fb2, .fb2.zip or .fbz)
    cogitata [OPTIONS]                 the book read last

OPTIONS:
    --theme <NAME>       terminal (its own colours, the default), light, sepia
                         or dark (remembered)
    --pages <auto|1|2>   Two pages side by side when the terminal is wide enough
                         (auto, the default), always one, or always two (remembered)
    --no-mouse           Leave the mouse to the terminal (its own selection)
    --chapter <N>        Chapter to show, counting from 1
    --page <N>           Page within the chapter, counting from 1
    --language <CODE>    The language of the reader itself, if not the system's:
                         @codes
    -h, --help           Show this help
    -V, --version        Show the version

FILES:
    ~/.local/state/cogitata/state              colours, pages, reading positions
    ~/.local/share/cogitata/annotations/*.tsv  highlights, notes, bookmarks; one file per book

";

const TERMINAL_KEYS: &str = "\
KEYS IN THE TERMINAL:
    Space, PgDn, Right          next page         PgUp, Left                    previous page
    Down, Up (or J, K)          scroll a line     Home, End                     start / end of the book
    [ and ]  (or P and N)       previous / next chapter
    G                           go to a page by its number, or 40%
    Tab, Shift+Tab              next / previous link on the page
    Enter                       follow the link   Backspace                     back from a jump
    / or Ctrl+F                 search            Enter or N, P                 next, previous
    T                           contents          Shift+B, A                    bookmarks, highlights
    B                           bookmark page     Del                           remove (list entry, highlight)
    H                           highlight what is selected or found; again: another colour
    M                           highlight and write a note
    E                           export highlights, notes and bookmarks to a file beside the book
    Ctrl+C                      copy the selection (or quit, with nothing selected)
    D                           pages: auto, 1, 2 W                             text: full width
    + and -                     column width      0                             the usual width
    C                           colours           ? or F1                       show all keys
    Q                           quit

    The keys answer the same with the keyboard set to Russian.
    Mouse: click a link to follow it, a highlight to see its note, the left
    or right third of the page to turn pages, the progress line to go
    there; drag to select; the wheel scrolls a line.
";

/// The help of the window.
const WINDOW: &str = "\
cogitata - a fast, small reader for EPUB, FB2, PDF and DjVu books

USAGE:
    cogitata [OPTIONS] <BOOK>          (.epub, .fb2, .fb2.zip, .fbz, .pdf or .djvu)
    cogitata [OPTIONS]                 the book read last

    A PDF or DjVu book is shown as its pages, drawn by the reader itself.
    With --text a PDF's text is laid out like any other book instead.

OPTIONS:
    --font-size <PX>     Font size in pixels (default 19; remembered)
    --theme <NAME>       light, sepia or dark (remembered)
    --text               Read a PDF as text that reflows, not as pages
    --password <WORD>    Open a PDF that is locked with a password
    --system-fonts       Set the text in the system's serif font instead of the
                         built-in one (Noto Serif)
    --pages <auto|1|2>   Two pages side by side when the window is wide enough
                         (auto, the default), always one, or always two (remembered)
    --zoom <MODE>        PDF pages: fit-page (default), fit-width or a percentage
                         (remembered)
    --no-trim            PDF pages whole, with their empty margins. By default
                         they are trimmed, so that the text fills the window
                         (--trim; remembered; X switches it)
    --render <OUT.png>   Draw one page to a PNG file instead of opening a window
    --size <WxH>         Page size in pixels for --render (default 820x1040)
    --chapter <N>        Chapter to show, counting from 1
    --page <N>           Page within the chapter, counting from 1
    --language <CODE>    The language of the reader itself, if not the system's:
                         @codes
    -h, --help           Show this help
    -V, --version        Show the version

KEYS:
    Space, PgDn, Right          next page         Shift+Space, PgUp, Left       previous page
    Down, Up (or J, K)          scroll a line     mouse wheel                   scroll a line     
    T                           contents          Enter / Esc                   open entry / close
    B                           bookmark page     Shift+B                       bookmarks
    Tab                         sidebar, next tab Del (in the sidebar)          remove the entry
    Backspace                   back from a link  [ and ]  (or P and N)         previous / next chapter
    + and -                     font size         0                             default font size
    D                           pages: auto, 1, 2 F or F11                      full screen
    C                           colours (theme)   ? or F1                       show all keys
    W                           text: full width  / or Ctrl+F                   search (N, P: next, previous)
    H                           highlight         M                             write a note
    A                           highlights list   Del                           remove highlight
    V                           appearance        Home, End                     start / end of the book
    E                           export highlights, notes and bookmarks to a file beside the book
    G                           go to page (or 40%) Shift+Backspace               forward, after going back
    F10                         menu
    O                           open a book       right mouse button            menu for what is under it
    Q                           quit

PDF AND DJVU PAGES:
    W                           fit page / width  X                             trim the margins
    / or Ctrl+F                 search            Enter or N, P                 next, previous
    drag over text              select            Ctrl+C                        copy
    H, M                        highlight, note   double click                  select a word
    Shift+D                     pairs: cover alone, or from page 1
    + and -, Ctrl+wheel         zoom              0                             whole page again
    drag beside text            move the page     Home, End                     first / last page
    G, digits, Enter            go to a page
    C                           colours: light, sepia paper, night

MOUSE:
    Move the pointer to the top edge for the bar: the side panel, the
    bookmark, and a menu (V) with search, view, text size, colours and help.
    The side panel has the contents, the bookmarks and the highlights. Drag
    its right edge to make it wider or narrower; click its pin to keep it
    open beside the page, which then takes the rest of the window.
    Click a link to follow it. Move the pointer to the left or right edge
    for a band with an arrow, and click it to turn the page. The wheel scrolls
    a line at a time, as Down and Up do, with one page in view or two.
    Drag over text to select it, then press H to highlight it or M to
    highlight it and write a note. Click a highlight to see its note; H then
    changes its colour, M edits the note, Del removes it.

FILES:
    ~/.local/state/cogitata/state              font size, theme, pages, zoom, reading positions
    ~/.local/share/cogitata/annotations/*.tsv  highlights, notes, bookmarks; one file per book
";

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    /// The book to open; without one, the book read last is opened.
    pub book: Option<PathBuf>,
    pub font_px: Option<f32>,
    pub theme: Option<String>,
    pub pages: Option<String>,
    /// How PDF pages are sized.
    pub zoom: Option<String>,
    /// Show PDF pages without their empty margins, or with them.
    pub trim: Option<bool>,
    pub system_fonts: bool,
    /// The password of a PDF that is locked with one.
    pub password: Option<String>,
    /// Read a PDF as reflowed text.
    pub text: bool,
    pub render: Option<PathBuf>,
    pub size: Option<(u32, u32)>,
    /// Zero-based.
    pub chapter: Option<usize>,
    /// Zero-based.
    pub page: Option<usize>,
    /// Read in the terminal; open the window.
    pub terminal: bool,
    pub window: bool,
    /// In the terminal, leave the mouse alone.
    pub no_mouse: bool,
    /// The language to speak, by its code; without one, the system's.
    pub language: Option<String>,
}

// One is made in a run of the program: its size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, PartialEq)]
pub enum Parsed {
    Run(Args),
    Help,
    Version,
}

/// Read the arguments. They come as the system has them: the name of a
/// file need not be readable text, and only what must be is made so.
pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Parsed, String> {
    let mut args = Args::default();
    let mut book = None;
    let mut iter = arguments.into_iter();
    while let Some(argument) = iter.next() {
        let mut raw = |name: &str| iter.next().ok_or_else(|| format!("{name} needs a value"));
        let mut value = |name: &str| {
            raw(name)?.into_string().map_err(|_| format!("{name}: the value is not readable text"))
        };
        // One-based on the command line, zero-based inside.
        let ordinal = |name: &str, text: String| {
            text.parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .ok_or(format!("{name}: expected a number from 1"))
        };
        // A name that is not text can only be a file's.
        match argument.to_str().unwrap_or_default() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "-V" | "--version" => return Ok(Parsed::Version),
            "--font-size" => {
                let px: f32 = value("--font-size")?.parse().map_err(|_| "--font-size: expected a number")?;
                #[cfg(feature = "gui")]
                {
                    let sizes = crate::reader::Preferences::FONT_SIZES;
                    if !sizes.contains(&px) {
                        let (least, most) = sizes.into_inner();
                        return Err(format!("--font-size: must be between {least} and {most}"));
                    }
                }
                args.font_px = Some(px);
            }
            "--theme" => args.theme = Some(value("--theme")?),
            "--system-fonts" => args.system_fonts = true,
            "--password" => args.password = Some(value("--password")?),
            "-t" | "--tui" => args.terminal = true,
            "--gui" => args.window = true,
            "--no-mouse" => args.no_mouse = true,
            "--language" => args.language = Some(value("--language")?),
            "--text" => args.text = true,
            "--pages" => {
                let mode = value("--pages")?;
                if !matches!(mode.as_str(), "auto" | "1" | "2") {
                    return Err("--pages: expected auto, 1 or 2".into());
                }
                args.pages = Some(mode);
            }
            "--zoom" => {
                let zoom = value("--zoom")?;
                #[cfg(feature = "gui")]
                if crate::pageview::Zoom::from_name(&zoom).is_none() {
                    return Err("--zoom: expected fit-page, fit-width or a percentage (10 to 600)".into());
                }
                args.zoom = Some(zoom);
            }
            "--trim" => args.trim = Some(true),
            "--no-trim" => args.trim = Some(false),
            "--render" => args.render = Some(raw("--render")?.into()),
            "--size" => {
                let text = value("--size")?;
                let size = text.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                args.size = Some(
                    size.filter(|&(w, h)| w >= 100 && h >= 100 && w <= 16384 && h <= 16384)
                        .ok_or("--size: expected WIDTHxHEIGHT between 100 and 16384, e.g. 820x1040")?,
                );
            }
            "--chapter" => args.chapter = Some(ordinal("--chapter", value("--chapter")?)?),
            "--page" => args.page = Some(ordinal("--page", value("--page")?)?),
            option if option.starts_with('-') && option.len() > 1 => {
                return Err(format!("unknown option {option}"))
            }
            _ if book.is_some() => return Err("only one book can be opened at a time".into()),
            _ => book = Some(PathBuf::from(argument)),
        }
    }
    if args.terminal && args.window {
        return Err("--tui and --gui cannot both be asked for".into());
    }
    args.book = book;
    Ok(Parsed::Run(args))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(line: &str) -> Result<Parsed, String> {
        parse(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn the_language_can_be_chosen_and_the_help_names_all() {
        assert!(usage().contains(" en, de, "), "{}", usage());
        let Ok(Parsed::Run(args)) = parse_str("--language ru book.epub") else { panic!("no arguments") };
        assert_eq!(args.language.as_deref(), Some("ru"));
    }

    #[test]
    fn parses_options() {
        let Parsed::Run(args) = parse_str(
            "--font-size 21.5 book.epub --theme dark --pages 2 --render out.png --size 600x800 --chapter 3 --page 1",
        )
        .unwrap() else {
            panic!("expected a run")
        };
        assert_eq!(args.book, Some(PathBuf::from("book.epub")));
        assert_eq!(args.font_px, Some(21.5));
        assert_eq!(args.theme.as_deref(), Some("dark"));
        assert_eq!(args.pages.as_deref(), Some("2"));
        assert_eq!(args.render, Some(PathBuf::from("out.png")));
        assert_eq!(args.size, Some((600, 800)));
        assert_eq!((args.chapter, args.page), (Some(2), Some(0)));
        assert!(!args.terminal && !args.no_mouse);
        let Parsed::Run(args) = parse_str("-t --no-mouse book.fb2").unwrap() else {
            panic!("expected a run")
        };
        assert!(args.terminal && args.no_mouse && !args.window);
        // Without a book: the one read last, which is found out later.
        assert_eq!(
            parse_str("--theme dark"),
            Ok(Parsed::Run(Args { theme: Some("dark".into()), ..Args::default() }))
        );
        assert!(usage().contains("cogitata [OPTIONS] <BOOK>"));
    }

    #[test]
    fn names_of_files_need_not_be_text() {
        use std::os::unix::ffi::OsStringExt;
        // "Книга.epub" as old systems wrote it (Windows-1251).
        let name = || OsString::from_vec(b"\xca\xed\xe8\xe3\xe0.epub".to_vec());
        let Ok(Parsed::Run(args)) = parse([name(), "--render".into(), name()]) else {
            panic!("expected a run")
        };
        assert_eq!((args.book, args.render), (Some(name().into()), Some(name().into())));
        // What has to be text says so.
        assert!(parse(["--theme".into(), name()]).unwrap_err().contains("--theme"));
        assert!(parse([name(), name()]).is_err(), "one book at a time");
    }

    #[test]
    fn reports_mistakes() {
        assert_eq!(parse_str("--help book.epub"), Ok(Parsed::Help));
        assert_eq!(parse_str("-V"), Ok(Parsed::Version));
        for bad in [
            "a.epub b.epub",
            "--bogus a.epub",
            "--tui --gui a.epub",
            "--font-size",
            #[cfg(feature = "gui")]
            "--font-size 500 a.epub",
            "--size 9x9 a.epub",
            "--pages 3 a.epub",
            "--page 0 a.epub",
        ] {
            assert!(parse_str(bad).is_err(), "{bad:?} should be rejected");
        }
    }
}
