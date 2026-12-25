//! What the reader says to people, in the languages it speaks.
//!
//! The texts are in `texts/`, a file for each language; `build.rs` checks
//! them and puts them into the program. To add a language, add its file.
//! To add a text, add it to every file. Each text is in [`say`]: a
//! constant, or a function where something is put in, so that a name
//! that is wrong or something left out does not compile.
//!
//! ```
//! use cogitata_locale::say;
//! assert_eq!(say::COPIED.text(), "Copied");
//! assert_eq!(say::not_found("whale"), "“whale” not found");
//! ```
//!
//! The language is that of the process, set once at its start by the
//! program ([`speak`]); until then it is English. English lies in the
//! program as it is. Another language is unpacked when it is chosen -
//! some kilobytes, once - and a text is then looked up by its number.

use std::borrow::Cow;
use std::fmt::{self, Display, Write};
use std::io;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/texts.rs"));

/// Between two texts of a language, and between the forms of one.
const END: char = '\0';
const FORM: char = '\x1F';

/// One of the texts of [`say`], in whatever language is spoken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text(u16);

impl Text {
    pub fn text(self) -> &'static str {
        spoken().get(self)
    }
}

impl Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.text())
    }
}

impl From<Text> for String {
    fn from(text: Text) -> Self {
        text.text().to_owned()
    }
}

/// How a language chooses among the forms of a counted text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// One, and all others.
    One,
    /// None or one, and all others.
    ZeroOne,
    /// 1, 21, 31...; 2 to 4, 22 to 24...; all others.
    Slavic,
    /// There is one form.
    None,
}

impl Rule {
    fn form(self, count: usize) -> usize {
        match self {
            Self::One => usize::from(count != 1),
            Self::ZeroOne => usize::from(count > 1),
            Self::Slavic => match (count % 10, count % 100) {
                (_, 11..=14) => 2,
                (1, _) => 0,
                (2..=4, _) => 1,
                _ => 2,
            },
            Self::None => 0,
        }
    }
}

/// A language the reader speaks.
#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    /// As in the name of a locale: "pt".
    pub code: &'static str,
    /// What it is called in itself.
    pub name: &'static str,
    rule: Rule,
    /// Its texts; empty for English, which is not packed.
    packed: &'static [u8],
}

impl Language {
    pub fn all() -> &'static [Language] {
        &LANGUAGES
    }

    /// The language of a locale's name: "pt_BR.UTF-8", "ru", "zh-CN".
    pub fn named(locale: &str) -> Option<&'static Language> {
        let mut parts = locale.split(['_', '-', '.', '@']);
        let code = parts.next()?;
        // Chinese is written in two ways; this is the simplified one.
        let traditional = code.eq_ignore_ascii_case("zh")
            && parts.any(|part| ["TW", "HK", "MO", "Hant"].iter().any(|p| part.eq_ignore_ascii_case(p)));
        LANGUAGES.iter().find(|language| language.code.eq_ignore_ascii_case(code) && !traditional)
    }

    /// The language the system is set to, by the rules of its programs
    /// (`variable` reads the environment); English if that is not spoken.
    pub fn of_system(variable: impl Fn(&str) -> Option<String>) -> &'static Language {
        let set = |name: &str| variable(name).filter(|value| !value.is_empty());
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(set).unwrap_or_default();
        let plain = ["", "C", "POSIX"].contains(&locale.split('.').next().unwrap_or_default());
        // A list of languages in order of preference comes first, unless
        // the system is set to none at all.
        let list = if plain { None } else { set("LANGUAGE") }.unwrap_or_default();
        // "C" in the list asks for a program's own words, and ends it.
        let named = |name: &str| match name {
            "C" | "POSIX" => Some(&LANGUAGES[0]),
            _ => Self::named(name),
        };
        let spoken = list.split(':').chain([locale.as_str()]).find_map(named);
        spoken.unwrap_or(&LANGUAGES[0])
    }

    fn texts(&self) -> Option<Texts> {
        if self.packed.is_empty() {
            return Some(Texts { all: ENGLISH, starts: Cow::Borrowed(&ENGLISH_STARTS), rule: self.rule });
        }
        let unpacked = miniz_oxide::inflate::decompress_to_vec(self.packed).ok()?;
        // Kept for as long as the program runs, as English is.
        let all: &'static str = String::from_utf8(unpacked).ok()?.leak();
        let ends = all.match_indices(END).map(|(at, _)| at as u16 + 1);
        let starts: Vec<u16> = std::iter::once(0).chain(ends).collect();
        (starts.len() == COUNT + 1).then_some(Texts { all, starts: starts.into(), rule: self.rule })
    }
}

/// The texts of one language: all as one, and where each starts.
#[derive(Debug)]
struct Texts {
    all: &'static str,
    starts: Cow<'static, [u16]>,
    rule: Rule,
}

