//! User intentions, decoupled from the keys that trigger them.

use cogitata_engine::PageMode;
use winit::keyboard::KeyCode;

use crate::look::{Margins, Spacing, Typeface};

/// Something the user wants done. Input handlers produce commands; the
/// reader executes them. Rebinding keys, adding a toolbar or scripting the
/// reader only needs another producer of these values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    LineDown,
    LineUp,
    PageDown,
    PageUp,
    /// The arrow keys to the right and to the left: the next page and
    /// the one before; in the contents, open a branch and close it.
    Right,
    Left,
    /// Start of the chapter / top of a list.
    First,
    /// Next chapter / bottom of a list.
    Last,
    NextChapter,
    PrevChapter,
    /// Return from a followed link.
    Back,
    /// Undo "back": go again to where it was made from.
    Forward,
    /// Open or close the sidebar where it was last left.
    Sidebar,
    /// Open the sidebar, or move to its next tab.
    NextTab,
    /// Open or close the sidebar's table of contents.
    Contents,
    /// Open or close the sidebar's list of bookmarks.
    Bookmarks,
    /// Open or close the sidebar's list of highlights and notes.
    Highlights,
    /// Bookmark the page in view, or remove its bookmark.
    Bookmark,
    /// Highlight the selected text, or change a highlight's colour.
    Highlight,
    /// Write a note on the selected text or on a highlight.
    Note,
    /// Write the highlights, notes and bookmarks out to a file.
    Export,
    /// Remove the highlight in focus.
    Delete,
    Confirm,
    Cancel,
    FontLarger,
    FontSmaller,
    FontReset,
    NextTheme,
    /// Next page mode: automatic, one page, two pages.
    PageMode,
    /// Next way of fitting fixed pages: whole page, width, text.
    Fit,
    /// Ask for the number of a page to go to.
    GoToPage,
    /// Leave out the empty margins of fixed pages, or show them again.
    Trim,
    /// In pairs of fixed pages, let the first stand alone, or not.
    Cover,
    /// Ask for words to look for.
    Search,
    /// Open or close the list of all the places where they stand.
    Results,
    /// Copy the selected text.
    Copy,
    /// Choices of the menu of the right mouse button, about what was
    /// under the pointer when it came up: look for the selected text;
    /// go where the link leads; copy the address the link leads to.
    SearchSelection,
    FollowLink,
    CopyLink,
    /// Open the menu of what else there is to do.
    Menu,
    /// Open the panel of how the book looks, or close it.
    Appearance,
    /// Choices of that panel, each a state rather than
    /// a step: a theme by its number, how fixed pages are fitted, how
    /// many pages are shown, text across the window or in a column.
    SetTheme(u8),
    FitPage,
    FitWidth,
    Pages(PageMode),
    TextWidth(bool),
    Typeface(Typeface),
    Spacing(Spacing),
    Margins(Margins),
    Fullscreen,
    /// Show the books that can be opened: those read before, and the
    /// folders to look for others in.
    Open,
    /// Show or hide the list of keys.
    Help,
    Quit,
}

impl Command {
    /// Whether this changes how the book looks: the panel of that stays
    /// open for it, and shows what has changed.
    pub fn is_about_looks(self) -> bool {
        use Command::*;
        matches!(
            self,
            FontLarger
                | FontSmaller
                | FontReset
                | NextTheme
                | PageMode
                | Fit
                | Trim
                | Cover
                | SetTheme(_)
                | FitPage
                | FitWidth
                | Pages(_)
                | TextWidth(_)
                | Typeface(_)
                | Spacing(_)
                | Margins(_)
        )
    }
}

/// The command for a typed character, for the bindings that are about the
/// character rather than the key: `?` sits on different keys in different
/// layouts (Shift+/ in the US, Shift+' in Italy, Shift+7 in Russia), and
/// so do `+` and `-` (in Italy and Germany `+` is the key that is `]` in
/// the US, and `-` the one that is `/`).
pub fn command_for_text(text: &str) -> Option<Command> {
    match text {
        "?" => Some(Command::Help),
        "/" => Some(Command::Search),
        "+" => Some(Command::FontLarger),
        "-" => Some(Command::FontSmaller),
        _ => None,
    }
}

