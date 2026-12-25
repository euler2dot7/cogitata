//! Highlights, notes and bookmarks as a document to read elsewhere.
//!
//! [`to_markdown`] only makes the text. Where it goes is the business of
//! an [`Exporter`], as where annotations are kept is an
//! [`crate::AnnotationStore`]'s.

use std::io;
use std::path::{Path, PathBuf};

use cogitata_locale::say;

use crate::Annotation;

/// Somewhere the notes of a book can be written out to.
pub trait Exporter {
    /// Keep `text`, and say where it is now.
    fn export(&self, text: &str) -> io::Result<PathBuf>;
}

/// Where an export went, for a line of text that may be cut at its end:
/// the name of the file first, then its folder.
pub fn place_of_export(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str()).to_string_lossy();
    match file.parent() {
        Some(folder) => say::file_in(name, folder.display()),
        None => name.into_owned(),
    }
}

/// An annotation with what the book says about its place.
#[derive(Debug, Clone)]
pub struct Entry<'a> {
    pub annotation: &'a Annotation,
    /// The title of the part of the book it is in; `None` before the
    /// first one.
    pub section: Option<&'a str>,
    /// Its page, as it is to be read ("12", "12 of 340").
    pub page: String,
}

/// A book's annotations as Markdown: the highlights with their notes
/// under the titles of the parts they are in, then the bookmarks.
/// `entries` are in reading order. `None` if there are none.
pub fn to_markdown(title: &str, authors: &[String], entries: &[Entry<'_>]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let mut out = format!("# {}\n", escaped(title));
    if !authors.is_empty() {
        out.push_str(&format!("\n{}\n", escaped(&authors.join(", "))));
    }
    let (bookmarks, highlights): (Vec<_>, Vec<_>) =
        entries.iter().partition(|entry| entry.annotation.is_bookmark());
    if !highlights.is_empty() {
        out.push_str(&format!("\n## {}\n", say::HIGHLIGHTS_AND_NOTES));
    }
    let mut section = None;
    for entry in highlights {
        if entry.section != section {
            section = entry.section;
            out.push_str(&format!(
                "\n### {}\n",
                escaped(section.unwrap_or(say::BEFORE_FIRST_SECTION.text()))
            ));
        }
        out.push('\n');
        for line in lines(&entry.annotation.quote) {
            out.push_str(&format!("> {}\n>\n", escaped(line)));
        }
        out.push_str(&format!("> — {}\n", say::on_page(&entry.page)));
        if entry.annotation.has_note() {
            // The reader's own lines stay lines.
            let note: Vec<String> = lines(&entry.annotation.note).map(escaped).collect();
            out.push_str(&format!("\n**{}** {}\n", say::NOTE_HEADING, note.join("\\\n")));
        }
    }
    if !bookmarks.is_empty() {
        out.push_str(&format!("\n## {}\n\n", say::BOOKMARKS));
    }
    for entry in bookmarks {
        let label = escaped(&entry.annotation.quote);
        let dash = if label.is_empty() { "" } else { " — " };
        out.push_str(&format!("- {label}{dash}{}\n", say::on_page(&entry.page)));
    }
    Some(out)
}

/// The lines of a text that have something on them.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim().is_empty())
}

/// A text as one line that Markdown shows as it is written: nothing in
/// it is taken for a heading, a list, emphasis, a link or HTML.
fn escaped(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::with_capacity(text.len() + 8);
    // "12." and "12)" at the start of a line would begin a list.
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let mut before = ' ';
    for (at, ch) in text.char_indices() {
        let special = match ch {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '~' => true,
            // A heading's start, and the end of one ("Title #").
            '#' => before == ' ',
            '>' | '-' | '+' | '=' => at == 0,
            '.' | ')' => at == digits && digits > 0,
            // "&amp;" would be shown as "&".
            '&' => text[at + 1..].starts_with(|next: char| next.is_ascii_alphanumeric() || next == '#'),
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(ch);
        before = ch;
    }
    out
}

#[cfg(test)]
mod tests {
    use cogitata_model::Position;

    use super::*;
    use crate::{AnnotationId, HighlightColor};

    fn annotation(quote: &str, note: &str, bookmark: bool) -> Annotation {
        let end = Position { byte: if bookmark { 0 } else { 9 }, ..Position::default() };
        Annotation {
            id: AnnotationId(1),
            chapter: 0,
            start: Position::default(),
            end,
            color: HighlightColor::Yellow,
            quote: quote.into(),
            note: note.into(),
            created: 0,
        }
    }

    #[test]
    fn highlights_are_under_their_sections_and_bookmarks_at_the_end() {
        let marks = [
            annotation("Before all.", "", false),
            annotation("A place", "", true),
            annotation("First line\nand second", "Mine.\n\nTwo lines", false),
            annotation("Same part", " ", false),
            annotation("", "", true),
            annotation("Other part", "", false),
        ];
        let sections = [None, None, Some("One"), Some("One"), Some("One"), Some("Two")];
        let entries: Vec<Entry<'_>> = marks
            .iter()
            .zip(sections)
            .enumerate()
            .map(|(n, (annotation, section))| Entry { annotation, section, page: format!("{} of 9", n + 1) })
            .collect();
        let text = to_markdown("A Book", &["Ann".into(), "Bob".into()], &entries).unwrap();
        let expected = "\
# A Book

Ann, Bob

## Highlights and notes

> Before all.
>
> — page 1 of 9

### One

> First line
>
> and second
>
> — page 3 of 9

**Note:** Mine.\\
Two lines

> Same part
>
> — page 4 of 9

### Two

> Other part
>
> — page 6 of 9

## Bookmarks

- A place — page 2 of 9
- page 5 of 9
";
        assert_eq!(text, expected);
        assert_eq!(to_markdown("A Book", &[], &[]), None);
        // Only bookmarks: no heading for highlights that are not there.
        let only = to_markdown("", &[], &entries[1..2]).unwrap();
        assert!(!only.contains("Highlights") && only.contains("## Bookmarks"));
    }

    #[test]
    fn nothing_in_a_text_is_taken_for_markdown() {
        for (written, wanted) in [
            ("# no heading", "\\# no heading"),
            ("C# and #tag #", "C# and \\#tag \\#"),
            ("- no list", "\\- no list"),
            ("1984. A year (12) 3.5", "1984\\. A year (12) 3.5"),
            ("1) one", "1\\) one"),
            ("*a* _b_ `c` ~~d~~", "\\*a\\* \\_b\\_ \\`c\\` \\~\\~d\\~\\~"),
            ("[x](http://y) <b>", "\\[x\\](http://y) \\<b>"),
            ("R&D, A & B, &amp; &#8212;", "R\\&D, A & B, \\&amp; \\&#8212;"),
            ("> quoted", "\\> quoted"),
            ("---", "\\---"),
            ("===", "\\==="),
            ("\t    code\u{a0}here ", "code here"),
            ("a\\b", "a\\\\b"),
            ("Обычный — текст.", "Обычный — текст."),
        ] {
            assert_eq!(escaped(written), wanted);
        }
    }
}
