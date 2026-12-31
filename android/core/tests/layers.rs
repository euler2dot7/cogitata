//! The layers of the Android app: what may reach what (D24).
//!
//! The main workspace has such a guard for its crates
//! (`crates/app/tests/layers.rs`); it does not see this folder. This one
//! reads the sources of both languages of the app, as text, and fails
//! when a part reaches where it may not. The tables are the architecture
//! (`architecture/android.md`), not a copy of the code.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The modules of the core, and the modules of the core each may use.
const MODULES: [(&str, &[&str]); 13] = [
    ("lib", &[]),
    // Says nothing of books but which formats and endings there are.
    ("wire", &["book"]),
    // The composition root: the one place that names a format.
    ("book", &["fonts"]),
    ("fonts", &[]),
    ("words", &[]),
    ("view", &["wire"]),
    ("pages", &["view"]),
    // The thread that draws pages: it is given how to open a book, and names none.
    ("drawer", &[]),
    ("reading", &["book", "drawer", "fonts", "pages", "view", "wire"]),
    ("telling", &["book", "pages", "reading", "wire"]),
    ("cover", &["reading", "view", "wire"]),
    // The door to Java: it calls what is above, and decides nothing.
    ("bridge", &["cover", "fonts", "reading", "view", "wire", "words"]),
    ("tests", &["cover", "reading", "view", "wire"]),
];
/// The crates of book formats: named by `book.rs` alone.
const FORMATS: [&str; 4] = ["cogitata_epub", "cogitata_fb2", "cogitata_pdf", "cogitata_djvu"];
/// What the core is built from: crates of this project, and the one
/// library from outside.
const BUILT_FROM: [&str; 12] = [
    "cogitata-model",
    "cogitata-epub",
    "cogitata-fb2",
    "cogitata-pdf",
    "cogitata-djvu",
    "cogitata-fonts",
    "cogitata-render",
    "cogitata-annotations",
    "cogitata-hyphen",
    "cogitata-locale",
    "cogitata-engine",
    "ab_glyph",
];

/// The classes of the shell that only one class may make: everything
/// else has them handed over, as what they are for ([`Parts`]).
const MADE_BY_PARTS: [&str; 5] = ["Shelf", "PrefStore", "TreeFolders", "FileFolders", "Desk"];
/// What is asked of the core for an open book: `Desk` alone asks, on its
/// one worker.
const FOR_A_BOOK: [&str; 12] =
    ["open", "close", "view", "paint", "state", "act", "list", "note", "find", "paintNote", "error", "cover"];
/// Classes that show and take touch, and what each may not name: they
/// are told what to show, and say what the hand did.
const VIEWS: [(&str, &[&str]); 19] = [
    // The chooser of our own, for systems that have none: it shows files and says which was
    // taken; it knows no book and no screen.
    (
        "PathChooser",
        &["Desk", "OpenBook", "Core", "Library", "Shelf", "Parts", "State", "Stage", "ReaderActivity"],
    ),
    ("PageView", &["Desk", "OpenBook", "Core", "Library", "Shelf", "Parts", "Stage"]),
    ("Ui", &["Desk", "OpenBook", "Core", "Library", "Shelf", "Parts", "State", "Stage"]),
    ("LookSheet", &["Desk", "OpenBook", "Core", "Parts", "Stage"]),
    // The rows of all settings: told the look and the book, it says what was chosen.
    ("Settings", &["Desk", "OpenBook", "Core", "Parts", "Stage"]),
    ("Lists", &["Desk", "Shelf", "Library", "Parts", "Stage"]),
    ("Places", &["Desk", "Shelf", "Library", "Parts", "Stage"]),
    // They ask one thing and say what was typed: they know no book and no screen.
    (
        "Dialogs",
        &["Desk", "OpenBook", "Core", "Library", "Shelf", "Parts", "State", "Stage", "ReaderActivity"],
    ),
    // The parts of the reading screen (D23) reach it, and the open book, through `Stage` alone.
    ("Bars", &["Desk", "Library", "Shelf", "Parts", "ReaderActivity"]),
    ("SearchBar", &["Desk", "Library", "Shelf", "Parts", "ReaderActivity"]),
    ("Tools", &["Desk", "Library", "Shelf", "Parts", "ReaderActivity"]),
    ("NoteSheet", &["Desk", "Library", "Shelf", "Parts", "ReaderActivity"]),
    ("Sheets", &["Desk", "Library", "Shelf", "Parts", "ReaderActivity"]),
    ("Notice", &["Desk", "OpenBook", "Core", "Library", "Shelf", "Parts", "ReaderActivity"]),
    ("Ambient", &["Desk", "OpenBook", "Core", "Library", "Shelf", "Parts", "ReaderActivity"]),
    ("OwnFonts", &["Desk", "Library", "Shelf", "Parts", "ReaderActivity"]),
    ("NotesFile", &["Desk", "Library", "Shelf", "Parts", "ReaderActivity"]),
    // The screens are handed the open book as what it is for (D22), never as the desk it lies on.
    ("ReaderActivity", &["Desk"]),
    ("LibraryActivity", &["Desk", "OpenBook"]),
];

