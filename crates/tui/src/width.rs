//! How many cells of a terminal a character takes.

/// 0 for characters that take no room of their own (accents put on the
/// letter before, invisible marks), 2 for the wide characters of East
/// Asian scripts and for pictographs, 1 for everything else.
///
/// The tables are short on purpose: they cover what books are printed
/// in, not every corner of Unicode.
pub fn cell_width(ch: char) -> usize {
    let code = ch as u32;
    if code < 0x300 {
        // Controls and the soft hyphen (shown only where a line breaks).
        return usize::from(!(code < 0x20 || (0x7F..0xA0).contains(&code) || code == 0xAD));
    }
    if is_mark(code) {
        0
    } else if is_wide(code) {
        2
    } else {
        1
    }
}

/// Whether a character is drawn over the one before it.
pub fn is_combining(ch: char) -> bool {
    let code = ch as u32;
    code >= 0x300 && is_mark(code)
}

fn is_mark(code: u32) -> bool {
    matches!(code,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2
        | 0x05C4..=0x05C5 | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC
        | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200B..=0x200F | 0x2028..=0x202E
        | 0x2060..=0x2064 | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0xFEFF)
}

fn is_wide(code: u32) -> bool {
    matches!(code,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1F64F | 0x1F900..=0x1F9FF
        | 0x20000..=0x3FFFD)
}

/// The width of a string in cells.
pub fn text_width(text: &str) -> usize {
    text.chars().map(cell_width).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths() {
        assert_eq!(cell_width('a'), 1);
        assert_eq!(cell_width('ж'), 1);
        assert_eq!(cell_width('—'), 1);
        assert_eq!(cell_width('\u{a0}'), 1, "a no-break space is a space");
        assert_eq!(cell_width('\u{ad}'), 0, "a soft hyphen shows only at a break");
        assert_eq!(cell_width('\u{301}'), 0, "a stress mark sits on its vowel");
        assert_eq!(cell_width('\n'), 0);
        assert_eq!(cell_width('漢'), 2);
        assert_eq!(cell_width('한'), 2);
        assert_eq!(text_width("замо\u{301}к"), 5);
        assert!(is_combining('\u{301}') && !is_combining('\u{ad}') && !is_combining('a'));
    }
}
