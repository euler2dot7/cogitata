use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::PathBuf;

use cogitata_model::Position;

use crate::{Annotation, AnnotationId, HighlightColor};

/// Persistence for one book's annotations.
///
/// Deliberately tiny - load everything, save everything. A book has at
/// most a few hundred annotations, so whole-file writes are instant and
/// keep every implementation trivially correct.
pub trait AnnotationStore {
    fn load(&self) -> io::Result<Vec<Annotation>>;
    fn save(&self, annotations: &[Annotation]) -> io::Result<()>;
}

/// Keeps annotations for the lifetime of the process only.
#[derive(Debug, Default)]
pub struct MemoryStore {
    saved: RefCell<Vec<Annotation>>,
}

impl AnnotationStore for MemoryStore {
    fn load(&self) -> io::Result<Vec<Annotation>> {
        Ok(self.saved.borrow().clone())
    }

    fn save(&self, annotations: &[Annotation]) -> io::Result<()> {
        *self.saved.borrow_mut() = annotations.to_vec();
        Ok(())
    }
}

/// One tab-separated text file per book.
///
/// ```text
/// # cogitata annotations v1
/// # book: /home/me/books/example.epub
/// id  chapter  block inline byte  block inline byte  colour  created  quote  note
/// ```
///
/// A plain-text format survives the program: it can be read, searched,
/// merged and backed up with ordinary tools.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    /// Free-form description of the book, written as a comment.
    label: String,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>, label: impl Into<String>) -> Self {
        Self { path: path.into(), label: label.into() }
    }
}

impl AnnotationStore for FileStore {
    fn load(&self) -> io::Result<Vec<Annotation>> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(text.lines().filter_map(parse_line).collect()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }

    fn save(&self, annotations: &[Annotation]) -> io::Result<()> {
        if annotations.is_empty() {
            // No annotations, no file.
            return match fs::remove_file(&self.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        let mut out = format!("# cogitata annotations v1\n# book: {}\n", escape(&self.label));
        for a in annotations {
            let fields = [
                a.id.0.to_string(),
                a.chapter.to_string(),
                a.start.block.to_string(),
                a.start.inline.to_string(),
                a.start.byte.to_string(),
                a.end.block.to_string(),
                a.end.inline.to_string(),
                a.end.byte.to_string(),
                a.color.name().to_owned(),
                a.created.to_string(),
                escape(&a.quote),
                escape(&a.note),
            ];
            out.push_str(&fields.join("\t"));
            out.push('\n');
        }
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        // Write-then-rename: a crash never leaves half a file.
        let temporary = self.path.with_extension("tmp");
        fs::write(&temporary, out)?;
        fs::rename(&temporary, &self.path)
    }
}

fn parse_line(line: &str) -> Option<Annotation> {
    if line.starts_with('#') {
        return None;
    }
    let fields: Vec<&str> = line.split('\t').collect();
    let [id, chapter, sb, si, sy, eb, ei, ey, color, created, quote, note] = fields[..] else {
        return None;
    };
    let position = |block: &str, inline: &str, byte: &str| {
        Some(Position { block: block.parse().ok()?, inline: inline.parse().ok()?, byte: byte.parse().ok()? })
    };
    Some(Annotation {
        id: AnnotationId(id.parse().ok()?),
        chapter: chapter.parse().ok()?,
        start: position(sb, si, sy)?,
        end: position(eb, ei, ey)?,
        color: HighlightColor::from_name(color).unwrap_or_default(),
        created: created.parse().unwrap_or(0),
        quote: unescape(quote),
        note: unescape(note),
    })
}

/// Make text safe for one tab-separated field.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            other => out.push(other),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: u64, note: &str) -> Annotation {
        Annotation {
            id: AnnotationId(id),
            chapter: 3,
            start: Position { block: 1, inline: 2, byte: 3 },
            end: Position { block: 4, inline: 5, byte: 6 },
            color: HighlightColor::Blue,
            quote: "tab\there, backslash \\ and\nnewline".into(),
            note: note.into(),
            created: 1_700_000_000,
        }
    }

    #[test]
    fn escaping_round_trips() {
        for text in ["", "plain", "a\tb\nc", "\\", "\\t", "ends with \\", "юникод ✓"] {
            assert_eq!(unescape(&escape(text)), text);
            assert!(!escape(text).contains(['\t', '\n']));
        }
    }

    #[test]
    fn file_store_round_trips_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("cogitata-annotations-test-{}", std::process::id()));
        let store = FileStore::new(dir.join("deep/book.tsv"), "A\tBook");
        assert!(store.load().unwrap().is_empty(), "missing file means no annotations");

        let annotations = vec![sample(1, ""), sample(2, "мысль\nна две строки")];
        store.save(&annotations).unwrap();
        assert_eq!(store.load().unwrap(), annotations);

        // Damaged and foreign lines are skipped, good ones kept.
        let path = dir.join("deep/book.tsv");
        let mut text = fs::read_to_string(&path).unwrap();
        text.push_str("garbage line\n9\tnot\tenough\tfields\n");
        fs::write(&path, text).unwrap();
        assert_eq!(store.load().unwrap(), annotations);

        store.save(&[]).unwrap();
        assert!(!path.exists(), "an empty collection leaves no file behind");
        store.save(&[]).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn memory_store_keeps_what_was_saved() {
        let store = MemoryStore::default();
        store.save(&[sample(7, "n")]).unwrap();
        assert_eq!(store.load().unwrap(), [sample(7, "n")]);
    }
}