impl Texts {
    fn get(&self, Text(number): Text) -> &'static str {
        let number = usize::from(number);
        &self.all[usize::from(self.starts[number])..usize::from(self.starts[number + 1]) - END.len_utf8()]
    }

    /// A text with things put in; the form for `count`, if it has forms.
    fn fill(&self, text: Text, count: Option<usize>, parts: &[&dyn Display]) -> String {
        let mut text = self.get(text);
        if let Some(count) = count {
            text = text.split(FORM).nth(self.rule.form(count)).unwrap_or(text);
        }
        let mut out = String::with_capacity(text.len() + 16);
        // "{0": what was named in braces, by its number.
        let mut pieces = text.split('{');
        out.push_str(pieces.next().unwrap_or_default());
        for piece in pieces {
            let (number, rest) = piece.split_at(1);
            if let Some(part) = number.parse().ok().and_then(|number: usize| parts.get(number)) {
                let _ = write!(out, "{part}");
            }
            out.push_str(rest);
        }
        out
    }
}

static SPOKEN: OnceLock<Texts> = OnceLock::new();

fn spoken() -> &'static Texts {
    SPOKEN.get_or_init(|| LANGUAGES[0].texts().expect("English is not packed"))
}

/// Speak a language from now on. For the start of the program: once
/// something has been said, the language stays.
pub fn speak(language: &Language) {
    if let Some(texts) = language.texts() {
        let _ = SPOKEN.set(texts);
    }
}

fn fill(text: Text, count: Option<usize>, parts: &[&dyn Display]) -> String {
    spoken().fill(text, count, parts)
}

/// The names of keys, as code and the help write them.
const KEYS: [(&str, Text); 19] = [
    ("Space", say::KEY_SPACE),
    ("Backspace", say::KEY_BACKSPACE),
    ("Enter", say::KEY_ENTER),
    ("Tab", say::KEY_TAB),
    ("Shift", say::KEY_SHIFT),
    ("Ctrl", say::KEY_CTRL),
    ("Esc", say::KEY_ESC),
    ("Del", say::KEY_DEL),
    ("Home", say::KEY_HOME),
    ("End", say::KEY_END),
    ("PgUp", say::KEY_PGUP),
    ("PgDn", say::KEY_PGDN),
    ("Up", say::KEY_UP),
    ("Down", say::KEY_DOWN),
    ("Left", say::KEY_LEFT),
    ("Right", say::KEY_RIGHT),
    ("or", say::KEY_OR),
    ("and", say::KEY_AND),
    ("wheel", say::KEY_WHEEL),
];

