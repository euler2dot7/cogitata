//! Rule-based hyphenation.
//!
//! Implements [`cogitata_layout::Hyphenator`] with a handful of syllable
//! rules instead of pattern dictionaries. That works well for languages
//! whose spelling follows their syllables - the Slavic languages written
//! in Cyrillic and the Romance languages - and needs no data files.
//! English, German and French do not hyphenate by simple rules, so
//! [`SyllableHyphenator::for_language`] returns `None` for them: they
//! are hyphenated by patterns (the module `patterns`, with the feature
//! of that name). [`for_language`] gives the one that suits a language.
//!
//! The rules, for a break before letter `i`:
//!
//! 1. `V|CV` - before a single consonant between vowels: `fi-lo-so-fia`.
//! 2. `VC|CV` - between two consonants: `im-por-tan-te`, `клас-си-чес-кая`.
//! 3. Romance only: a cluster that starts a syllable stays together
//!    (`pa-dre`, `que-sto`, `ba-gno`) and the break moves in front of it.
//!
//! Each side of a break keeps at least two letters and at least one vowel,
//! and a break never comes before a Cyrillic sign letter (`ь`, `ъ`), `й`
//! or `ы`.

use cogitata_layout::Hyphenator;

#[cfg(feature = "patterns")]
mod patterns;
#[cfg(feature = "patterns")]
pub use patterns::PatternHyphenator;

