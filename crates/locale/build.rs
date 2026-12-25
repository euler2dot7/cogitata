//! Reads `texts/*.txt` and writes what `src/lib.rs` includes: a constant
//! or a function for every text, the English texts as they are, and the
//! other languages packed.
//!
//! A translation is checked here, so that a wrong one never gets into a
//! program: a text missing or unknown, something put in that English
//! does not have, a wrong number of forms, a text longer than its room.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// The rules for the forms of a counted text: name, variant, forms.
const RULES: [(&str, &str, usize); 4] =
    [("one", "One", 2), ("zero-one", "ZeroOne", 2), ("slavic", "Slavic", 3), ("none", "None", 1)];

/// Between two texts of a language, and between the forms of one.
const END: char = '\0';
const FORM: char = '\x1F';

/// One line of a file: a name, the room it has, the text.
struct Entry {
    name: String,
    room: Option<usize>,
    text: String,
}

struct File {
    code: String,
    language: String,
    rule: (&'static str, &'static str, usize),
    /// In the order of the file, with the section each is in.
    entries: Vec<(String, Entry)>,
}

fn main() {
    let folder = Path::new("texts");
    println!("cargo:rerun-if-changed=texts");
    println!("cargo:rerun-if-changed=build.rs");
    let mut paths: Vec<PathBuf> =
        fs::read_dir(folder).expect("the folder of texts").map(|entry| entry.unwrap().path()).collect();
    paths.retain(|path| path.extension().is_some_and(|ending| ending == "txt"));
    paths.sort();
    let files: Vec<File> = paths.iter().map(|path| read(path)).collect();
    let (english, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|file| file.code == "en");
    let english = english.into_iter().next().expect("texts/en.txt");

    // Only the texts of the front ends that are built in.
    let wanted = |section: &str| {
        section == "shared" || env::var_os(format!("CARGO_FEATURE_{}", section.to_uppercase())).is_some()
    };
    let texts: Vec<&Entry> =
        english.entries.iter().filter(|(section, _)| wanted(section)).map(|(_, entry)| entry).collect();

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut code = String::new();
    writeln!(code, "/// Every text there is. Those with something put in are functions.\npub mod say {{")
        .unwrap();
    writeln!(code, "    use super::{{fill, Text}};").unwrap();
    for (number, entry) in texts.iter().enumerate() {
        write_text(&mut code, number, entry);
    }
    writeln!(code, "}}\n\nconst COUNT: usize = {};", texts.len()).unwrap();

    let (blob, starts) = join(&english, &texts, &english);
    fs::write(out.join("en"), &blob).unwrap();
    writeln!(code, "static ENGLISH: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/en\"));").unwrap();
    writeln!(code, "static ENGLISH_STARTS: [u16; COUNT + 1] = {starts:?};").unwrap();

    writeln!(code, "static LANGUAGES: [Language; {}] = [", others.len() + 1).unwrap();
    let mut language = |file: &File, packed: &str| {
        let (code_, name, rule) = (&file.code, &file.language, file.rule.1);
        writeln!(
            code,
            "    Language {{ code: {code_:?}, name: {name:?}, rule: Rule::{rule}, packed: {packed} }},"
        )
        .unwrap();
    };
    language(&english, "&[]");
    for file in &others {
        // All its texts are checked, also those that are left out.
        let every: Vec<&Entry> = english.entries.iter().map(|(_, entry)| entry).collect();
        join(file, &every, &english);
        let (blob, _) = join(file, &texts, &english);
        let packed = miniz_oxide::deflate::compress_to_vec(blob.as_bytes(), 10);
        fs::write(out.join(&file.code), packed).unwrap();
        language(file, &format!("include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{}\"))", file.code));
    }
    writeln!(code, "];").unwrap();
    fs::write(out.join("texts.rs"), code).unwrap();
}

