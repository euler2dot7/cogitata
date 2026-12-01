//! Hyphenation by patterns (Liang's method, as in TeX).
//!
//! English, German and French do not break by simple rules: where a
//! word may be broken was learnt from dictionaries and is kept as
//! thousands of short *patterns*. A pattern is a few letters with
//! digits between them, `hy3ph` for example: wherever the letters are
//! found in a word, each digit is a vote on the place where it stands.
//! The largest digit at a place wins; a word may be broken where the
//! winner is odd. A dot stands for the start or the end of the word.
//!
//! The pattern lists are those of the TeX project (`patterns/`, with
//! their licences). Only the list of the book's language is read, when
//! the book is opened.

use std::collections::HashMap;

use cogitata_layout::Hyphenator;

/// Hyphenates by patterns; see the module documentation.
pub struct PatternHyphenator {
    /// The patterns as they are written, each under the hash of its
    /// letters.
    patterns: HashMap<u64, &'static str>,
    /// Letters in the longest pattern.
    longest: usize,
    /// Words that the patterns get wrong, with where they do break
    /// (in letters from the start of the word).
    exceptions: HashMap<String, Vec<usize>>,
    /// The fewest letters that stay before a break, and after it.
    least_before: usize,
    least_after: usize,
}

impl std::fmt::Debug for PatternHyphenator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PatternHyphenator").field("patterns", &self.patterns.len()).finish_non_exhaustive()
    }
}

/// The hash of some letters (FNV-1a), made a letter at a time.
const HASH_START: u64 = 0xcbf2_9ce4_8422_2325;
fn hash_with(hash: u64, letter: char) -> u64 {
    (hash ^ u64::from(u32::from(letter))).wrapping_mul(0x0000_0100_0000_01b3)
}

/// The letters of a pattern, without its digits.
fn letters_of(pattern: &str) -> impl Iterator<Item = char> + '_ {
    pattern.chars().filter(|ch| !ch.is_ascii_digit())
}

impl PatternHyphenator {
    /// The hyphenator for a language tag such as `en`, `en-GB`, `de` or
    /// `fr-CA`. `None` if there are no patterns for the language.
    pub fn for_language(tag: &str) -> Option<Self> {
        let tag = tag.to_ascii_lowercase();
        let mut parts = tag.split(['-', '_']);
        let (primary, region) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        Some(match primary {
            // English is broken by how a word is said in America and
            // by where it comes from in Britain: two lists.
            "en" | "eng" if matches!(region, "gb" | "uk" | "ie" | "au" | "nz" | "za" | "in") => Self::new(
                include_str!("../patterns/hyph-en-gb.pat.txt"),
                include_str!("../patterns/hyph-en-gb.hyp.txt"),
                (2, 3),
            ),
            "en" | "eng" => Self::new(
                include_str!("../patterns/hyph-en-us.pat.txt"),
                include_str!("../patterns/hyph-en-us.hyp.txt"),
                (2, 3),
            ),
            "de" | "deu" | "ger" => Self::new(include_str!("../patterns/hyph-de-1996.pat.txt"), "", (2, 2)),
            "fr" | "fra" | "fre" => Self::new(include_str!("../patterns/hyph-fr.pat.txt"), "", (2, 2)),
            _ => return None,
        })
    }

    /// From a list of patterns and a list of exceptions (`ta-ble`), a
    /// word to a line; and the fewest letters before and after a break.
    fn new(patterns: &'static str, exceptions: &str, (least_before, least_after): (usize, usize)) -> Self {
        let mut by_letters = HashMap::new();
        let mut longest = 0;
        for pattern in patterns.split_ascii_whitespace() {
            let (hash, length) = letters_of(pattern)
                .fold((HASH_START, 0), |(hash, length), ch| (hash_with(hash, ch), length + 1));
            by_letters.insert(hash, pattern);
            longest = longest.max(length);
        }
        let exceptions = exceptions
            .split_ascii_whitespace()
            .map(|word| {
                let breaks = word
                    .split('-')
                    .scan(0, |letters, part| {
                        *letters += part.chars().count();
                        Some(*letters)
                    })
                    .collect::<Vec<_>>();
                // The last "break" is the end of the word.
                let breaks = breaks[..breaks.len().saturating_sub(1)].to_vec();
                (word.replace('-', ""), breaks)
            })
            .collect();
        Self { patterns: by_letters, longest, exceptions, least_before, least_after }
    }

    /// The votes on each place of a word: `votes[i]` is for the place
    /// before `text[i]`. `text` is the word in small letters with a dot
    /// before and after it.
    fn votes(&self, text: &[char]) -> Vec<u8> {
        let mut votes = vec![0u8; text.len() + 1];
        for start in 0..text.len() {
            let mut hash = HASH_START;
            for end in start..text.len().min(start + self.longest) {
                hash = hash_with(hash, text[end]);
                let Some(pattern) = self.patterns.get(&hash) else {
                    continue;
                };
                // Two lists of letters can have one hash: look.
                if !letters_of(pattern).eq(text[start..=end].iter().copied()) {
                    continue;
                }
                let mut at = start;
                for ch in pattern.chars() {
                    match ch.to_digit(10) {
                        Some(vote) => votes[at] = votes[at].max(vote as u8),
                        None => at += 1,
                    }
                }
            }
        }
        votes
    }
}

