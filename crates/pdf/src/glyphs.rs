//! Character codes and glyph names to Unicode.
//!
//! A PDF page does not contain text but codes into a font. For fonts
//! without a `ToUnicode` table, the meaning of a code comes from a named
//! encoding and from glyph names such as `eacute` or `afii10033`.

/// What the bytes 0x80..=0x9F are in WinAnsiEncoding; the rest is Latin-1.
const WIN_ANSI_HIGH: &str = "€•‚ƒ„…†‡ˆ‰Š‹Œ•Ž••‘’“”•–—˜™š›œ•žŸ";
/// What the bytes 0x80..=0xFF are in MacRomanEncoding.
const MAC_ROMAN_HIGH: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»…\u{a0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
/// Where PDFDocEncoding (titles, names of bookmarks) is not Latin-1:
/// the bytes from 0x18 and those from 0x80 on.
const PDF_DOC_LOW: &str = "˘ˇˆ˙˝˛˚˜";
const PDF_DOC_HIGH: &str = "•†‡…—–ƒ⁄‹›−‰„“”‘’‚™ﬁﬂŁŒŠŸŽıłœšž";
/// Where StandardEncoding differs from ASCII and what its upper half holds.
const STANDARD: &[(u8, char)] = &[
    (0x27, '’'),
    (0x60, '‘'),
    (0xa1, '¡'),
    (0xa2, '¢'),
    (0xa3, '£'),
    (0xa4, '⁄'),
    (0xa5, '¥'),
    (0xa6, 'ƒ'),
    (0xa7, '§'),
    (0xa8, '¤'),
    (0xa9, '\''),
    (0xaa, '“'),
    (0xab, '«'),
    (0xac, '‹'),
    (0xad, '›'),
    (0xae, 'ﬁ'),
    (0xaf, 'ﬂ'),
    (0xb1, '–'),
    (0xb2, '†'),
    (0xb3, '‡'),
    (0xb4, '·'),
    (0xb6, '¶'),
    (0xb7, '•'),
    (0xb8, '‚'),
    (0xb9, '„'),
    (0xba, '”'),
    (0xbb, '»'),
    (0xbc, '…'),
    (0xbd, '‰'),
    (0xbf, '¿'),
    (0xc1, '`'),
    (0xc2, '´'),
    (0xc3, 'ˆ'),
    (0xc4, '˜'),
    (0xc5, '¯'),
    (0xc6, '˘'),
    (0xc7, '˙'),
    (0xc8, '¨'),
    (0xca, '˚'),
    (0xcb, '¸'),
    (0xcd, '˝'),
    (0xce, '˛'),
    (0xcf, 'ˇ'),
    (0xd0, '—'),
    (0xe1, 'Æ'),
    (0xe3, 'ª'),
    (0xe8, 'Ł'),
    (0xe9, 'Ø'),
    (0xea, 'Œ'),
    (0xeb, 'º'),
    (0xf1, 'æ'),
    (0xf5, 'ı'),
    (0xf8, 'ł'),
    (0xf9, 'ø'),
    (0xfa, 'œ'),
    (0xfb, 'ß'),
];

/// The named encodings of simple fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    Standard,
    WinAnsi,
    MacRoman,
    /// Of the file's own texts, never of a font.
    PdfDoc,
}

impl Encoding {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "StandardEncoding" => Some(Encoding::Standard),
            "WinAnsiEncoding" => Some(Encoding::WinAnsi),
            "MacRomanEncoding" => Some(Encoding::MacRoman),
            _ => None,
        }
    }

    /// The character a code stands for; `None` where the encoding has none.
    pub fn char(self, code: u8) -> Option<char> {
        let ascii = (0x20..0x7f).contains(&code).then_some(code as char);
        match self {
            Encoding::WinAnsi => match code {
                0x80..=0x9f => WIN_ANSI_HIGH.chars().nth(usize::from(code - 0x80)),
                0xa0..=0xff => Some(code as char),
                _ => ascii,
            },
            Encoding::MacRoman => match code {
                0x80..=0xff => MAC_ROMAN_HIGH.chars().nth(usize::from(code - 0x80)),
                _ => ascii,
            },
            Encoding::PdfDoc => match code {
                0x18..=0x1f => PDF_DOC_LOW.chars().nth(usize::from(code - 0x18)),
                0x80..=0x9e => PDF_DOC_HIGH.chars().nth(usize::from(code - 0x80)),
                0xa0 => Some('€'),
                0xa1..=0xff => Some(code as char),
                _ => ascii,
            },
            Encoding::Standard => {
                let special = STANDARD.iter().find(|(c, _)| *c == code).map(|(_, ch)| *ch);
                special.or(ascii.filter(|_| code < 0x80))
            }
        }
    }

    /// The table for all 256 codes; unassigned codes are `'\0'`.
    pub fn table(self) -> [char; 256] {
        std::array::from_fn(|code| self.char(code as u8).unwrap_or('\0'))
    }
}