fn read(path: &Path) -> File {
    let code = path.file_stem().unwrap().to_str().unwrap().to_owned();
    let (mut language, mut rule, mut section) = (None, None, String::new());
    let mut entries: Vec<(String, Entry)> = Vec::new();
    for (number, line) in fs::read_to_string(path).expect("a file of texts").lines().enumerate() {
        let at = format!("{}:{}", path.display(), number + 1);
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            assert!(["shared", "window", "terminal"].contains(&name), "{at}: no such section");
            section = name.to_owned();
            continue;
        }
        let (name, text) = line.split_once(" = ").unwrap_or_else(|| panic!("{at}: not \"name = text\""));
        match name {
            "@name" => language = Some(text.to_owned()),
            "@plural" => rule = RULES.into_iter().find(|rule| rule.0 == text),
            _ => {
                let (name, room) = match name.split_once(" <=") {
                    Some((name, room)) => (name, Some(room.parse().expect("a number of characters"))),
                    None => (name, None),
                };
                assert!(!entries.iter().any(|(_, entry)| entry.name == name), "{at}: {name} is there twice");
                let text = text.replace("\\n", "\n").replace(" | ", &FORM.to_string());
                entries.push((section.clone(), Entry { name: name.to_owned(), room, text }));
            }
        }
    }
    let missing = |what: &str| -> ! { panic!("{}: needs a line {what}", path.display()) };
    File {
        code,
        language: language.unwrap_or_else(|| missing("@name = ...")),
        rule: rule.unwrap_or_else(|| missing("@plural = one, zero-one, slavic or none")),
        entries,
    }
}

/// What is put into a text, in the order of the English one.
fn holes(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for part in text.split('{').skip(1) {
        let name = part.split('}').next().unwrap();
        if !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

/// The constant or the function for a text.
fn write_text(code: &mut String, number: usize, entry: &Entry) {
    let Entry { name, text, .. } = entry;
    let (counted, shown) = (text.contains(FORM), text.replace(['\n', FORM], " / "));
    writeln!(code, "    /// {}", shown.replace('[', "\\[")).unwrap();
    let holes = holes(text);
    if holes.is_empty() {
        writeln!(code, "    pub const {}: Text = Text({number});", name.to_uppercase()).unwrap();
        return;
    }
    let kind = |hole: &str| if counted && hole == "count" { "usize" } else { "impl std::fmt::Display" };
    let parameters: Vec<String> = holes.iter().map(|hole| format!("{hole}: {}", kind(hole))).collect();
    let arguments: Vec<String> = holes.iter().map(|hole| format!("&{hole}")).collect();
    assert!(!counted || holes.contains(&"count"), "{name}: forms, but no {{count}}");
    let count = if counted { "Some(count)" } else { "None" };
    writeln!(
        code,
        "    pub fn {name}({}) -> String {{\n        fill(Text({number}), {count}, &[{}])\n    }}",
        parameters.join(", "),
        arguments.join(", ")
    )
    .unwrap();
}

/// The texts of a language as one, in the order of the English ones, and
/// where each starts. What is put in is marked by its number.
fn join(file: &File, wanted: &[&Entry], english: &File) -> (String, Vec<u16>) {
    let texts: BTreeMap<&str, &str> =
        file.entries.iter().map(|(_, entry)| (entry.name.as_str(), entry.text.as_str())).collect();
    let code = &file.code;
    for name in texts.keys() {
        let known = english.entries.iter().any(|(_, entry)| entry.name == *name);
        assert!(known, "texts/{code}.txt: {name} is not in en.txt");
    }
    let (mut blob, mut starts) = (String::new(), vec![0]);
    for entry in wanted {
        let name = &entry.name;
        let text = texts.get(name.as_str()).unwrap_or_else(|| panic!("texts/{code}.txt: {name} is missing"));
        let holes = holes(&entry.text);
        let forms: Vec<&str> = text.split(FORM).collect();
        let expected = if entry.text.contains(FORM) { file.rule.2 } else { 1 };
        assert_eq!(forms.len(), expected, "texts/{code}.txt: the number of forms of {name}");
        for form in forms {
            let (mut own, mut same) = (self::holes(form), holes.clone());
            own.sort_unstable();
            same.sort_unstable();
            assert_eq!(own, same, "texts/{code}.txt: what is put into {name}");
            let width: usize = form.chars().map(|ch| if ch >= '\u{2E80}' { 2 } else { 1 }).sum();
            assert!(
                entry.room.is_none_or(|room| width <= room),
                "texts/{code}.txt: {name} is too long: {width}"
            );
        }
        let mut text = (*text).to_owned();
        for (number, hole) in holes.iter().enumerate() {
            text = text.replace(&format!("{{{hole}}}"), &format!("{{{number}"));
        }
        blob.push_str(&text);
        blob.push(END);
        starts.push(u16::try_from(blob.len()).expect("a language has less than 64 KB"));
    }
    (blob, starts)
}