impl Hyphenator for PatternHyphenator {
    fn hyphenate(&self, word: &str, breaks: &mut Vec<usize>) {
        // (byte offset, lower-case letter) for each character.
        let letters: Vec<(usize, char)> =
            word.char_indices().map(|(at, ch)| (at, ch.to_lowercase().next().unwrap_or(ch))).collect();
        let count = letters.len();
        if count < self.least_before + self.least_after {
            return;
        }
        let allowed = self.least_before..=count - self.least_after;
        if !self.exceptions.is_empty() {
            let lower: String = letters.iter().map(|&(_, ch)| ch).collect();
            if let Some(known) = self.exceptions.get(&lower) {
                breaks.extend(known.iter().filter(|at| allowed.contains(at)).map(|&at| letters[at].0));
                return;
            }
        }
        let text: Vec<char> = std::iter::once('.')
            .chain(letters.iter().map(|&(_, ch)| ch))
            .chain(std::iter::once('.'))
            .collect();
        let votes = self.votes(&text);
        // The place before letter `i` is the one before `text[i + 1]`.
        breaks.extend(allowed.filter(|&i| votes[i + 1] % 2 == 1).map(|i| letters[i].0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Show a word with all its permitted breaks.
    fn split(language: &str, word: &str) -> String {
        let mut breaks = Vec::new();
        PatternHyphenator::for_language(language).unwrap().hyphenate(word, &mut breaks);
        assert!(breaks.windows(2).all(|pair| pair[0] < pair[1]), "{word}: {breaks:?}");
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
    fn english() {
        // As TeX breaks them. Two letters do not go to the next line
        // alone: `com-puter`, not `com-put-er`.
        for expected in [
            "hy-phen-ation",
            "com-puter",
            "al-go-rithm",
            "phi-los-o-phy",
            "un-der-stand-ing",
            "knowl-edge",
            "Uni-ver-sity",
            // From the list of exceptions.
            "as-so-ciate",
            "ta-ble",
            "the",
            "into",
            "area",
        ] {
            assert_eq!(split("en", &expected.replace('-', "")), expected);
        }
        // British English has a list of its own.
        for expected in ["philo-sophy", "col-our", "how-ever", "hy-phen-a-tion"] {
            assert_eq!(split("en-GB", &expected.replace('-', "")), expected);
        }
    }

    #[test]
    fn german() {
        for expected in [
            "Sil-ben-tren-nung",
            "Phi-lo-so-phie",
            "Wis-sen-schaft",
            "Er-kennt-nis",
            "Stra-ße",
            // The spelling of 1996: `ck` stays together.
            "Zu-cker",
            "mög-lich",
            "Über",
        ] {
            assert_eq!(split("de", &expected.replace('-', "")), expected);
        }
    }

    #[test]
    fn french() {
        for expected in [
            "ty-po-gra-phie",
            "phi-lo-so-phie",
            "en-ten-de-ment",
            "dé-ve-lop-pe-ment",
            "si-gni-fi-ca-tion",
            // The French list keeps `con` from ending a line.
            "connais-sance",
            "œuvre",
            "être",
        ] {
            assert_eq!(split("fr_FR", &expected.replace('-', "")), expected);
        }
    }

    #[test]
    fn breaks_are_on_character_boundaries_and_short_words_have_none() {
        let hyphenator = PatternHyphenator::for_language("de-AT").unwrap();
        let word = "Größenverhältnisse";
        let mut breaks = Vec::new();
        hyphenator.hyphenate(word, &mut breaks);
        assert!(breaks.len() >= 3, "{breaks:?}");
        assert!(breaks.iter().all(|&at| word.is_char_boundary(at) && at > 0 && at < word.len()));
        for short in ["", "a", "ab", "abc"] {
            breaks.clear();
            hyphenator.hyphenate(short, &mut breaks);
            assert!(breaks.is_empty(), "{short}");
        }
        assert!(PatternHyphenator::for_language("ru").is_none());
        assert!(PatternHyphenator::for_language("").is_none());
    }

    #[test]
    fn a_pattern_votes_where_its_digits_stand() {
        let hyphenator = PatternHyphenator::new("a1b 1c 2bc .ab4c", "ab-ab-c", (1, 1));
        let votes = |word: &str| hyphenator.votes(&word.chars().collect::<Vec<_>>());
        // `.xabc.`: after the a (1), before the b of bc (2 beats the
        // 1 of `a1b`), before the c (1).
        assert_eq!(votes(".xabc."), [0, 0, 0, 2, 1, 0, 0]);
        // At the start of a word `.ab4c` forbids the last of them.
        assert_eq!(votes(".abc."), [0, 0, 2, 4, 0, 0]);
        // An exception is taken as it is written.
        let mut breaks = Vec::new();
        hyphenator.hyphenate("ABABC", &mut breaks);
        assert_eq!(breaks, [2, 4]);
    }
}
