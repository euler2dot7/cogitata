//! PDF's data types and their syntax.
//!
//! A PDF file is a tree of these objects: numbers, strings, names,
//! arrays and dictionaries, some of them streams of bytes. The same
//! syntax is used inside page content, where objects are the operands of
//! drawing operators; [`Lexer::token`] reads both.

use std::rc::Rc;

/// A reference to an object of the file by its number. (Generation
/// numbers are ignored: in a valid file a number names one object.)
pub(crate) type ObjectId = u32;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Object {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    /// Bytes; their meaning as text depends on where the string is used.
    String(Rc<[u8]>),
    Name(Rc<str>),
    Array(Rc<[Object]>),
    Dict(Rc<Dict>),
    /// A dictionary followed by data, which starts at this offset of the
    /// file.
    Stream(Rc<Dict>, usize),
    Ref(ObjectId),
}

/// A dictionary. They are small, so a list searched in order is both
/// smaller and faster than a hash map.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Dict(pub Vec<(Rc<str>, Object)>);

impl Dict {
    pub fn get(&self, key: &str) -> Option<&Object> {
        self.0.iter().find(|(name, _)| &**name == key).map(|(_, value)| value)
    }
}

impl Object {
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Object::Int(value) => Some(*value),
            Object::Real(value) => Some(*value as i64),
            _ => None,
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Object::Int(value) => Some(*value as f64),
            Object::Real(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_name(&self) -> Option<&str> {
        match self {
            Object::Name(name) => Some(name),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Object::String(bytes) => Some(bytes),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Object]> {
        match self {
            Object::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The dictionary of a dictionary or of a stream.
    pub fn as_dict(&self) -> Option<&Rc<Dict>> {
        match self {
            Object::Dict(dict) | Object::Stream(dict, _) => Some(dict),
            _ => None,
        }
    }
}

/// What the lexer finds next.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Token<'a> {
    Object(Object),
    /// A bare word: an operator of page content, or `obj`, `stream`, `R`...
    Keyword(&'a [u8]),
}

fn is_space(byte: u8) -> bool {
    matches!(byte, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delimiter(byte: u8) -> bool {
    matches!(byte, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

fn hex_value(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
}

/// Arrays and dictionaries nested deeper than this are not followed: no
/// real file needs it, and a hostile one must not overflow the stack.
const MAX_DEPTH: u32 = 64;

/// Reads objects from bytes. Never fails on malformed input: what cannot
/// be read becomes `Null` or ends the reading.
#[derive(Debug, Clone)]
pub(crate) struct Lexer<'a> {
    pub data: &'a [u8],
    pub pos: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos: pos.min(data.len()) }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    pub fn skip_space(&mut self) {
        while let Some(byte) = self.peek() {
            if is_space(byte) {
                self.pos += 1;
            } else if byte == b'%' {
                // A comment runs to the end of the line.
                while self.peek().is_some_and(|b| b != b'\n' && b != b'\r') {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    /// The next token; `None` at the end of the data.
    pub fn token(&mut self) -> Option<Token<'a>> {
        self.token_at_depth(0)
    }

    /// The next object; keywords read as `Null`.
    pub fn object(&mut self) -> Option<Object> {
        match self.token()? {
            Token::Object(object) => Some(object),
            Token::Keyword(_) => Some(Object::Null),
        }
    }

    /// Whether the keyword `word` comes next; if so, it is consumed.
    pub fn keyword(&mut self, word: &[u8]) -> bool {
        self.skip_space();
        let end = self.pos + word.len();
        let found = self.data.get(self.pos..end) == Some(word)
            && self.data.get(end).is_none_or(|&after| is_space(after) || is_delimiter(after));
        if found {
            self.pos = end;
        }
        found
    }

    fn token_at_depth(&mut self, depth: u32) -> Option<Token<'a>> {
        self.skip_space();
        let byte = self.peek()?;
        let object = match byte {
            b'/' => {
                self.pos += 1;
                Object::Name(self.name())
            }
            b'(' => Object::String(self.literal_string().into()),
            b'<' if self.data.get(self.pos + 1) == Some(&b'<') => {
                self.pos += 2;
                Object::Dict(Rc::new(self.dict(depth)))
            }
            b'<' => Object::String(self.hex_string().into()),
            b'[' => {
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b']') => {
                            self.pos += 1;
                            break;
                        }
                        Some(_) if depth >= MAX_DEPTH => self.pos += 1,
                        Some(_) => match self.token_at_depth(depth + 1) {
                            Some(Token::Object(item)) => items.push(item),
                            // "1 0 R": the two numbers before it were a reference.
                            Some(Token::Keyword(b"R")) => fold_reference(&mut items),
                            Some(Token::Keyword(_)) => {}
                            None => break,
                        },
                    }
                }
                Object::Array(items.into())
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => self.number(),
            // Stray closing brackets: skip them rather than stall.
            b')' | b']' | b'>' | b'{' | b'}' => {
                self.pos += 1;
                return self.token_at_depth(depth);
            }
            _ => {
                let start = self.pos;
                while self.peek().is_some_and(|b| !is_space(b) && !is_delimiter(b)) {
                    self.pos += 1;
                }
                return Some(match &self.data[start..self.pos] {
                    b"true" => Token::Object(Object::Bool(true)),
                    b"false" => Token::Object(Object::Bool(false)),
                    b"null" => Token::Object(Object::Null),
                    word => Token::Keyword(word),
                });
            }
        };
        Some(Token::Object(object))
    }

    fn name(&mut self) -> Rc<str> {
        let mut name = Vec::new();
        while let Some(byte) = self.peek().filter(|&b| !is_space(b) && !is_delimiter(b)) {
            self.pos += 1;
            // "#20" is the byte 0x20.
            let escaped = (byte == b'#')
                .then(|| {
                    Some(
                        hex_value(*self.data.get(self.pos)?)? * 16
                            + hex_value(*self.data.get(self.pos + 1)?)?,
                    )
                })
                .flatten();
            match escaped {
                Some(value) => {
                    name.push(value);
                    self.pos += 2;
                }
                None => name.push(byte),
            }
        }
        String::from_utf8_lossy(&name).into()
    }

    fn number(&mut self) -> Object {
        let start = self.pos;
        let mut real = false;
        while let Some(byte) = self.peek() {
            match byte {
                b'0'..=b'9' | b'+' | b'-' => {}
                b'.' => real = true,
                _ => break,
            }
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.data[start..self.pos]).unwrap_or("0");
        if !real {
            if let Ok(value) = text.parse::<i64>() {
                return Object::Int(value);
            }
        }
        // Tolerate "1.", ".5", "--3" and the like.
        Object::Real(text.parse::<f64>().unwrap_or_else(|_| {
            let cleaned: String =
                text.trim_start_matches(['+', '-']).chars().filter(|c| *c != '-' && *c != '+').collect();
            let value = cleaned.parse::<f64>().unwrap_or(0.0);
            if text.starts_with('-') {
                -value
            } else {
                value
            }
        }))
    }

    fn literal_string(&mut self) -> Vec<u8> {
        self.pos += 1;
        let mut out = Vec::new();
        let mut depth = 1;
        while let Some(byte) = self.peek() {
            self.pos += 1;
            match byte {
                b'(' => {
                    depth += 1;
                    out.push(byte);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(byte);
                }
                b'\\' => {
                    let Some(escaped) = self.peek() else { break };
                    self.pos += 1;
                    match escaped {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        // A backslash at the end of a line continues it.
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut value = u32::from(escaped - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(digit @ b'0'..=b'7') => {
                                        value = value * 8 + u32::from(digit - b'0');
                                        self.pos += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(value as u8);
                        }
                        other => out.push(other),
                    }
                }
                _ => out.push(byte),
            }
        }
        out
    }

    fn hex_string(&mut self) -> Vec<u8> {
        self.pos += 1;
        let mut out = Vec::new();
        let mut high = None;
        while let Some(byte) = self.peek() {
            self.pos += 1;
            if byte == b'>' {
                break;
            }
            if let Some(value) = hex_value(byte) {
                match high.take() {
                    Some(first) => out.push(first * 16 + value),
                    None => high = Some(value),
                }
            }
        }
        // An odd digit at the end stands for itself followed by 0.
        if let Some(first) = high {
            out.push(first * 16);
        }
        out
    }

    fn dict(&mut self, depth: u32) -> Dict {
        let mut entries = Vec::new();
        let mut pending: Vec<Object> = Vec::new();
        let mut key: Option<Rc<str>> = None;
        let close =
            |key: &mut Option<Rc<str>>, pending: &mut Vec<Object>, entries: &mut Vec<(Rc<str>, Object)>| {
                if let (Some(key), Some(value)) = (key.take(), pending.pop()) {
                    entries.push((key, value));
                }
                pending.clear();
            };
        loop {
            self.skip_space();
            match self.peek() {
                None => break,
                Some(b'>') => {
                    self.pos += if self.data.get(self.pos + 1) == Some(&b'>') { 2 } else { 1 };
                    break;
                }
                Some(_) if depth >= MAX_DEPTH => self.pos += 1,
                // A name where a key is due starts the next entry; a name
                // where a value is due is that value.
                Some(b'/') if key.is_none() || !pending.is_empty() => {
                    close(&mut key, &mut pending, &mut entries);
                    self.pos += 1;
                    key = Some(self.name());
                }
                Some(_) => match self.token_at_depth(depth + 1) {
                    Some(Token::Object(value)) => pending.push(value),
                    Some(Token::Keyword(b"R")) => fold_reference(&mut pending),
                    Some(Token::Keyword(_)) => {}
                    None => break,
                },
            }
        }
        close(&mut key, &mut pending, &mut entries);
        Dict(entries)
    }
}

/// Replace the last two numbers ("12 0") by the reference they began.
fn fold_reference(items: &mut Vec<Object>) {
    if let [.., Object::Int(number), Object::Int(_)] = items[..] {
        if let Ok(number) = ObjectId::try_from(number) {
            items.truncate(items.len() - 2);
            items.push(Object::Ref(number));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str) -> Object {
        Lexer::new(source.as_bytes(), 0).object().unwrap()
    }

    fn name(text: &str) -> Object {
        Object::Name(text.into())
    }

    #[test]
    fn scalars_strings_and_names() {
        assert_eq!(read("42"), Object::Int(42));
        assert_eq!(read("-.5"), Object::Real(-0.5));
        assert_eq!(read("3."), Object::Real(3.0));
        assert_eq!(read("true"), Object::Bool(true));
        assert_eq!(read("% comment\n null"), Object::Null);
        assert_eq!(read("/Name#20with#2Fescapes"), name("Name with/escapes"));
        assert_eq!(
            read("(a (nested) \\(paren\\) \\101\\n\\\nb)"),
            Object::String(b"a (nested) (paren) A\nb"[..].into())
        );
        assert_eq!(read("<48 65 6C6c6F7>"), Object::String(b"Hellop"[..].into()));
    }

    #[test]
    fn arrays_dictionaries_and_references() {
        assert_eq!(read("[1 2.5 /N (s) 7 0 R [ ]]").as_array().unwrap().len(), 6);
        assert_eq!(read("[7 0 R]"), Object::Array(vec![Object::Ref(7)].into()));
        let dict =
            read("<< /Type /Page /Parent 3 0 R /Kids [4 0 R 5 0 R] /Count 2 /Sub << /A (x) >> /Flag true >>");
        let dict = dict.as_dict().unwrap();
        assert_eq!(dict.get("Type"), Some(&name("Page")));
        assert_eq!(dict.get("Parent"), Some(&Object::Ref(3)));
        assert_eq!(dict.get("Kids").and_then(Object::as_array).map(<[Object]>::len), Some(2));
        assert_eq!(dict.get("Count").and_then(Object::as_int), Some(2));
        assert!(dict.get("Sub").and_then(Object::as_dict).is_some_and(|sub| sub.get("A").is_some()));
        assert_eq!(dict.get("Missing"), None);
        // A name as a value, directly after its key.
        assert_eq!(read("<</A/B/C 1>>").as_dict().unwrap().0.len(), 2);
    }

    #[test]
    fn operators_and_broken_input() {
        let mut lexer = Lexer::new(b"BT /F1 12 Tf (Hi) Tj ET", 0);
        let mut words = Vec::new();
        while let Some(token) = lexer.token() {
            if let Token::Keyword(word) = token {
                words.push(String::from_utf8_lossy(word).into_owned());
            }
        }
        assert_eq!(words, ["BT", "Tf", "Tj", "ET"]);
        assert!(Lexer::new(b"12 0 obj", 0).keyword(b"12") && !Lexer::new(b"objx", 0).keyword(b"obj"));
        // Unterminated things end at the end of the data.
        for broken in ["(never closed", "<< /A [1 2", "[[[[", "<abc", ")]>> 5"] {
            let mut lexer = Lexer::new(broken.as_bytes(), 0);
            while lexer.token().is_some() {}
        }
        let deep = "[".repeat(10_000);
        assert!(
            Lexer::new(deep.as_bytes(), 0).object().is_some(),
            "deep nesting does not overflow the stack"
        );
    }
}