/// A group of related entries on the help screen.
pub struct HelpSection {
    pub title: &'static str,
    /// (keys, what they do).
    pub entries: &'static [(&'static str, &'static str)],
}

/// What the help screen (`?`) shows. Keep it in step with [`command_for`].
pub const HELP: &[HelpSection] = &[
    HelpSection {
        title: "Reading",
        entries: &[
            ("Space  PgDn  Right", "Next page"),
            ("Shift+Space  PgUp  Left", "Previous page"),
            ("Down  Up  or  J  K", "Scroll a line"),
            ("Home  End", "Start or end of the book"),
            ("]  or  N", "Next chapter"),
            ("[  or  P", "Previous chapter"),
            ("Backspace", "Back to where you were before a jump"),
            ("Shift+Backspace", "Forward again, after going back"),
            ("G", "Go to a page by its number (or 40%: so far into the book)"),
        ],
    },
    HelpSection {
        title: "Sidebar",
        entries: &[
            ("T", "Table of contents"),
            ("Shift+B", "Bookmarks"),
            ("A", "Highlights and notes"),
            ("L", "All the places found by a search"),
            ("Tab", "Next tab"),
            ("Enter", "Go to the selected entry"),
            ("Right  Left", "Contents: open a part, or close it"),
            ("Click the small arrow", "Open or close a part of the contents"),
            ("Del", "Remove the selected bookmark or highlight"),
        ],
    },
    HelpSection {
        title: "View",
        entries: &[
            ("V", "Appearance: colours, text size, font, spacing, pages"),
            ("F10", "Menu: search, go to, open a book, help"),
            ("D", "Pages: automatic, one or two"),
            ("W", "Text across the whole window, or in a column"),
            ("/  or  Ctrl+F", "Search; then Enter or N next, P previous"),
            ("+  and  -", "Larger or smaller text"),
            ("0", "Default text size"),
            ("C", "Colours: light, sepia or dark (night)"),
            ("F  or  F11", "Full screen"),
        ],
    },
    HelpSection {
        title: "PDF and DjVu pages",
        entries: &[
            ("W", "Fit the whole page, or its width"),
            ("X", "Trim the empty margins: the text fills the window"),
            ("/  or  Ctrl+F", "Search; then Enter or N next, P previous"),
            ("Drag over text", "Select it; Ctrl+C copies, H highlights, M notes"),
            ("Double click", "Select a word"),
            ("Shift+D", "Pairs: cover alone (as in a book), or from page 1"),
            ("+  and  -  or  Ctrl+wheel", "Zoom in or out"),
            ("0", "Back to the whole page"),
            ("Drag beside the text", "Move the page"),
            ("G", "Go to a page by its number"),
        ],
    },
    HelpSection {
        title: "Highlights and notes",
        entries: &[
            ("Drag", "Select text"),
            ("H", "Highlight the selection"),
            ("M", "Highlight and write a note"),
            ("Click a highlight", "Show its note"),
            ("H  M  Del", "Recolour, annotate or remove it"),
            ("E", "Export highlights, notes and bookmarks to a file beside the book"),
        ],
    },
    HelpSection {
        title: "Mouse",
        entries: &[
            ("Move to the top edge", "Show the bar: panel, appearance, bookmark, menu"),
            ("Drag the panel's edge", "Make the side panel wider or narrower"),
            ("Click the pin", "Keep the side panel open beside the page"),
            ("Move to the bottom edge", "Chapters on the progress line; click to go"),
            ("Click a link", "Follow it"),
            ("Right button", "A menu for what is under the pointer"),
            ("Pointer on a note's number", "The note in a box; the wheel moves it"),
            ("Click a note's number", "The note on a page of its own; Esc returns"),
            ("Double click", "Select a word"),
            ("Move to the left or right edge", "A band with an arrow; click it to turn the page"),
            ("Wheel", "Scroll a line"),
        ],
    },
    HelpSection {
        title: "General",
        entries: &[
            ("O", "Open another book: those read before, or from a folder"),
            ("Drop a file on the window", "Open it"),
            ("B", "Bookmark this page, or remove its bookmark"),
            ("?  or  F1", "This help"),
            ("Esc", "Close or cancel"),
            ("Q", "Quit"),
        ],
    },
];

