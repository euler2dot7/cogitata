//! The layers of the program: which crate may depend on which.
//!
//! Cargo refuses circles, but not a dependency in the wrong direction
//! (the engine on a book format, a format on the fonts). This does. The
//! table is the architecture, not a copy of the manifests: a crate may
//! use anything in a layer below its own, within the rules for formats
//! and for libraries from outside.

use std::collections::BTreeMap;
use std::path::Path;

/// Layers from the inside out.
const LAYERS: [&[&str]; 6] = [
    &["model", "locale", "zip", "markup", "css", "jpeg", "fonts"],
    &["epub", "fb2", "pdf", "djvu", "bundled-fonts", "annotations", "layout"],
    &["hyphen", "render"],
    &["engine"],
    &["tui"],
    &["app"],
];
/// What only the program itself, which puts the parts together, may
/// name: everyone else has them as traits.
const CHOSEN_BY_THE_PROGRAM: [&str; 6] = ["epub", "fb2", "pdf", "djvu", "bundled-fonts", "hyphen"];
/// The formats, and all that they may use of this project.
const FORMATS: [&str; 4] = ["epub", "fb2", "pdf", "djvu"];
const FOR_FORMATS: [&str; 4] = ["model", "zip", "markup", "css"];
/// The libraries from outside, and who may use them.
const LIBRARIES: [(&str, &[&str]); 8] = [
    ("miniz_oxide", &["zip", "pdf", "locale"]),
    ("ab_glyph", &["fonts"]),
    ("image", &["render"]),
    ("zune-jpeg", &["render"]),
    ("jpeg-decoder", &["render"]),
    ("rustix", &["tui"]),
    ("winit", &["app"]),
    ("softbuffer", &["app"]),
];

/// The names under `[dependencies]` of a manifest (not those for tests).
fn dependencies(manifest: &str) -> Vec<String> {
    let own = manifest.lines().skip_while(|line| line.trim() != "[dependencies]").skip(1);
    own.take_while(|line| !line.starts_with('['))
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split(['.', '=', ' ']).next().filter(|name| !name.is_empty()))
        .map(str::to_owned)
        .collect()
}

/// What is wrong with a crate's dependencies, if anything.
fn faults(name: &str, dependencies: &[String]) -> Vec<String> {
    let layer = |name: &str| LAYERS.iter().position(|names| names.contains(&name));
    let Some(own) = layer(name) else {
        return vec![format!("{name} has no layer: give it one in LAYERS")];
    };
    let fault = |dependency: &String| {
        let Some(other) = dependency.strip_prefix("cogitata-") else {
            let allowed =
                LIBRARIES.iter().any(|(library, users)| library == dependency && users.contains(&name));
            return (!allowed).then(|| format!("{name} may not use the library {dependency}"));
        };
        let below = layer(other).is_some_and(|other| other < own);
        let chosen = name != "app" && CHOSEN_BY_THE_PROGRAM.contains(&other);
        let foreign = FORMATS.contains(&name) && !FOR_FORMATS.contains(&other);
        (!below || chosen || foreign).then(|| format!("{name} may not depend on {other}"))
    };
    dependencies.iter().filter_map(fault).collect()
}

#[test]
fn dependencies_point_inwards() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(crates).unwrap().flatten() {
        if let Ok(manifest) = std::fs::read_to_string(entry.path().join("Cargo.toml")) {
            found.insert(entry.file_name().into_string().unwrap(), dependencies(&manifest));
        }
    }
    assert_eq!(found.len(), LAYERS.iter().map(|names| names.len()).sum::<usize>(), "every crate has a layer");
    assert!(found["engine"].contains(&"cogitata-layout".to_owned()), "the manifests are read: {found:?}");
    let faults: Vec<String> = found.iter().flat_map(|(name, uses)| faults(name, uses)).collect();
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn a_dependency_in_the_wrong_direction_is_a_fault() {
    let uses = |name: &str, other: &str| faults(name, &[other.to_owned()]).is_empty();
    assert!(
        uses("engine", "cogitata-layout") && uses("app", "cogitata-epub") && uses("epub", "cogitata-zip")
    );
    assert!(!uses("engine", "cogitata-epub"), "the engine sees books as BookSource");
    assert!(!uses("model", "cogitata-engine") && !uses("layout", "cogitata-render"));
    assert!(
        !uses("epub", "cogitata-locale"),
        "a format says what is wrong as data; people are told in one place"
    );
    assert!(!uses("pdf", "cogitata-fonts") && !uses("pdf", "cogitata-djvu"));
    assert!(!uses("engine", "winit") && !uses("model", "miniz_oxide") && !uses("new", "cogitata-model"));
}