fn core() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn shell() -> PathBuf {
    core().join("../app/java/it/golovchenko/cogitata")
}

/// The files of a folder with an ending, by their names without it.
fn sources(folder: &Path, ending: &str) -> BTreeMap<String, String> {
    let files = std::fs::read_dir(folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    files
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(ending)?.to_owned();
            Some((stem, std::fs::read_to_string(entry.path()).ok()?))
        })
        .collect()
}

/// A source without what is only said about it: comments, and what is
/// written between quotation marks.
fn code(source: &str) -> String {
    let mut out = String::new();
    let mut chars = source.chars().peekable();
    let mut block = false;
    while let Some(ch) = chars.next() {
        if block {
            if ch == '*' && chars.peek() == Some(&'/') {
                chars.next();
                block = false;
            }
            if ch == '\n' {
                out.push('\n');
            }
        } else if ch == '/' && chars.peek() == Some(&'/') {
            for rest in chars.by_ref() {
                if rest == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            block = true;
        } else if ch == '"' {
            out.push_str("\"\"");
            while let Some(inside) = chars.next() {
                match inside {
                    '\\' => drop(chars.next()),
                    '"' | '\n' => break,
                    _ => {}
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Whether a source names something as a word of its own.
fn names(source: &str, word: &str) -> bool {
    let is_part = |ch: char| ch.is_alphanumeric() || ch == '_';
    source.match_indices(word).any(|(at, _)| {
        let before = source[..at].chars().next_back();
        let after = source[at + word.len()..].chars().next();
        !before.is_some_and(is_part) && !after.is_some_and(is_part)
    })
}

#[test]
fn the_modules_of_the_core_use_only_what_is_below_them() {
    let modules = sources(&core().join("src"), ".rs");
    let mut faults = Vec::new();
    for (name, source) in &modules {
        let Some((_, allowed)) = MODULES.iter().find(|(module, _)| module == name) else {
            faults.push(format!("{name}.rs has no place: give it one in MODULES"));
            continue;
        };
        let source = code(source);
        for other in modules.keys().filter(|other| *other != name && other.as_str() != "lib") {
            if names(&source, &format!("crate::{other}")) && !allowed.contains(&other.as_str()) {
                faults.push(format!("{name}.rs may not use {other}.rs"));
            }
        }
        for format in FORMATS {
            if names(&source, format) && name != "book" {
                faults.push(format!("{name}.rs names the format {format}: only book.rs chooses formats"));
            }
        }
        if source.contains("unsafe") && name != "bridge" {
            faults.push(format!("{name}.rs has `unsafe`: only bridge.rs may"));
        }
    }
    for (module, _) in MODULES {
        assert!(modules.contains_key(module), "{module}.rs is in MODULES and is no file");
    }
    assert!(faults.is_empty(), "{faults:#?}");
    // The rules are read: what must be found is found.
    assert!(names(&code(&modules["book"]), "cogitata_pdf") && code(&modules["bridge"]).contains("unsafe"));
    assert!(names(&code(&modules["reading"]), "crate::pages"));
}

#[test]
fn the_core_is_built_from_the_project_and_one_library() {
    let manifest = std::fs::read_to_string(core().join("Cargo.toml")).unwrap();
    let own = manifest.lines().skip_while(|line| line.trim() != "[dependencies]").skip(1);
    let used: Vec<&str> = own
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split(['.', '=', ' ']).next().filter(|name| !name.is_empty()))
        .collect();
    assert!(used.len() >= 10, "the manifest is read: {used:?}");
    let strange: Vec<&&str> = used.iter().filter(|name| !BUILT_FROM.contains(name)).collect();
    assert!(strange.is_empty(), "the core may not be built from {strange:?}: see BUILT_FROM");
    // Neither front end of the desktop, and no bundled typeface, is part of the app.
    assert!(!used.contains(&"cogitata-tui") && !used.contains(&"cogitata-bundled-fonts"));
}

/// The crates that a file of notices names, each with its version: the
/// rows of its table, "| [name](where) version | ...".
fn noticed(notices: &str) -> Vec<(&str, &str)> {
    notices
        .lines()
        .filter_map(|line| line.strip_prefix("| ["))
        .filter_map(|line| {
            let (name, rest) = line.split_once("](")?;
            let version = rest.split_once(") ")?.1.split(' ').next()?;
            Some((name, version))
        })
        .collect()
}

/// The notices that go with the app (`android/THIRD-PARTY.md`) are of
/// the crates it is built from now: a crate that was changed for
/// another version, or is gone, makes them stale.
#[test]
fn the_notices_are_of_the_crates_the_app_is_built_from() {
    let notices = std::fs::read_to_string(core().join("../THIRD-PARTY.md")).unwrap();
    let lock = std::fs::read_to_string(core().join("Cargo.lock")).unwrap();
    let named = noticed(&notices);
    assert!(named.len() >= 20 && named.iter().any(|(name, _)| *name == "ab_glyph"), "the notices are read");
    let stale: Vec<_> = named
        .iter()
        .filter(|(name, version)| !lock.contains(&format!("name = \"{name}\"\nversion = \"{version}\"\n")))
        .collect();
    assert!(stale.is_empty(), "not built in any more: {stale:?} (run packaging/third-party.py)");
}

#[test]
fn the_shell_reaches_the_core_and_its_parts_through_their_doors() {
    let classes = sources(&shell(), ".java");
    assert!(classes.len() >= 15, "the shell is read: {:?}", classes.keys());
    let mut faults = Vec::new();
    for (name, source) in &classes {
        let source = code(source);
        // Only `Desk` asks the core about an open book.
        for asked in FOR_A_BOOK {
            if name != "Desk" && name != "Core" && source.contains(&format!("Core.{asked}(")) {
                faults.push(format!("{name} calls Core.{asked}: only Desk speaks to the core for a book"));
            }
        }
        // Only `Parts` makes the parts.
        for made in MADE_BY_PARTS {
            if name != "Parts" && source.contains(&format!("new {made}(")) {
                faults.push(format!("{name} makes a {made}: only Parts chooses the parts"));
            }
        }
        // No number of the wire is written by hand: they are the core's.
        if name != "Wire" && (source.contains("\\u001f") || source.contains("\\u001e")) {
            faults.push(format!("{name} writes a separator of the wire by hand"));
        }
    }
    for (view, hidden) in VIEWS {
        let Some(source) = classes.get(view) else {
            faults.push(format!("{view} is in VIEWS and is no class"));
            continue;
        };
        let source = code(source);
        for other in hidden {
            if names(&source, other) {
                faults.push(format!("{view} names {other}: a view is told what to show"));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
    assert!(code(&classes["Desk"]).contains("Core.act(") && code(&classes["Parts"]).contains("new Shelf("));
}

#[test]
fn what_is_tested_without_a_device_is_free_of_android() {
    let script = std::fs::read_to_string(core().join("../test-java.sh")).unwrap();
    let list = script.lines().find_map(|line| line.strip_prefix("free=(")?.strip_suffix(')'));
    let free: Vec<&str> =
        list.expect("test-java.sh names the classes that are free of Android").split(' ').collect();
    assert!(free.len() >= 6 && free.contains(&"Shelf"), "{free:?}");
    let classes = sources(&shell(), ".java");
    for name in free {
        let source =
            classes.get(name).unwrap_or_else(|| panic!("{name} is named in test-java.sh and is no class"));
        let source = code(source);
        assert!(
            !source.contains("import android.") && !names(&source, "Core"),
            "{name} is not free of Android"
        );
    }
}

#[test]
fn the_shell_says_nothing_to_the_reader_in_words_of_its_own() {
    // Every text for the reader is the core's, in the language spoken (`T`). What a class writes
    // between quotation marks are names of things kept, never a sentence - but for its diary.
    let classes = sources(&shell(), ".java");
    let mut faults = Vec::new();
    for (name, source) in classes.iter().filter(|(name, _)| name.as_str() != "Wire") {
        for (number, line) in source.lines().enumerate() {
            let line = line.trim();
            if line.starts_with("//")
                || line.starts_with('*')
                || line.starts_with("/*")
                || line.contains("Log.")
            {
                continue;
            }
            for written in line.split('"').skip(1).step_by(2) {
                let words: Vec<&str> = written.split(' ').filter(|word| word.len() > 1).collect();
                let spoken = words.iter().filter(|word| word.chars().all(char::is_alphabetic)).count();
                if words.len() >= 2 && spoken >= 2 {
                    faults.push(format!("{name}.java:{}: \"{written}\"", number + 1));
                }
            }
        }
    }
    assert!(faults.is_empty(), "sentences written in the shell: {faults:#?}");
}

#[test]
fn the_guard_reads_code_and_not_what_is_said_about_it() {
    let source = "use crate::book; // not crate::pages\n/* nor crate::view */ let s = \"crate::wire\";";
    let read = code(source);
    assert!(names(&read, "crate::book"));
    assert!(!names(&read, "crate::pages") && !names(&read, "crate::view") && !names(&read, "crate::wire"));
    assert!(!names("crate::bookshelf", "crate::book") && names("(Core)", "Core") && !names("Encore", "Core"));
}
