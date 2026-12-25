//! What the reader can be asked to do, apart from the keys that ask.

use cogitata_engine::HelpSection;
use cogitata_engine::Press::{Keys, Mouse};
use cogitata_locale::say;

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

/// What the help screen shows. Keep it in step with [`command_for`].
pub const HELP: &[HelpSection] = &[
    HelpSection {
        title: say::HELP_READING,
        entries: &[
            (Keys("Space  PgDn  Right"), say::DO_NEXT_PAGE),
            (Keys("PgUp  Left"), say::DO_PREVIOUS_PAGE),
            (Keys("Down  Up  or  J  K"), say::DO_SCROLL),
            (Keys("Home  End"), say::DO_START_OR_END),
            (Keys("]  or  N"), say::DO_NEXT_CHAPTER),
            (Keys("[  or  P"), say::DO_PREVIOUS_CHAPTER),
            (Keys("G"), say::DO_GO_TO_PLACE),
            (Keys("Backspace"), say::DO_GO_BACK),
        ],
    },
    HelpSection {
        title: say::HELP_LINKS_AND_SEARCH,
        entries: &[
            (Keys("Tab  Shift+Tab"), say::DO_STEP_LINKS),
            (Keys("Enter"), say::DO_FOLLOW_LINK),
            (Keys("/  or  Ctrl+F"), say::DO_SEARCH),
        ],
    },
    HelpSection {
        title: say::HELP_SIDE_PANEL,
        entries: &[
            (Keys("T"), say::DO_CONTENTS),
            (Keys("Shift+B"), say::BOOKMARKS),
            (Keys("A"), say::HIGHLIGHTS_AND_NOTES),
            (Keys("Tab"), say::DO_NEXT_TAB),
            (Keys("Enter"), say::DO_GO_TO_ENTRY),
            (Keys("Del"), say::DO_REMOVE_ENTRY),
        ],
    },
    HelpSection {
        title: say::HELP_MARKS,
        entries: &[
            (Keys("B"), say::DO_BOOKMARK),
            (Mouse(say::AT_DRAG), say::DO_SELECT),
            (Keys("H"), say::DO_HIGHLIGHT_AGAIN),
            (Keys("M"), say::DO_HIGHLIGHT_AND_NOTE),
            (Mouse(say::AT_CLICK_HIGHLIGHT), say::DO_SHOW_NOTE_THEN),
            (Keys("E"), say::DO_EXPORT_MARKS),
            (Keys("Ctrl+C"), say::DO_COPY_SELECTION),
        ],
    },
    HelpSection {
        title: say::HELP_VIEW,
        entries: &[
            (Keys("D"), say::DO_PAGES),
            (Keys("W"), say::DO_TEXT_ACROSS_TERMINAL),
            (Keys("+  and  -"), say::DO_COLUMN),
            (Keys("0"), say::DO_USUAL_WIDTH),
            (Keys("C"), say::DO_TERMINAL_COLOURS),
        ],
    },
    HelpSection {
        title: say::HELP_MOUSE,
        entries: &[
            (Mouse(say::AT_CLICK_LINK), say::DO_FOLLOW),
            (Mouse(say::AT_CLICK_PAGE_EDGE), say::DO_TURN_EITHER_WAY),
            (Mouse(say::AT_WHEEL), say::DO_SCROLL),
            (Mouse(say::AT_CLICK_PROGRESS), say::DO_GO_THERE),
        ],
    },
    HelpSection {
        title: say::HELP_GENERAL,
        entries: &[
            (Keys("?  or  F1"), say::DO_HELP),
            (Keys("Esc"), say::DO_CLOSE),
            (Keys("Ctrl+L"), say::DO_DRAW_AGAIN),
            (Keys("Q"), say::DO_QUIT),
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