/// The default key bindings.
///
/// Bindings use *physical* keys, so they work the same under any keyboard
/// layout (a Cyrillic layout still has its "Q" key where QWERTY has it).
pub fn command_for(key: KeyCode, shift: bool) -> Option<Command> {
    use Command::*;
    Some(match key {
        KeyCode::Space if shift => PageUp,
        KeyCode::Space | KeyCode::PageDown => PageDown,
        KeyCode::PageUp => PageUp,
        KeyCode::ArrowRight => Right,
        KeyCode::ArrowLeft => Left,
        KeyCode::ArrowDown | KeyCode::KeyJ => LineDown,
        KeyCode::ArrowUp | KeyCode::KeyK => LineUp,
        KeyCode::Home => First,
        KeyCode::End => Last,
        KeyCode::BracketRight | KeyCode::KeyN => NextChapter,
        KeyCode::BracketLeft | KeyCode::KeyP => PrevChapter,
        KeyCode::Backspace if shift => Forward,
        KeyCode::Backspace => Back,
        KeyCode::Tab => NextTab,
        KeyCode::KeyT => Contents,
        KeyCode::KeyB if shift => Bookmarks,
        KeyCode::KeyB => Bookmark,
        KeyCode::KeyA => Highlights,
        KeyCode::KeyH => Highlight,
        KeyCode::KeyM => Note,
        KeyCode::KeyE => Export,
        KeyCode::Delete => Delete,
        KeyCode::Enter | KeyCode::NumpadEnter => Confirm,
        KeyCode::Escape => Cancel,
        KeyCode::Equal | KeyCode::NumpadAdd => FontLarger,
        KeyCode::Minus | KeyCode::NumpadSubtract => FontSmaller,
        KeyCode::Digit0 | KeyCode::Numpad0 => FontReset,
        KeyCode::KeyC => NextTheme,
        KeyCode::KeyD if shift => Cover,
        KeyCode::KeyD => PageMode,
        KeyCode::KeyX => Trim,
        KeyCode::KeyV => Appearance,
        KeyCode::F10 | KeyCode::ContextMenu => Menu,
        KeyCode::KeyW => Fit,
        KeyCode::KeyG => GoToPage,
        KeyCode::KeyL => Results,
        KeyCode::KeyO => Open,
        KeyCode::F1 => Help,
        KeyCode::KeyF | KeyCode::F11 => Fullscreen,
        KeyCode::KeyQ => Quit,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a key press does: the character it types decides before the
    /// key that typed it, as the window has it.
    fn pressed(key: KeyCode, shift: bool, text: &str) -> Option<Command> {
        command_for_text(text).or_else(|| command_for(key, shift))
    }

    #[test]
    fn plus_and_minus_are_the_characters_wherever_their_keys_are() {
        // A US keyboard: `-`, and `+` with Shift on the key of `=`.
        assert_eq!(pressed(KeyCode::Minus, false, "-"), Some(Command::FontSmaller));
        assert_eq!(pressed(KeyCode::Equal, true, "+"), Some(Command::FontLarger));
        assert_eq!(pressed(KeyCode::Equal, false, "="), Some(Command::FontLarger));
        assert_eq!(pressed(KeyCode::BracketRight, false, "]"), Some(Command::NextChapter));
        assert_eq!(pressed(KeyCode::Slash, false, "/"), Some(Command::Search));
        // An Italian or German one: `+` is where `]` is in the US, `-`
        // where `/` is.
        assert_eq!(pressed(KeyCode::BracketRight, false, "+"), Some(Command::FontLarger));
        assert_eq!(pressed(KeyCode::Slash, false, "-"), Some(Command::FontSmaller));
        // A Russian one types other letters on the same keys: the keys
        // still count.
        assert_eq!(pressed(KeyCode::KeyQ, false, "\u{439}"), Some(Command::Quit));
        assert_eq!(pressed(KeyCode::Minus, false, "-"), Some(Command::FontSmaller));
        assert_eq!(pressed(KeyCode::NumpadAdd, false, "+"), Some(Command::FontLarger));
    }
}