/// Keys, written as "Shift+Del" or "F  or  F11", in the language spoken.
pub fn keys(written: &'static str) -> Cow<'static, str> {
    // One letter is the key itself.
    if written.len() < 2 {
        return Cow::Borrowed(written);
    }
    let mut out = String::new();
    for part in written.split_inclusive([' ', '+']) {
        let name = part.trim_end_matches([' ', '+']);
        let known = KEYS.iter().find(|(key, _)| *key == name).map(|(_, text)| text.text());
        out.push_str(known.unwrap_or(name));
        out.push_str(&part[name.len()..]);
    }
    Cow::Owned(out)
}

/// A number with a fraction ("1.4"), as the language spoken writes it.
pub fn decimal(number: &str) -> String {
    number.replace('.', say::DECIMAL_POINT.text())
}

/// Where to end a line that is full, given the character that would begin
/// the next: at its end, or, before a mark that closes something, as far
/// back as the mark takes the character it follows down with it. Chinese is
/// written without spaces and can be broken anywhere but there.
pub fn line_end(line: &str, next: char) -> usize {
    let closes = |ch: char| "、，。；：！？）》」』】”’…".contains(ch);
    let mut next = next;
    for (at, ch) in line.char_indices().rev() {
        if !closes(next) {
            return at + ch.len_utf8();
        }
        next = ch;
    }
    // Nothing but marks, or a single character before one.
    line.len()
}

/// What went wrong with a file, for people: in the language spoken for
/// what they can do something about, as the system says it otherwise.
pub fn trouble(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => say::FILE_MISSING.into(),
        io::ErrorKind::PermissionDenied => say::FILE_FORBIDDEN.into(),
        io::ErrorKind::StorageFull => say::DISK_FULL.into(),
        io::ErrorKind::ReadOnlyFilesystem => say::DISK_READ_ONLY.into(),
        _ => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_unpacks_to_all_the_texts() {
        assert_eq!(LANGUAGES[0].code, "en");
        for language in Language::all() {
            let texts = language.texts().unwrap_or_else(|| panic!("{}", language.name));
            assert!((0..COUNT).all(|number| !texts.get(Text(number as u16)).is_empty()), "{}", language.name);
            let said = texts.fill(say_not_found(), None, &[&"кит"]);
            assert!(said.contains("кит") && !said.contains('{'), "{said}");
            let file = texts.fill(say_file_in(), None, &[&"a.md", &"/b"]);
            assert!(file.contains("a.md") && file.contains("/b"), "{file}");
        }
    }

    /// The texts behind the functions, to be filled in any language.
    fn say_not_found() -> Text {
        find("“{0” not found")
    }

    fn say_file_in() -> Text {
        find("{0  (in {1)")
    }

    fn find(english: &str) -> Text {
        let texts = LANGUAGES[0].texts().unwrap();
        (0..COUNT as u16).map(Text).find(|&text| texts.get(text) == english).unwrap()
    }

    #[test]
    fn counted_texts_take_the_form_of_their_count() {
        let forms = |rule: Rule, counts: &[usize]| counts.iter().map(|&n| rule.form(n)).collect::<Vec<_>>();
        assert_eq!(forms(Rule::One, &[0, 1, 2, 21]), [1, 0, 1, 1]);
        assert_eq!(forms(Rule::ZeroOne, &[0, 1, 2, 21]), [0, 0, 1, 1]);
        assert_eq!(
            forms(Rule::Slavic, &[0, 1, 2, 5, 11, 12, 21, 24, 111, 122]),
            [2, 0, 1, 2, 2, 2, 0, 1, 2, 1]
        );
        assert_eq!(forms(Rule::None, &[0, 1, 2]), [0, 0, 0]);
        let all = "{0 день\x1F{0 дня\x1F{0 дней\0";
        let texts = Texts { all, starts: vec![0, all.len() as u16].into(), rule: Rule::Slavic };
        let said = [1usize, 3, 11, 21].map(|n| texts.fill(Text(0), Some(n), &[&n]));
        assert_eq!(said, ["1 день", "3 дня", "11 дней", "21 день"]);
    }

    #[test]
    fn the_language_is_the_systems_or_english() {
        let of = |set: &[(&str, &str)]| {
            let set: Vec<(String, String)> = set.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
            Language::of_system(move |name| set.iter().find(|(key, _)| key == name).map(|(_, v)| v.clone()))
                .code
        };
        assert_eq!(of(&[]), "en");
        assert_eq!(of(&[("LANG", "ru_RU.UTF-8")]), "ru");
        assert_eq!(of(&[("LANG", "ru_RU.UTF-8"), ("LC_MESSAGES", "de_DE")]), "de");
        assert_eq!(of(&[("LANG", "ru_RU.UTF-8"), ("LC_ALL", "C.UTF-8"), ("LANGUAGE", "it")]), "en");
        assert_eq!(
            of(&[("LANG", "nl_NL.UTF-8"), ("LANGUAGE", "nl:fr:en")]),
            "fr",
            "the first that is spoken"
        );
        assert_eq!(of(&[("LANG", "nl_NL.UTF-8")]), "en");
        assert_eq!(of(&[("LANG", "pt_PT.UTF-8")]), "pt");
        assert_eq!((of(&[("LANG", "zh_CN.UTF-8")]), of(&[("LANG", "zh_TW.UTF-8")])), ("zh", "en"));
        assert_eq!(of(&[("LANG", "")]), "en");
        // "C" in the list is the program's own words, whatever comes after.
        assert_eq!(of(&[("LANG", "ru_RU.UTF-8"), ("LANGUAGE", "C")]), "en");
        assert_eq!(of(&[("LANG", "ru_RU.UTF-8"), ("LANGUAGE", "nl:C:de")]), "en");
        assert_eq!(of(&[("LANG", "ru_RU.UTF-8"), ("LANGUAGE", "nl:de:C")]), "de");
        // Chinese as it is written in Taiwan is not spoken, in capitals or not.
        let named = |locale| Language::named(locale).map(|language| language.code);
        assert_eq!(
            [named("ZH_cn"), named("zh_TW"), named("ZH_TW"), named("Zh-Hant")],
            [Some("zh"), None, None, None]
        );
        assert_eq!(decimal("20.5"), "20.5", "in English");
    }

    #[test]
    fn keys_and_troubles_are_said() {
        assert_eq!(keys("Shift+Del"), "Shift+Del");
        assert_eq!(keys("+  and  -  or  Ctrl+wheel"), "+  and  -  or  Ctrl+wheel");
        assert_eq!(keys("]  or  N"), "]  or  N");
        assert_eq!(trouble(&io::ErrorKind::NotFound.into()), "there is no such file or folder");
        assert!(trouble(&io::Error::other("broken pipe")).contains("broken pipe"));
    }
}