/// The hyphenator for the language of a book, by its tag (`ru`, `en-GB`,
/// `pt_BR`...). `None` if the language is not one that can be hyphenated
/// here: its text is then not hyphenated.
pub fn for_language(tag: &str) -> Option<Box<dyn Hyphenator>> {
    if let Some(rules) = SyllableHyphenator::for_language(tag) {
        return Some(Box::new(rules));
    }
    #[cfg(feature = "patterns")]
    if let Some(patterns) = PatternHyphenator::for_language(tag) {
        return Some(Box::new(patterns));
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rules {
    Cyrillic,
    /// Italian and Latin: "s" goes with the consonant after it.
    Romance,
    /// Portuguese and Romanian: "s" stays with the vowel before it.
    Iberian,
    /// Spanish: the same, and "ll" and "rr" are one letter.
    Spanish,
}

/// Hyphenates by syllable rules; see the crate documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyllableHyphenator {
    rules: Rules,
}

impl SyllableHyphenator {
    /// The hyphenator for a language tag such as `ru`, `it` or `pt-BR`.
    /// `None` if the language is not one these rules suit.
    pub fn for_language(tag: &str) -> Option<Self> {
        let primary = tag.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
        let rules = match primary.as_str() {
            "ru" | "rus" | "uk" | "ukr" | "be" | "bel" | "bg" | "bul" => Rules::Cyrillic,
            "it" | "ita" | "la" | "lat" => Rules::Romance,
            "es" | "spa" => Rules::Spanish,
            "pt" | "por" | "ro" | "ron" | "rum" => Rules::Iberian,
            _ => return None,
        };
        Some(Self { rules })
    }

    fn is_vowel(self, ch: char) -> bool {
        match self.rules {
            Rules::Cyrillic => "аеёиоуыэюяіїє".contains(ch),
            Rules::Romance | Rules::Iberian | Rules::Spanish => {
                "aeiouàáâãäèéêëìíîïòóôõöùúûüăyæœ".contains(ch)
            }
        }
    }

    /// Two consonants that begin a syllable together and are not split.
    fn is_cluster(self, first: char, second: char) -> bool {
        match self.rules {
            Rules::Cyrillic => false,
            Rules::Romance | Rules::Iberian | Rules::Spanish => match second {
                // "pa-dre", but "car-lo", "on-ra".
                'l' | 'r' if first == second => self.rules == Rules::Spanish,
                'l' | 'r' => matches!(first, 'b' | 'c' | 'd' | 'f' | 'g' | 'k' | 'p' | 't' | 'v'),
                'h' if self.rules == Rules::Spanish => first == 'c',
                'h' => matches!(first, 'c' | 'g' | 'l' | 'n' | 'p' | 't'),
                'n' if first == 'g' => self.rules == Rules::Romance,
                _ => first == 's' && second != 's' && self.rules == Rules::Romance,
            },
        }
    }

    /// Letters a line must not start with.
    fn cannot_start(self, ch: char) -> bool {
        self.rules == Rules::Cyrillic && matches!(ch, 'ь' | 'ъ' | 'й' | 'ы')
    }
}

impl Hyphenator for SyllableHyphenator {
    fn hyphenate(&self, word: &str, breaks: &mut Vec<usize>) {
        // (byte offset, lower-case letter) for each character.
        let letters: Vec<(usize, char)> =
            word.char_indices().map(|(at, ch)| (at, ch.to_lowercase().next().unwrap_or(ch))).collect();
        let n = letters.len();
        if n < 4 {
            return;
        }
        let vowel = |i: usize| self.is_vowel(letters[i].1);
        // vowels_before[i]: number of vowels among letters[..i].
        let mut vowels_before = Vec::with_capacity(n + 1);
        vowels_before.push(0u32);
        for i in 0..n {
            vowels_before.push(vowels_before[i] + u32::from(vowel(i)));
        }
        let total = vowels_before[n];

        for i in 2..=n - 2 {
            let (previous, current) = (letters[i - 1].1, letters[i].1);
            if vowels_before[i] == 0 || vowels_before[i] == total || self.cannot_start(current) {
                continue;
            }
            // A Cyrillic sign letter belongs to the consonant before it.
            let after_sign = self.rules == Rules::Cyrillic && matches!(previous, 'ь' | 'ъ');
            let allowed = if vowel(i) {
                // Only after a sign letter: `подъ-езд`.
                after_sign
            } else if vowel(i - 1) {
                // V|CV, or V|CCV when the two consonants form a cluster.
                vowel(i + 1) || (i + 2 < n && self.is_cluster(current, letters[i + 1].1))
            } else {
                // VC|C: split two consonants unless they belong together.
                let consonant = if after_sign { i - 2 } else { i - 1 };
                let after_vowel = consonant >= 1 && vowel(consonant - 1);
                if matches!(self.rules, Rules::Iberian | Rules::Spanish) {
                    // "ins-tan-te": the "s" after another consonant stays before the break.
                    let stays = current == 's' && !vowel(i + 1);
                    let after_s = previous == 's' && i >= 3 && !vowel(i - 2) && vowel(i - 3);
                    (after_vowel && !stays || after_s) && !self.is_cluster(previous, current)
                } else {
                    after_vowel && !self.is_cluster(letters[consonant].1, current)
                }
            };
            if allowed {
                breaks.push(letters[i].0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Show a word with all its permitted breaks.
    fn split(language: &str, word: &str) -> String {
        let mut breaks = Vec::new();
        SyllableHyphenator::for_language(language).unwrap().hyphenate(word, &mut breaks);
        let mut out = String::new();
        for (at, ch) in word.char_indices() {
            if breaks.contains(&at) {
                out.push('-');
            }
            out.push(ch);
        }
        out
    }

    #[test]
    fn russian() {
        for expected in [
            "фи-ло-со-фии",
            "ин-тер-пре-та-ция",
            "клас-си-чес-кая",
            "ве-роят-нос-ти",
            "боль-шой",
            "подъ-езд",
            "май-ка",
            "Оп-ре-де-ле-ние",
            "рав-но-воз-мож-ных",
            "стра-на",
            "яма",
            "вдруг",
        ] {
            assert_eq!(split("ru", &expected.replace('-', "")), expected);
        }
    }

    #[test]
    fn italian() {
        for expected in [
            "fi-lo-so-fia",
            "im-por-tan-za",
            "que-sto",
            "pa-dre",
            "ba-gno",
            "ac-qua",
            "det-trat-to-ri",
            "Fer-di-nan-do",
            "ca-rat-te-riz-za-va-no",
            "Am-ster-dam",
            "più",
            "idea",
            "car-lo",
            "en-ri-co",
            "pro-ble-ma",
        ] {
            assert_eq!(split("it", &expected.replace('-', "")), expected);
        }
        for expected in ["sub-stan-tia", "co-gni-tio", "es-sen-tia", "af-fec-tus"] {
            assert_eq!(split("la", &expected.replace('-', "")), expected);
        }
    }

    #[test]
    fn spanish_and_portuguese() {
        for expected in [
            "des-de",
            "es-te",
            "nos-tro",
            "hon-ra",
            "per-la",
            "pa-dre",
            "dig-no",
            "mu-cho",
            "ca-lle",
            "pe-rro",
            "ins-tan-te",
            "obs-tá-cu-lo",
            "cons-truir",
            "ca-ba-lle-ro",
            "her-mo-su-ra",
            "ver-güen-za",
        ] {
            assert_eq!(split("es", &expected.replace('-', "")), expected);
        }
        for expected in
            ["des-de", "gos-to", "car-ro", "pas-so", "mi-nha", "fi-lho", "pa-la-vra", "ins-tan-te"]
        {
            assert_eq!(split("pt-BR", &expected.replace('-', "")), expected);
        }
    }

    #[test]
    fn breaks_are_ascending_byte_offsets_on_character_boundaries() {
        let word = "интерпретация";
        let mut breaks = Vec::new();
        SyllableHyphenator::for_language("ru-RU").unwrap().hyphenate(word, &mut breaks);
        assert!(breaks.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(breaks.iter().all(|&at| word.is_char_boundary(at) && at > 0 && at < word.len()));
    }

    #[test]
    fn only_suitable_languages() {
        assert!(SyllableHyphenator::for_language("pt_BR").is_some());
        assert!(SyllableHyphenator::for_language("UK").is_some());
        for unsuitable in ["en", "en-US", "de", "fr", "zh", ""] {
            assert!(SyllableHyphenator::for_language(unsuitable).is_none(), "{unsuitable}");
        }
        // Every language that can be hyphenated one way or the other.
        for by_rules in ["ru", "it", "pt_BR"] {
            assert!(for_language(by_rules).is_some(), "{by_rules}");
        }
        for by_patterns in ["en", "en-GB", "de", "fr-CA"] {
            assert_eq!(for_language(by_patterns).is_some(), cfg!(feature = "patterns"), "{by_patterns}");
        }
        assert!(for_language("zh").is_none());
    }
}
