//! The fonts of the device.
//!
//! Android has no service to ask for a font by name as a desktop has; it
//! has a folder of font files and a list of them (`fonts.xml`). The text
//! of books is set in what every Android has there - Noto Serif, and a
//! sans serif - so the app carries no typeface of its own.

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use ab_glyph::Font;
use cogitata_fonts::{FontFile, FontLocator, FontQuery, FontSource};

/// Font files larger than this are not read just to see whether they
/// have a character: they are those of Chinese, Japanese and Korean, and
/// are taken at the word of the list.
const READ_TO_CHECK: u64 = 4 << 20;
/// How many fonts are looked into for one character.
const MOST_TRIED: usize = 6;

/// The sets of four files (regular, bold, italic, both) that a family
/// may be, by the start of their names, best first. Android 12 and later
/// have Roboto as one file that changes its weight, which is not read
/// here: where there is no bold Roboto, the next set stands in whole, so
/// that bold and regular are of one design.
const SERIF: [&str; 2] = ["NotoSerif", "DroidSerif"];
const SANS: [&str; 3] = ["Roboto", "SourceSansPro", "DroidSans"];
const MONO: [&str; 2] = ["DroidSansMono", "CutiveMono"];

/// The family name that the reader's own font files answer to.
pub const OWN_FAMILY: &str = "own";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Serif,
    Sans,
    Mono,
}

/// A font that the device lists for the characters of some writing.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Fallback {
    /// For which languages or scripts ("und-Arab", "zh-Hans"); empty for
    /// any.
    lang: String,
    file: String,
    /// The face in a collection.
    index: u32,
}

/// Finds fonts in the device's own folder.
#[derive(Debug)]
pub struct DeviceFonts {
    folder: PathBuf,
    list: PathBuf,
    /// A folder with font files of the reader's own: "Regular", "Bold",
    /// "Italic", "BoldItalic", as many of them as there are.
    own: Option<PathBuf>,
    /// Read from the list when a character is first missing.
    fallbacks: OnceCell<Vec<Fallback>>,
}

impl DeviceFonts {
    /// The fonts of the system this runs on.
    pub fn system() -> Self {
        Self::in_folder("/system/fonts", "/system/etc/fonts.xml")
    }

    pub fn in_folder(folder: impl Into<PathBuf>, list: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), list: list.into(), own: None, fallbacks: OnceCell::new() }
    }

    /// With the reader's own font files, which answer to the family
    /// [`OWN_FAMILY`].
    pub fn with_own(mut self, folder: impl Into<PathBuf>) -> Self {
        self.own = Some(folder.into());
        self
    }

    /// The reader's own font in a weight and a slant; its regular face
    /// where it has no such one.
    fn own(&self, bold: bool, italic: bool) -> Option<PathBuf> {
        let folder = self.own.as_ref()?;
        let wanted = match (bold, italic) {
            (false, false) => "Regular",
            (true, false) => "Bold",
            (false, true) => "Italic",
            (true, true) => "BoldItalic",
        };
        [wanted, "Regular"].iter().map(|face| folder.join(face)).find(|file| file.is_file())
    }

    fn has(&self, file: &str) -> bool {
        self.folder.join(file).is_file()
    }

    /// The file of a family in a weight and a slant.
    fn named(&self, kind: Kind, bold: bool, italic: bool) -> Option<PathBuf> {
        let style = match (bold, italic) {
            (false, false) => "Regular",
            (true, false) => "Bold",
            (false, true) => "Italic",
            (true, true) => "BoldItalic",
        };
        let sets: &[&str] = match kind {
            Kind::Serif => &SERIF,
            Kind::Sans => &SANS,
            Kind::Mono => &MONO,
        };
        let regular = |set: &str| [format!("{set}-Regular.ttf"), format!("{set}.ttf")];
        let complete = |set: &&&str| self.has(&format!("{set}-Bold.ttf"));
        let there = |set: &&&str| regular(set).iter().any(|file| self.has(file));
        // A set with a bold face, or else any that is there at all.
        let set = sets.iter().find(complete).or_else(|| sets.iter().find(there))?;
        let wanted = format!("{set}-{style}.ttf");
        let file = std::iter::once(wanted).chain(regular(set)).find(|file| self.has(file))?;
        Some(self.folder.join(file))
    }

    fn fallbacks(&self) -> &[Fallback] {
        self.fallbacks
            .get_or_init(|| std::fs::read_to_string(&self.list).map(|list| listed(&list)).unwrap_or_default())
    }

    /// A font that has a character none of the usual ones has: those the
    /// device lists for its writing first, then those it lists for any.
    fn covering(&self, ch: char) -> Option<FontSource> {
        let script = script_of(ch);
        let all = self.fallbacks();
        let for_script = all.iter().filter(|font| script.is_some_and(|script| speaks(&font.lang, script)));
        let for_any = all.iter().filter(|font| font.lang.is_empty() || font.lang == "und-Zsym");
        for font in for_script.chain(for_any).take(MOST_TRIED) {
            let path = self.folder.join(&font.file);
            let Ok(size) = std::fs::metadata(&path).map(|file| file.len()) else { continue };
            if size > READ_TO_CHECK || has_character(&path, font.index, ch) {
                return Some(FontSource::File(FontFile { path, index: font.index }));
            }
        }
        None
    }
}

