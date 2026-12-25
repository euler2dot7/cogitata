//! What goes to the Java side as text: fields and records, cut by two
//! characters that no title or sentence holds.

/// Between the fields of a record.
pub const FIELD: char = '\u{1f}';
/// Between records.
pub const RECORD: char = '\u{1e}';

/// A record of fields. What could be taken for a cut (any control
/// character, a line break in a title) is made a space.
pub fn record<S: AsRef<str>>(fields: &[S]) -> String {
    let mut out = String::new();
    for (number, field) in fields.iter().enumerate() {
        if number > 0 {
            out.push(FIELD);
        }
        out.extend(field.as_ref().chars().map(|ch| if ch.is_control() { ' ' } else { ch }));
    }
    out
}

/// Records, one after another.
pub fn records(all: impl IntoIterator<Item = String>) -> String {
    let mut out = String::new();
    for (number, one) in all.into_iter().enumerate() {
        if number > 0 {
            out.push(RECORD);
        }
        out.push_str(&one);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_and_records_cannot_be_broken_by_what_is_in_them() {
        assert_eq!(record(&["a\tb", "two\nlines", "c\u{1f}d"]), "a b\u{1f}two lines\u{1f}c d");
        assert_eq!(records(["1".to_owned(), "2".to_owned()]), "1\u{1e}2");
        assert_eq!(records(Vec::new()), "");
    }
}
