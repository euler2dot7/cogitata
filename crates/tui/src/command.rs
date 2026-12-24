//! What the reader can be asked to do, apart from the keys that ask.

use crate::input::Key;

/// Something the user wants done. Keys are turned into commands in one
/// place ([`command_for`]); the reader carries commands out and never
/// looks at a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    LineDown,
    LineUp,
    PageDown,
    PageUp,
    /// The start of the book, or the top of a list.
    First,
    /// The end of the book, or the bottom of a list.
    Last,
    NextChapter,
    PrevChapter,
    /// Return to where the last jump was made from.
    Back,
    /// The next link on the page, or the next tab of the side panel.
    Next,
    /// The link before, or the tab before.
    Previous,
    /// Open or close the side panel at its contents, its bookmarks, its
    /// highlights.
    Contents,
    Bookmarks,
    Highlights,
    /// Bookmark the page in view, or remove its bookmark.
    Bookmark,
    /// Highlight the selected text, or change a highlight's colour.
    Highlight,
    /// Write a note on the selected text or on a highlight.
    Note,
    /// Write the highlights, notes and bookmarks out to a file.
    Export,
    /// Remove the highlight or the list entry in focus.
    Delete,
    Confirm,
    Cancel,
    /// A wider or narrower column of text, or the usual one again.
    Wider,
    Narrower,
    WidthReset,
    /// Text across the whole terminal, or in a column.
    FullWidth,
    NextTheme,
    /// One page, two side by side, or whichever fits.
    PageMode,
    /// Ask for words to look for.
    Search,
    /// Ask for a page of the book (or a share of it, in percent).
    GoTo,
    /// Copy the selected text; with none selected, leave.
    Copy,
    Help,
    /// Draw everything again.
    Redraw,
    Quit,
}

/// The Latin letter on the same key as a Cyrillic one, on the standard
/// Russian layout; other characters as they are. A terminal sends
/// letters, not keys: without this the reader would stop answering
/// whenever the keyboard is switched to Russian.
pub fn latin(ch: char) -> char {
    const CYRILLIC: &str = "йцукенгшщзхъфывапролджэячсмитьбюЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ";
    const LATIN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>";
    CYRILLIC.chars().zip(LATIN.chars()).find(|&(cyrillic, _)| cyrillic == ch).map_or(ch, |(_, latin)| latin)
}

/// The command a key stands for while reading.
pub fn command_for(key: Key, shift: bool) -> Option<Command> {
    use Command::*;
    Some(match key {
        Key::PageDown | Key::Right => PageDown,
        Key::PageUp | Key::Left => PageUp,
        Key::Down => LineDown,
        Key::Up => LineUp,
        Key::Home => First,
        Key::End => Last,
        Key::Backspace => Back,
        Key::Tab if shift => Previous,
        Key::Tab => Next,
        Key::Delete => Delete,
        Key::Enter => Confirm,
        Key::Esc => Cancel,
        Key::F(1) => Help,
        Key::Ctrl('f') => Search,
        Key::Ctrl('c') => Copy,
        Key::Ctrl('l') => Redraw,
        Key::Char(ch) => match latin(ch) {
            ' ' => PageDown,
            'j' => LineDown,
            'k' => LineUp,
            'n' | ']' => NextChapter,
            'p' | '[' => PrevChapter,
            't' => Contents,
            'B' => Bookmarks,
            'b' => Bookmark,
            'a' => Highlights,
            'h' => Highlight,
            'm' => Note,
            'e' => Export,
            'c' => NextTheme,
            'd' => PageMode,
            'w' => FullWidth,
            'g' => GoTo,
            '+' | '=' => Wider,
            '-' => Narrower,
            '0' => WidthReset,
            '/' => Search,
            '?' => Help,
            'q' => Quit,
            _ => return None,
        },
        _ => return None,
    })
}

/// A group of related entries on the help screen.
#[derive(Debug)]
pub struct HelpSection {
    pub title: &'static str,
    /// (keys, what they do).
    pub entries: &'static [(&'static str, &'static str)],
}

/// What the help screen shows. Keep it in step with [`command_for`].
pub const HELP: &[HelpSection] = &[
    HelpSection {
        title: "Reading",
        entries: &[
            ("Space  PgDn  Right", "Next page"),
            ("PgUp  Left", "Previous page"),
            ("Down  Up  or  J  K", "Scroll a line"),
            ("Home  End", "Start or end of the book"),
            ("]  or  N", "Next chapter"),
            ("[  or  P", "Previous chapter"),
            ("G", "Go to a page (or 40%)"),
            ("Backspace", "Back to where you were before a jump"),
        ],
    },
    HelpSection {
        title: "Links and search",
        entries: &[
            ("Tab  Shift+Tab", "Next or previous link on the page"),
            ("Enter", "Follow the link"),
            ("/  or  Ctrl+F", "Search; then Enter or N next, P previous"),
        ],
    },
    HelpSection {
        title: "Side panel",
        entries: &[
            ("T", "Table of contents"),
            ("Shift+B", "Bookmarks"),
            ("A", "Highlights and notes"),
            ("Tab", "Next tab"),
            ("Enter", "Go to the selected entry"),
            ("Del", "Remove the selected bookmark or highlight"),
        ],
    },
    HelpSection {
        title: "Marks",
        entries: &[
            ("B", "Bookmark this page, or remove its bookmark"),
            ("Drag", "Select text (what a search finds is selected too)"),
            ("H", "Highlight the selection; again for another colour"),
            ("M", "Highlight and write a note"),
            ("Click a highlight", "Show its note; then H, M or Del"),
            ("E", "Export all marks to a file beside the book"),
            ("Ctrl+C", "Copy the selection"),
        ],
    },
    HelpSection {
        title: "View",
        entries: &[
            ("D", "Pages: automatic, one or two"),
            ("W", "Text across the whole terminal, or in a column"),
            ("+  and  -", "Wider or narrower column"),
            ("0", "The usual width"),
            ("C", "Colours: the terminal's, light, sepia or dark"),
        ],
    },
    HelpSection {
        title: "Mouse",
        entries: &[
            ("Click a link", "Follow it"),
            ("Click a page edge", "Previous or next page"),
            ("Wheel", "Scroll a line"),
            ("Click the progress line", "Go there"),
        ],
    },
    HelpSection {
        title: "General",
        entries: &[
            ("?  or  F1", "This help"),
            ("Esc", "Close or cancel"),
            ("Ctrl+L", "Draw again"),
            ("Q", "Quit"),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_answer_in_either_alphabet() {
        assert_eq!(latin('й'), 'q');
        assert_eq!(latin('И'), 'B');
        assert_eq!(latin('q'), 'q');
        let typed = |ch| command_for(Key::Char(ch), false);
        assert_eq!(typed('q'), Some(Command::Quit));
        assert_eq!(typed('й'), Some(Command::Quit));
        assert_eq!(typed('е'), Some(Command::Contents));
        assert_eq!(typed('B'), Some(Command::Bookmarks));
        assert_eq!(typed('и'), Some(Command::Bookmark));
        assert_eq!(typed('z'), None);
        assert_eq!(command_for(Key::Tab, true), Some(Command::Previous));
    }
}