impl FontLocator for DeviceFonts {
    fn locate(&self, query: &FontQuery<'_>) -> Option<FontSource> {
        if let Some(ch) = query.covering {
            return self.covering(ch);
        }
        if query.family == OWN_FAMILY {
            if let Some(path) = self.own(query.bold, query.italic) {
                return Some(FontSource::File(FontFile { path, index: 0 }));
            }
        }
        // Where the reader has no file of their own, the serif stands in.
        let kind = if query.family == OWN_FAMILY { Kind::Serif } else { kind_of(query.family) };
        let path =
            self.named(kind, query.bold, query.italic).or_else(|| self.named(Kind::Sans, false, false))?;
        Some(FontSource::File(FontFile { path, index: 0 }))
    }
}

/// What kind of family a name asks for: the three general names, and
/// the fonts a PDF may name without carrying them.
fn kind_of(family: &str) -> Kind {
    let name = family.to_ascii_lowercase();
    let any = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if any(&["mono", "courier"]) {
        Kind::Mono
    } else if any(&["sans", "arial", "helvetica"]) {
        Kind::Sans
    } else if any(&["serif", "times", "georgia", "palatino"]) {
        Kind::Serif
    } else {
        Kind::Sans
    }
}

fn has_character(path: &Path, index: u32, ch: char) -> bool {
    let Ok(data) = std::fs::read(path) else { return false };
    ab_glyph::FontRef::try_from_slice_and_index(&data, index).is_ok_and(|font| font.glyph_id(ch).0 != 0)
}

/// Whether a font listed for `lang` ("und-Arab", "zh-Hans", "ja") is
/// one for a script.
fn speaks(lang: &str, script: &str) -> bool {
    lang.split(',').any(|one| one.trim() == script || one.trim().ends_with(&format!("-{script}")))
}

/// The writing a character belongs to, as the device's list names it;
/// `None` for what has no font of its own there.
fn script_of(ch: char) -> Option<&'static str> {
    const SCRIPTS: [(u32, u32, &str); 31] = [
        (0x0530, 0x058F, "Armn"),
        (0x0590, 0x05FF, "Hebr"),
        (0x0600, 0x077F, "Arab"),
        (0x0900, 0x097F, "Deva"),
        (0x0980, 0x09FF, "Beng"),
        (0x0A00, 0x0A7F, "Guru"),
        (0x0A80, 0x0AFF, "Gujr"),
        (0x0B00, 0x0B7F, "Orya"),
        (0x0B80, 0x0BFF, "Taml"),
        (0x0C00, 0x0C7F, "Telu"),
        (0x0C80, 0x0CFF, "Knda"),
        (0x0D00, 0x0D7F, "Mlym"),
        (0x0D80, 0x0DFF, "Sinh"),
        (0x0E00, 0x0E7F, "Thai"),
        (0x0E80, 0x0EFF, "Laoo"),
        (0x0F00, 0x0FFF, "Tibt"),
        (0x1000, 0x109F, "Mymr"),
        (0x10A0, 0x10FF, "Geor"),
        (0x1100, 0x11FF, "ko"),
        (0x1200, 0x139F, "Ethi"),
        (0x1780, 0x17FF, "Khmr"),
        (0x2190, 0x2BFF, "Zsym"),
        (0x2E80, 0x303F, "Hans"),
        (0x3040, 0x30FF, "ja"),
        (0x3100, 0x9FFF, "Hans"),
        (0xAC00, 0xD7AF, "ko"),
        (0xF900, 0xFAFF, "Hans"),
        (0xFB1D, 0xFB4F, "Hebr"),
        (0xFB50, 0xFDFF, "Arab"),
        (0xFE70, 0xFEFF, "Arab"),
        (0xFF00, 0xFFEF, "Hans"),
    ];
    let code = ch as u32;
    SCRIPTS.iter().find(|(first, last, _)| (*first..=*last).contains(&code)).map(|&(_, _, script)| script)
}

