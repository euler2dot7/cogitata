//! User intentions, decoupled from the keys that trigger them.

use cogitata_engine::Press::{Keys, Mouse};
use cogitata_engine::{HelpSection, PageMode};
use cogitata_locale::say;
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

/// What the help screen (`?`) shows. Keep it in step with [`command_for`].
pub const HELP: &[HelpSection] = &[
    HelpSection {
        title: say::HELP_READING,
        entries: &[
            (Keys("Space  PgDn  Right"), say::DO_NEXT_PAGE),
            (Keys("Shift+Space  PgUp  Left"), say::DO_PREVIOUS_PAGE),
            (Keys("Down  Up  or  J  K"), say::DO_SCROLL),
            (Keys("Home  End"), say::DO_START_OR_END),
            (Keys("]  or  N"), say::DO_NEXT_CHAPTER),
            (Keys("[  or  P"), say::DO_PREVIOUS_CHAPTER),
            (Keys("Backspace"), say::DO_GO_BACK),
            (Keys("Shift+Backspace"), say::DO_GO_FORWARD),
            (Keys("G"), say::DO_GO_TO_PAGE_OR_SHARE),
        ],
    },
    HelpSection {
        title: say::HELP_SIDEBAR,
        entries: &[
            (Keys("T"), say::DO_CONTENTS),
            (Keys("Shift+B"), say::BOOKMARKS),
            (Keys("A"), say::HIGHLIGHTS_AND_NOTES),
            (Keys("L"), say::DO_FOUND_PLACES),
            (Keys("Tab"), say::DO_NEXT_TAB),
            (Keys("Enter"), say::DO_GO_TO_ENTRY),
            (Keys("Right  Left"), say::DO_OPEN_OR_CLOSE_PART),
            (Mouse(say::AT_CLICK_ARROW), say::DO_FOLD),
            (Keys("Del"), say::DO_REMOVE_ENTRY),
        ],
    },
    HelpSection {
        title: say::HELP_VIEW,
        entries: &[
            (Keys("V"), say::DO_APPEARANCE),
            (Keys("F10"), say::DO_MENU),
            (Keys("D"), say::DO_PAGES),
            (Keys("W"), say::DO_TEXT_ACROSS),
            (Keys("/  or  Ctrl+F"), say::DO_SEARCH),
            (Keys("+  and  -"), say::DO_TEXT_SIZE),
            (Keys("0"), say::DO_USUAL_TEXT_SIZE),
            (Keys("C"), say::DO_COLOURS),
            (Keys("F  or  F11"), say::DO_FULL_SCREEN),
        ],
    },
    HelpSection {
        title: say::HELP_FIXED_PAGES,
        entries: &[
            (Keys("W"), say::DO_FIT),
            (Keys("X"), say::DO_TRIM),
            (Keys("/  or  Ctrl+F"), say::DO_SEARCH),
            (Mouse(say::AT_DRAG_OVER_TEXT), say::DO_SELECT_ON_PAGE),
            (Mouse(say::AT_DOUBLE_CLICK), say::DO_SELECT_WORD),
            (Keys("Shift+D"), say::DO_PAIRS),
            (Keys("+  and  -  or  Ctrl+wheel"), say::DO_ZOOM),
            (Keys("0"), say::DO_WHOLE_PAGE),
            (Mouse(say::AT_DRAG_BESIDE_TEXT), say::DO_MOVE_PAGE),
            (Keys("G"), say::DO_GO_TO_PAGE),
        ],
    },
    HelpSection {
        title: say::HIGHLIGHTS_AND_NOTES,
        entries: &[
            (Mouse(say::AT_DRAG), say::DO_SELECT_TEXT),
            (Keys("H"), say::DO_HIGHLIGHT),
            (Keys("M"), say::DO_HIGHLIGHT_AND_NOTE),
            (Mouse(say::AT_CLICK_HIGHLIGHT), say::DO_SHOW_NOTE),
            (Keys("H  M  Del"), say::DO_CHANGE_HIGHLIGHT),
            (Keys("E"), say::DO_EXPORT),
        ],
    },
    HelpSection {
        title: say::HELP_MOUSE,
        entries: &[
            (Mouse(say::AT_TOP_EDGE), say::DO_SHOW_BAR),
            (Mouse(say::AT_PANEL_EDGE), say::DO_RESIZE_PANEL),
            (Mouse(say::AT_PIN), say::DO_KEEP_PANEL),
            (Mouse(say::AT_BOTTOM_EDGE), say::DO_PROGRESS_LINE),
            (Mouse(say::AT_CLICK_LINK), say::DO_FOLLOW),
            (Mouse(say::AT_RIGHT_BUTTON), say::DO_CONTEXT_MENU),
            (Mouse(say::AT_NOTE_NUMBER), say::DO_NOTE_BOX),
            (Mouse(say::AT_CLICK_NOTE_NUMBER), say::DO_NOTE_PAGE),
            (Mouse(say::AT_DOUBLE_CLICK), say::DO_SELECT_WORD),
            (Mouse(say::AT_SIDE_EDGE), say::DO_TURN_PAGE),
            (Mouse(say::AT_WHEEL), say::DO_SCROLL),
        ],
    },
    HelpSection {
        title: say::HELP_GENERAL,
        entries: &[
            (Keys("O"), say::DO_OPEN_ANOTHER),
            (Mouse(say::AT_DROP_FILE), say::DO_OPEN_DROPPED),
            (Keys("B"), say::DO_BOOKMARK),
            (Keys("?  or  F1"), say::DO_HELP),
            (Keys("Esc"), say::DO_CLOSE),
            (Keys("Q"), say::DO_QUIT),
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
