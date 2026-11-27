//! `ToUnicode` tables: the Unicode text of each character code of a font.

use std::collections::HashMap;

use crate::object::{Lexer, Object, Token};

/// A range of more codes than this is taken to be damaged.
const MAX_RANGE: u32 = 65_536;

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct CMap {
    /// Codes that map to one character: by far the most.
    chars: HashMap<u32, char>,
    /// Codes that map to several (a ligature's letters).
    strings: HashMap<u32, Box<str>>,
    /// Runs of codes that map to consecutive characters: first code,
    /// last code, first character.
    ranges: Vec<(u32, u32, u32)>,
    /// How many bytes a code takes, if the table says.
    pub code_bytes: Option<usize>,
}

/// A code as a number: the bytes of its string, big-endian.
fn code(object: &Object) -> Option<u32> {
    let bytes = object.as_bytes()?;
    (bytes.len() <= 4).then(|| bytes.iter().fold(0u32, |value, &byte| (value << 8) | u32::from(byte)))
}

/// The text a destination string stands for: UTF-16, big-endian.
fn text(object: &Object) -> Option<String> {
    let bytes = object.as_bytes()?;
    if bytes.len() == 1 {
        return Some(char::from(bytes[0]).to_string());
    }
    let units = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
    let text: String = char::decode_utf16(units).filter_map(Result::ok).collect();
    (!text.is_empty()).then_some(text)
}

impl CMap {
    pub fn parse(data: &[u8]) -> Self {
        let mut map = Self::default();
        let mut lexer = Lexer::new(data, 0);
        let mut operands: Vec<Object> = Vec::new();
        // Between "begin..." and "end...", the operands are the entries.
        while let Some(token) = lexer.token() {
            match token {
                Token::Object(object) => operands.push(object),
                Token::Keyword(b"endcodespacerange") => {
                    let longest = operands.iter().filter_map(Object::as_bytes).map(<[u8]>::len).max();
                    map.code_bytes = map.code_bytes.max(longest.filter(|&bytes| bytes > 0));
                    operands.clear();
                }
                Token::Keyword(b"endbfchar") => {
                    for pair in operands.as_chunks::<2>().0 {
                        if let (Some(source), Some(target)) = (code(&pair[0]), text(&pair[1])) {
                            map.set(source, &target);
                        }
                    }
                    operands.clear();
                }
                Token::Keyword(b"endbfrange") => {
                    for triple in operands.as_chunks::<3>().0 {
                        let (Some(first), Some(last)) = (code(&triple[0]), code(&triple[1])) else {
                            continue;
                        };
                        if last < first || last - first >= MAX_RANGE {
                            continue;
                        }
                        match &triple[2] {
                            // One target per code.
                            Object::Array(targets) => {
                                for (offset, target) in
                                    targets.iter().enumerate().take((last - first + 1) as usize)
                                {
                                    if let Some(target) = text(target) {
                                        map.set(first + offset as u32, &target);
                                    }
                                }
                            }
                            // A first target; the codes that follow get the
                            // characters that follow.
                            target => {
                                let Some(target) = text(target) else { continue };
                                let mut chars = target.chars();
                                match (chars.next(), chars.next()) {
                                    (Some(only), None) => map.ranges.push((first, last, only as u32)),
                                    _ => {
                                        // A string: its last character counts up.
                                        let mut prefix: Vec<char> = target.chars().collect();
                                        let Some(end) = prefix.pop() else { continue };
                                        for offset in 0..=last - first {
                                            let Some(end) = char::from_u32(end as u32 + offset) else {
                                                break;
                                            };
                                            let string: String =
                                                prefix.iter().copied().chain([end]).collect();
                                            map.set(first + offset, &string);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    operands.clear();
                }
                Token::Keyword(word) if word.starts_with(b"begin") => operands.clear(),
                Token::Keyword(_) => {}
            }
            // Outside the tables there is PostScript this reader skips;
            // do not let its operands pile up.
            if operands.len() > 4 * MAX_RANGE as usize {
                operands.clear();
            }
        }
        map.ranges.sort_unstable();
        map
    }

    fn set(&mut self, code: u32, text: &str) {
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(only), None) => {
                self.chars.insert(code, only);
            }
            _ => {
                self.strings.insert(code, text.into());
            }
        }
    }

    /// How many entries the table has.
    pub fn len(&self) -> usize {
        self.chars.len() + self.strings.len() + self.ranges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty() && self.strings.is_empty() && self.ranges.is_empty()
    }

    /// Append the text of a code to `out`. Returns whether the table has it.
    pub fn write(&self, code: u32, out: &mut String) -> bool {
        if let Some(&ch) = self.chars.get(&code) {
            out.push(ch);
            return true;
        }
        if let Some(string) = self.strings.get(&code) {
            out.push_str(string);
            return true;
        }
        let at = self.ranges.partition_point(|&(first, ..)| first <= code);
        let found = at.checked_sub(1).map(|index| self.ranges[index]).filter(|&(_, last, _)| code <= last);
        match found.and_then(|(first, _, target)| char::from_u32(target + code - first)) {
            Some(ch) => {
                out.push(ch);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &[u8] = b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap
1 begincodespacerange <0000> <FFFF> endcodespacerange
3 beginbfchar
<0003> <0020>
<0010> <00660069>
<0011> <D83DDE00>
endbfchar
2 beginbfrange
<0024> <0026> <0041>
<0100> <0102> [<0410> <0411> <04120301>]
endbfrange
1 beginbfrange <0200> <0202> <00660061> endbfrange
endcmap CMapName currentdict /CMap defineresource pop end end";

    #[test]
    fn maps_characters_strings_and_ranges() {
        let map = CMap::parse(TABLE);
        let text = |code: u32| {
            let mut out = String::new();
            map.write(code, &mut out).then_some(out)
        };
        assert_eq!(map.code_bytes, Some(2));
        assert_eq!(text(0x03).as_deref(), Some(" "));
        assert_eq!(text(0x10).as_deref(), Some("fi"), "a ligature is its letters");
        assert_eq!(text(0x11).as_deref(), Some("😀"), "a surrogate pair is one character");
        assert_eq!(text(0x24).as_deref(), Some("A"));
        assert_eq!(text(0x26).as_deref(), Some("C"));
        assert_eq!(text(0x27), None);
        assert_eq!(text(0x101).as_deref(), Some("Б"));
        assert_eq!(text(0x102).as_deref(), Some("В\u{301}"));
        assert_eq!(text(0x202).as_deref(), Some("fc"), "the last character of a string counts up");
        assert!(CMap::parse(b"garbage (((").is_empty());
        assert_eq!(CMap::parse(b"1 begincodespacerange <00> <FF> endcodespacerange").code_bytes, Some(1));
    }
}