/// The fonts that a list (`fonts.xml`) gives for characters the named
/// families lack: of each family without a name, the first font. The
/// list is read as text, loosely: what is not understood is passed over.
fn listed(list: &str) -> Vec<Fallback> {
    let attribute = |tag: &str, name: &str| {
        let from = tag.find(&format!("{name}=\""))? + name.len() + 2;
        Some(tag[from..].split('"').next().unwrap_or_default().to_owned())
    };
    let mut fonts = Vec::new();
    for family in list.split("<family").skip(1) {
        let Some((tag, inside)) = family.split_once('>') else { continue };
        if attribute(tag, "name").is_some() {
            continue;
        }
        let Some((font, rest)) = inside.split_once("<font").and_then(|(_, font)| font.split_once('>')) else {
            continue;
        };
        let file = rest.split('<').next().unwrap_or_default().trim();
        if !file.is_empty() && !file.contains(['/', '\\']) {
            let index = attribute(font, "index").and_then(|index| index.parse().ok()).unwrap_or(0);
            let lang = attribute(tag, "lang").unwrap_or_default();
            fonts.push(Fallback { lang, file: file.to_owned(), index });
        }
    }
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of files that are fonts by name only.
    pub(crate) fn folder(name: &str, files: &[&str]) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("cogitata-android-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        for file in files {
            std::fs::write(folder.join(file), b"not a font").unwrap();
        }
        folder
    }

    fn file_of(fonts: &DeviceFonts, family: &str, bold: bool, italic: bool) -> String {
        let query = FontQuery { family, bold, italic, covering: None };
        let Some(FontSource::File(file)) = fonts.locate(&query) else { return String::new() };
        file.path.file_name().unwrap().to_string_lossy().into_owned()
    }

    #[test]
    fn families_are_the_files_of_the_device_in_one_design() {
        // Android 14: Noto Serif in four files, Roboto in one that is not
        // read for bold, Source Sans in four.
        let new = folder(
            "new",
            &[
                "NotoSerif-Regular.ttf",
                "NotoSerif-Bold.ttf",
                "NotoSerif-Italic.ttf",
                "NotoSerif-BoldItalic.ttf",
                "Roboto-Regular.ttf",
                "SourceSansPro-Regular.ttf",
                "SourceSansPro-Bold.ttf",
                "SourceSansPro-Italic.ttf",
                "SourceSansPro-BoldItalic.ttf",
                "DroidSansMono.ttf",
            ],
        );
        let fonts = DeviceFonts::in_folder(&new, new.join("fonts.xml"));
        assert_eq!(file_of(&fonts, "serif", false, false), "NotoSerif-Regular.ttf");
        assert_eq!(file_of(&fonts, "Times New Roman", true, true), "NotoSerif-BoldItalic.ttf");
        assert_eq!(file_of(&fonts, "sans-serif", false, false), "SourceSansPro-Regular.ttf");
        assert_eq!(file_of(&fonts, "Helvetica", true, false), "SourceSansPro-Bold.ttf");
        assert_eq!(file_of(&fonts, "monospace", true, false), "DroidSansMono.ttf", "it has one face");
        assert_eq!(file_of(&fonts, "Courier", false, true), "DroidSansMono.ttf");
        // Android 8: Roboto in four files.
        let old = folder("old", &["Roboto-Regular.ttf", "Roboto-Bold.ttf", "Roboto-Italic.ttf"]);
        let fonts = DeviceFonts::in_folder(&old, old.join("fonts.xml"));
        assert_eq!(file_of(&fonts, "sans-serif", true, false), "Roboto-Bold.ttf");
        assert_eq!(
            file_of(&fonts, "sans-serif", true, true),
            "Roboto-Regular.ttf",
            "no such face: the regular"
        );
        assert_eq!(file_of(&fonts, "serif", false, false), "Roboto-Regular.ttf", "no serif at all: the sans");
        // The reader's own files come first for their family, a face that
        // is missing is the regular one, and without any it is the serif.
        let own = folder("own", &["Regular", "Italic"]);
        let fonts = DeviceFonts::in_folder(&new, new.join("fonts.xml")).with_own(&own);
        assert_eq!(file_of(&fonts, OWN_FAMILY, false, true), "Italic");
        assert_eq!(file_of(&fonts, OWN_FAMILY, true, false), "Regular");
        assert_eq!(file_of(&fonts, "serif", false, false), "NotoSerif-Regular.ttf");
        let none = DeviceFonts::in_folder(&new, new.join("fonts.xml")).with_own(new.join("no-such-folder"));
        assert_eq!(file_of(&none, OWN_FAMILY, true, false), "NotoSerif-Bold.ttf");
        // No fonts: nothing, and no fault.
        let none = folder("none", &[]);
        assert_eq!(
            file_of(&DeviceFonts::in_folder(&none, none.join("fonts.xml")), "serif", false, false),
            ""
        );
    }

    #[test]
    fn the_list_of_the_device_says_which_font_has_a_writing() {
        let list = r#"<familyset>
            <family name="serif"><font weight="400">NotoSerif-Regular.ttf</font></family>
            <family lang="und-Arab" variant="elegant">
                <font weight="400" style="normal" postScriptName="x">
                    NotoNaskhArabic-Regular.ttf
                </font>
                <font weight="700" style="normal">NotoNaskhArabic-Bold.ttf</font>
            </family>
            <family><font weight="400" style="normal">Symbols.ttf</font></family>
            <family lang="zh-Hans">
                <font weight="400" style="normal" index="2">NotoSansCJK-Regular.ttc</font>
            </family>
            <family lang="zh-Hant,zh-Bopo"><font index="3">NotoSansCJK-Regular.ttc</font></family>
            <family lang="ja"><font index="0">../../etc/passwd</font></family>
            <family lang="broken"
        </familyset>"#;
        let fonts = listed(list);
        let short: Vec<(&str, &str, u32)> =
            fonts.iter().map(|font| (font.lang.as_str(), font.file.as_str(), font.index)).collect();
        assert_eq!(
            short,
            [
                ("und-Arab", "NotoNaskhArabic-Regular.ttf", 0),
                ("", "Symbols.ttf", 0),
                ("zh-Hans", "NotoSansCJK-Regular.ttc", 2),
                ("zh-Hant,zh-Bopo", "NotoSansCJK-Regular.ttc", 3),
            ]
        );
        assert_eq!(
            (script_of('ب'), script_of('字'), script_of('か'), script_of('a')),
            (Some("Arab"), Some("Hans"), Some("ja"), None)
        );
        assert!(speaks("und-Arab", "Arab") && speaks("zh-Hans", "Hans") && speaks("ja", "ja"));
        assert!(!speaks("zh-Hant,zh-Bopo", "Hans") && !speaks("und-Java", "ja"));

        // A large file is taken at the word of the list; a small one is
        // looked into, and these are no fonts.
        let folder = folder("list", &["NotoNaskhArabic-Regular.ttf", "Symbols.ttf"]);
        std::fs::write(folder.join("fonts.xml"), list).unwrap();
        std::fs::write(folder.join("NotoSansCJK-Regular.ttc"), vec![0; READ_TO_CHECK as usize + 1]).unwrap();
        let fonts = DeviceFonts::in_folder(&folder, folder.join("fonts.xml"));
        let covering =
            |ch| fonts.locate(&FontQuery { family: "serif", bold: false, italic: false, covering: Some(ch) });
        let Some(FontSource::File(file)) = covering('字') else { panic!("no font for Chinese") };
        assert_eq!(
            (file.path.file_name().unwrap().to_str(), file.index),
            (Some("NotoSansCJK-Regular.ttc"), 2)
        );
        assert_eq!(covering('ب'), None);
    }
}