/// Letters with an accent, by the accent's name: each pair is the plain
/// letter and the accented one.
const ACCENTS: &[(&str, &str)] = &[
    ("grave", "AÀEÈIÌOÒUÙaàeèiìoòuù"),
    ("acute", "AÁEÉIÍOÓUÚYÝaáeéiíoóuúyýCĆcćNŃnńSŚsśZŹzźLĹlĺRŔrŕ"),
    ("circumflex", "AÂEÊIÎOÔUÛaâeêiîoôuûCĈcĉGĜgĝSŜsŝ"),
    ("tilde", "AÃNÑOÕaãnñoõ"),
    ("dieresis", "AÄEËIÏOÖUÜYŸaäeëiïoöuüyÿ"),
    ("ring", "AÅaåUŮuů"),
    ("cedilla", "CÇcçSŞsşTŢtţ"),
    ("caron", "CČcčDĎdďEĚeěNŇnňRŘrřSŠsšTŤtťZŽzž"),
    ("macron", "AĀaāEĒeēIĪiīOŌoōUŪuū"),
    ("breve", "AĂaăGĞgğUŬuŭ"),
    ("ogonek", "AĄaąEĘeęIĮiįUŲuų"),
    ("dotaccent", "CĊcċEĖeėGĠgġZŻzżIİ"),
    ("hungarumlaut", "OŐoőUŰuű"),
    ("commaaccent", "SȘsșTȚtț"),
];

