//! The texts of the interface: none is kept, and translated into every
//! language, that nothing says any more. (That each translation is whole
//! is checked when `cogitata-locale` is built.)

use std::fs;
use std::path::Path;

fn sources(folder: &Path, all: &mut String) {
    for entry in fs::read_dir(folder).expect("a folder of the project").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, all);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            all.push_str(&fs::read_to_string(&path).expect("a source file"));
        }
    }
}

#[test]
fn every_text_is_said_somewhere() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the folder of the crates");
    let mut code = String::new();
    for front in ["annotations", "engine", "app", "tui", "locale"] {
        sources(&crates.join(front).join("src"), &mut code);
    }
    // The Android app has a text or two of its own.
    sources(&crates.join("../android/core/src"), &mut code);
    let said: std::collections::HashSet<String> = code
        .split("say::")
        .skip(1)
        .map(|rest| rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>())
        .map(|name| name.to_lowercase())
        .collect();
    let texts = fs::read_to_string(crates.join("locale/texts/en.txt")).expect("the English texts");
    let names = texts
        .lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_lowercase()))
        .filter_map(|line| line.split([' ', '=']).next());
    let unsaid: Vec<&str> = names.filter(|name| !said.contains(*name)).collect();
    assert!(unsaid.is_empty(), "nothing says these: {unsaid:?}");
}
