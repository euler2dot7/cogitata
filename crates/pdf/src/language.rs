//! Guessing the language of a text.
//!
//! PDF files rarely say what language they are in, and the reader needs
//! to know in order to hyphenate. For that purpose a rough guess is
//! enough: the script, and for the Latin script the commonest little
//! words of a few languages.

/// The commonest words of each language that the others do not share.
const WORDS: &[(&str, &[&str])] = &[
    ("en", &["the", "and", "of", "to", "that", "is", "with", "for", "was", "this"]),
    ("it", &["di", "che", "il", "non", "della", "per", "sono", "gli", "più", "anche"]),
    ("es", &["el", "los", "las", "del", "por", "una", "con", "para", "como", "pero"]),
    ("fr", &["le", "les", "des", "et", "est", "dans", "pour", "pas", "qui", "une"]),
    ("de", &["der", "die", "und", "das", "ist", "nicht", "den", "mit", "sich", "auch"]),
    ("pt", &["os", "não", "uma", "com", "para", "dos", "mais", "são", "foi", "pelo"]),
];
/// A guess needs at least this many letters to go by.
const MIN_LETTERS: usize = 200;

/// The language `text` is most likely in, as a code such as `ru` or
/// `it`; `None` if there is too little text or nothing fits.
pub(crate) fn guess(text: &str) -> Option<&'static str> {
    let letters = text.chars().filter(|ch| ch.is_alphabetic()).count();
    if letters < MIN_LETTERS {
        return None;
    }
    let cyrillic = text.chars().filter(|ch| matches!(*ch as u32, 0x400..=0x4ff)).count();
    if cyrillic * 2 > letters {
        // Letters that only Ukrainian uses decide between the two.
        let ukrainian = text.chars().filter(|ch| "іїєґІЇЄҐ".contains(*ch)).count();
        return Some(if ukrainian * 100 > cyrillic { "uk" } else { "ru" });
    }
    let lower = text.to_lowercase();
    let mut counts = vec![0usize; WORDS.len()];
    for word in lower.split(|ch: char| !ch.is_alphabetic()).filter(|word| !word.is_empty()) {
        for (index, (_, words)) in WORDS.iter().enumerate() {
            counts[index] += usize::from(words.contains(&word));
        }
    }
    let (best, &count) = counts.iter().enumerate().max_by_key(|&(_, count)| *count)?;
    // The winner must stand clear of the runner-up.
    let second =
        counts.iter().enumerate().filter(|&(index, _)| index != best).map(|(_, &c)| c).max().unwrap_or(0);
    (count >= 8 && count * 2 >= second * 3).then_some(WORDS[best].0)
}

#[cfg(test)]
mod tests {
    use super::guess;

    #[test]
    fn guesses_from_script_and_small_words() {
        let russian =
            "Всякий охотно согласится с тем, что существует значительная разница между восприятиями ума. "
                .repeat(4);
        let italian = "Il libro che non è stato letto per molti anni è della biblioteca; sono gli stessi più volte, anche. ".repeat(4);
        let english =
            "The idea of the book is that this was written for the reader and is to be read with care. "
                .repeat(4);
        let ukrainian =
            "Кожен охоче погодиться з тим, що існує значна різниця між сприйняттями розуму, її їжа є іншою. "
                .repeat(4);
        assert_eq!(guess(&russian), Some("ru"));
        assert_eq!(guess(&italian), Some("it"));
        assert_eq!(guess(&english), Some("en"));
        assert_eq!(guess(&ukrainian), Some("uk"));
        assert_eq!(guess("Too short."), None);
        assert_eq!(guess(&"zxcv qwer asdf ".repeat(40)), None, "letters, but no language");
    }
}