/// Glyph names that are neither a letter with an accent nor follow a
/// pattern.
const NAMES: &[(&str, char)] = &[
    ("space", ' '),
    ("exclam", '!'),
    ("quotedbl", '"'),
    ("numbersign", '#'),
    ("dollar", '$'),
    ("percent", '%'),
    ("ampersand", '&'),
    ("quotesingle", '\''),
    ("parenleft", '('),
    ("parenright", ')'),
    ("asterisk", '*'),
    ("plus", '+'),
    ("comma", ','),
    ("hyphen", '-'),
    ("minus", '−'),
    ("period", '.'),
    ("slash", '/'),
    ("zero", '0'),
    ("one", '1'),
    ("two", '2'),
    ("three", '3'),
    ("four", '4'),
    ("five", '5'),
    ("six", '6'),
    ("seven", '7'),
    ("eight", '8'),
    ("nine", '9'),
    ("colon", ':'),
    ("semicolon", ';'),
    ("less", '<'),
    ("equal", '='),
    ("greater", '>'),
    ("question", '?'),
    ("at", '@'),
    ("bracketleft", '['),
    ("backslash", '\\'),
    ("bracketright", ']'),
    ("asciicircum", '^'),
    ("underscore", '_'),
    ("grave", '`'),
    ("braceleft", '{'),
    ("bar", '|'),
    ("braceright", '}'),
    ("asciitilde", '~'),
    ("exclamdown", '¡'),
    ("cent", '¢'),
    ("sterling", '£'),
    ("currency", '¤'),
    ("yen", '¥'),
    ("brokenbar", '¦'),
    ("section", '§'),
    ("dieresis", '¨'),
    ("copyright", '©'),
    ("ordfeminine", 'ª'),
    ("guillemotleft", '«'),
    ("logicalnot", '¬'),
    ("registered", '®'),
    ("macron", '¯'),
    ("degree", '°'),
    ("plusminus", '±'),
    ("acute", '´'),
    ("mu", 'µ'),
    ("paragraph", '¶'),
    ("periodcentered", '·'),
    ("cedilla", '¸'),
    ("ordmasculine", 'º'),
    ("guillemotright", '»'),
    ("onequarter", '¼'),
    ("onehalf", '½'),
    ("threequarters", '¾'),
    ("questiondown", '¿'),
    ("AE", 'Æ'),
    ("ae", 'æ'),
    ("Eth", 'Ð'),
    ("eth", 'ð'),
    ("Thorn", 'Þ'),
    ("thorn", 'þ'),
    ("germandbls", 'ß'),
    ("multiply", '×'),
    ("divide", '÷'),
    ("Oslash", 'Ø'),
    ("oslash", 'ø'),
    ("OE", 'Œ'),
    ("oe", 'œ'),
    ("Lslash", 'Ł'),
    ("lslash", 'ł'),
    ("dotlessi", 'ı'),
    ("fi", 'ﬁ'),
    ("fl", 'ﬂ'),
    ("ff", 'ﬀ'),
    ("ffi", 'ﬃ'),
    ("ffl", 'ﬄ'),
    ("endash", '–'),
    ("emdash", '—'),
    ("quoteleft", '‘'),
    ("quoteright", '’'),
    ("quotedblleft", '“'),
    ("quotedblright", '”'),
    ("quotesinglbase", '‚'),
    ("quotedblbase", '„'),
    ("dagger", '†'),
    ("daggerdbl", '‡'),
    ("bullet", '•'),
    ("ellipsis", '…'),
    ("perthousand", '‰'),
    ("guilsinglleft", '‹'),
    ("guilsinglright", '›'),
    ("fraction", '⁄'),
    ("trademark", '™'),
    ("Euro", '€'),
    ("florin", 'ƒ'),
    ("circumflex", 'ˆ'),
    ("tilde", '˜'),
    ("nbspace", '\u{a0}'),
    ("nonbreakingspace", '\u{a0}'),
    ("sfthyphen", '\u{ad}'),
    ("softhyphen", '\u{ad}'),
    ("afii61352", '№'),
    ("numero", '№'),
    ("afii10023", 'Ё'),
    ("afii10071", 'ё'),
    ("afii10050", 'Ґ'),
    ("afii10098", 'ґ'),
    ("afii10053", 'Є'),
    ("afii10101", 'є'),
    ("afii10055", 'І'),
    ("afii10103", 'і'),
    ("afii10056", 'Ї'),
    ("afii10104", 'ї'),
    ("Alpha", 'Α'),
    ("Beta", 'Β'),
    ("Gamma", 'Γ'),
    ("Delta", 'Δ'),
    ("Epsilon", 'Ε'),
    ("Zeta", 'Ζ'),
    ("Eta", 'Η'),
    ("Theta", 'Θ'),
    ("Iota", 'Ι'),
    ("Kappa", 'Κ'),
    ("Lambda", 'Λ'),
    ("Mu", 'Μ'),
    ("Nu", 'Ν'),
    ("Xi", 'Ξ'),
    ("Omicron", 'Ο'),
    ("Pi", 'Π'),
    ("Rho", 'Ρ'),
    ("Sigma", 'Σ'),
    ("Tau", 'Τ'),
    ("Upsilon", 'Υ'),
    ("Phi", 'Φ'),
    ("Chi", 'Χ'),
    ("Psi", 'Ψ'),
    ("Omega", 'Ω'),
    ("alpha", 'α'),
    ("beta", 'β'),
    ("gamma", 'γ'),
    ("delta", 'δ'),
    ("epsilon", 'ε'),
    ("zeta", 'ζ'),
    ("eta", 'η'),
    ("theta", 'θ'),
    ("iota", 'ι'),
    ("kappa", 'κ'),
    ("lambda", 'λ'),
    ("nu", 'ν'),
    ("xi", 'ξ'),
    ("omicron", 'ο'),
    ("pi", 'π'),
    ("rho", 'ρ'),
    ("sigma", 'σ'),
    ("tau", 'τ'),
    ("upsilon", 'υ'),
    ("phi", 'φ'),
    ("chi", 'χ'),
    ("psi", 'ψ'),
    ("omega", 'ω'),
    ("arrowright", '→'),
    ("arrowleft", '←'),
    ("infinity", '∞'),
    ("lessequal", '≤'),
    ("greaterequal", '≥'),
    ("notequal", '≠'),
    ("approxequal", '≈'),
    ("partialdiff", '∂'),
    ("summation", '∑'),
    ("radical", '√'),
];

/// The character a glyph name stands for, if the name is a known one.
pub(crate) fn glyph_char(name: &str) -> Option<char> {
    // "a.alt", "one.oldstyle": variants of the glyph before the dot.
    let name = name.split('.').next().unwrap_or(name);
    let mut chars = name.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        return Some(only);
    }
    if let Some(&(_, ch)) = NAMES.iter().find(|(known, _)| *known == name) {
        return Some(ch);
    }
    // "uni0416", "u1F600": the code point itself.
    let hex = name.strip_prefix("uni").filter(|hex| hex.len() >= 4).map(|hex| &hex[..4]);
    let hex = hex.or_else(|| name.strip_prefix('u').filter(|hex| (4..=6).contains(&hex.len())));
    if let Some(ch) = hex.and_then(|hex| u32::from_str_radix(hex, 16).ok()).and_then(char::from_u32) {
        return Some(ch);
    }
    // "afii10017" to "afii10049" and "afii10065" to "afii10097": the
    // Russian alphabet, capitals and small letters.
    if let Some(number) = name.strip_prefix("afii").and_then(|n| n.parse::<u32>().ok()) {
        return match number {
            // "Ё" and "ё" (afii10023, afii10071) sit in the middle of the
            // numbering but not of Unicode's alphabet.
            10017..=10022 => char::from_u32(0x410 + number - 10017),
            10024..=10049 => char::from_u32(0x416 + number - 10024),
            10065..=10070 => char::from_u32(0x430 + number - 10065),
            10072..=10097 => char::from_u32(0x436 + number - 10072),
            _ => None,
        };
    }
    // "eacute": a letter and the name of its accent.
    let base = name.chars().next()?;
    let accent = &name[base.len_utf8()..];
    let (_, pairs) = ACCENTS.iter().find(|(known, _)| *known == accent)?;
    let mut letters = pairs.chars();
    while let (Some(plain), Some(accented)) = (letters.next(), letters.next()) {
        if plain == base {
            return Some(accented);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings() {
        assert_eq!(Encoding::WinAnsi.char(0x41), Some('A'));
        assert_eq!(Encoding::WinAnsi.char(0x93), Some('“'));
        assert_eq!(Encoding::WinAnsi.char(0xe9), Some('é'));
        assert_eq!(Encoding::MacRoman.char(0x8e), Some('é'));
        assert_eq!(Encoding::MacRoman.char(0xd2), Some('“'));
        assert_eq!(Encoding::Standard.char(0xae), Some('ﬁ'));
        assert_eq!(Encoding::Standard.char(0x27), Some('’'));
        assert_eq!(Encoding::Standard.char(0xe9), Some('Ø'));
        assert_eq!(Encoding::Standard.char(0x80), None);
        assert_eq!(MAC_ROMAN_HIGH.chars().count(), 128);
        assert_eq!(WIN_ANSI_HIGH.chars().count(), 32);
        assert_eq!((PDF_DOC_LOW.chars().count(), PDF_DOC_HIGH.chars().count()), (8, 31));
        let own =
            [0x41, 0x1f, 0x85, 0x8d, 0x8e, 0x90, 0x9e, 0xa0, 0xe9].map(|code| Encoding::PdfDoc.char(code));
        assert_eq!(own.map(Option::unwrap), ['A', '˜', '–', '“', '”', '’', 'ž', '€', 'é']);
        assert_eq!(Encoding::PdfDoc.char(0x9f), None);
        assert_eq!(Encoding::from_name("WinAnsiEncoding"), Some(Encoding::WinAnsi));
        assert_eq!(Encoding::WinAnsi.table()[0x20], ' ');
    }

    #[test]
    fn glyph_names() {
        for (name, expected) in [
            ("A", 'A'),
            ("eacute", 'é'),
            ("Scaron", 'Š'),
            ("ntilde", 'ñ'),
            ("udieresis", 'ü'),
            ("ccedilla", 'ç'),
            ("quotedblleft", '“'),
            ("emdash", '—'),
            ("fi", 'ﬁ'),
            ("afii10017", 'А'),
            ("afii10049", 'Я'),
            ("afii10065", 'а'),
            ("afii10097", 'я'),
            ("afii10022", 'Е'),
            ("afii10024", 'Ж'),
            ("afii10070", 'е'),
            ("afii10072", 'ж'),
            ("afii10071", 'ё'),
            ("uni0416", 'Ж'),
            ("u1F600", '😀'),
            ("alpha", 'α'),
            ("a.sc", 'a'),
            ("one.oldstyle", '1'),
            ("Euro", '€'),
        ] {
            assert_eq!(glyph_char(name), Some(expected), "{name}");
        }
        for unknown in ["g123", "cid00042", "", "xacute", "afii99999"] {
            assert_eq!(glyph_char(unknown), None, "{unknown}");
        }
    }
}
