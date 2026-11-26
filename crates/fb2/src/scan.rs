//! Cutting the text of an FB2 file into pieces as it arrives.
//!
//! The file is one XML document, but its top is regular: a description,
//! then bodies made of sections, then the pictures. [`Scanner`] is fed
//! the text in whatever portions it comes and hands out whole pieces -
//! the description, each top-level section of a body, what lies between
//! sections - so that each can be parsed and built on its own and let
//! go. Only the piece in hand is in memory, never the document.
//!
//! The scanner looks at four element names (`description`, `body`,
//! `section`, `binary`) and nothing else of the markup, so sloppy
//! markup inside a section does not confuse it; the parser that gets
//! the piece deals with that as it always did. What is and what is not
//! a tag it decides as that parser does (`cogitata_markup`): comments,
//! literal text, processing instructions and declarations are passed
//! over, a `<` that no name follows is text, and an end tag closes the
//! nearest open element of exactly its name, or nothing. It stops at
//! the first picture after a body: the pictures are the end of the
//! file, and are not text.
//!
//! Two things it does not see as the parser of a whole document would,
//! both in files that are not valid FB2: a section inside another
//! element of a body (a `<cite>`, say) is cut out as a section of the
//! body, and a description that comes after the text gives the book its
//! title but no cover page.

/// A piece of the document, whole.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Piece<'a> {
    /// What precedes the first body: the description.
    Head(&'a str),
    /// The tag that opens a body.
    BodyStart(&'a str),
    /// A top-level section of the body, from its tag to its end tag.
    Section(&'a str),
    /// Content of the body outside its sections (a title, an epigraph).
    Loose(&'a str),
    BodyEnd,
    /// A description out of its place, after a body.
    Description(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Head,
    /// After the head or a body: another body may come, or the pictures.
    Between,
    /// In a body: where the piece being gathered starts.
    Body {
        start: usize,
    },
    /// In a description that follows a body, which starts here.
    Late {
        start: usize,
    },
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Name {
    Description,
    Body,
    Section,
    Binary,
}

/// A tag of interest: where it is in the text, and what it is.
#[derive(Debug, Clone, Copy)]
struct Tag {
    start: usize,
    /// Just past its `>`.
    end: usize,
    name: Name,
    /// Where its name is, prefix and all.
    full: (usize, usize),
    closing: bool,
    self_closing: bool,
}

/// A tag longer than this has lost its closing quote: its first `>`
/// ends it.
const LONGEST_TAG: usize = 4096;
/// A declaration (`<!DOCTYPE ...>`) that has not ended by this many
/// bytes is not one.
const LONGEST_DECLARATION: usize = 64 * 1024;

#[derive(Debug)]
pub(crate) struct Scanner {
    text: String,
    /// The text before this has been handed out and can go.
    consumed: usize,
    /// The text before this has been looked at.
    at: usize,
    /// While the end of what begins at `at` (a comment, a tag) is waited
    /// for: the text before this does not hold it.
    searched: usize,
    state: State,
    bodies: usize,
    skipped_binaries: bool,
    /// In the head: inside the description, where a `<body>` is not the
    /// book's.
    in_description: bool,
    /// The name of the tag that opened the body in hand.
    body_name: String,
    /// The sections open in the body in hand, outermost first, by the
    /// names of their tags - and any `<body>` inside them, which is
    /// content there.
    open: Vec<Box<str>>,
    /// When the pictures were reached: how much text, from the tag of
    /// the first on, was in hand.
    pictures_tail: Option<usize>,
}

impl Default for Scanner {
    fn default() -> Self {
        Self {
            text: String::new(),
            consumed: 0,
            at: 0,
            searched: 0,
            state: State::Head,
            bodies: 0,
            skipped_binaries: false,
            in_description: false,
            body_name: String::new(),
            open: Vec::new(),
            pictures_tail: None,
        }
    }
}

impl Scanner {
    /// The text still to be cut: append what arrives next to it.
    pub fn text(&mut self) -> &mut String {
        // What was handed out goes now, when no piece borrows it.
        if self.consumed > 0 {
            self.text.drain(..self.consumed);
            self.at -= self.consumed;
            self.searched = self.searched.saturating_sub(self.consumed);
            if let State::Body { start } | State::Late { start } = &mut self.state {
                *start -= self.consumed;
            }
            self.consumed = 0;
        }
        &mut self.text
    }

    /// Whether nothing more will come out: the pictures were reached,
    /// or the text ended.
    pub fn is_done(&self) -> bool {
        self.state == State::Done
    }

    /// Whether pictures were passed over before the first body (out of
    /// their usual place: they are then looked for from the start).
    pub fn skipped_binaries(&self) -> bool {
        self.skipped_binaries
    }

    /// If the pictures after the text were reached: how many bytes of
    /// the text given so far lie at and after the tag of the first.
    /// `None`: the text ended, or never led to them.
    pub fn pictures_tail(&self) -> Option<usize> {
        self.pictures_tail
    }

    /// The next whole piece. `None`: more text is needed first - or,
    /// with `end` (no more text will come), that was all.
    pub fn next(&mut self, end: bool) -> Option<Piece<'_>> {
        loop {
            if self.state == State::Done {
                return None;
            }
            let Some(tag) = self.find_tag() else {
                if !end {
                    return None;
                }
                return self.close();
            };
            let opens = |name: Name| tag.name == name && !tag.closing;
            match self.state {
                State::Head if tag.name == Name::Description => {
                    if !tag.self_closing {
                        self.in_description = !tag.closing;
                    }
                    self.at = tag.end;
                }
                State::Head if opens(Name::Body) && !self.in_description => {
                    let head = self.consumed..tag.start;
                    self.consumed = tag.start;
                    self.at = tag.start;
                    self.state = State::Between;
                    return Some(Piece::Head(&self.text[head]));
                }
                State::Between if opens(Name::Body) && !tag.self_closing => {
                    self.bodies += 1;
                    self.body_name.clear();
                    self.body_name.push_str(&self.text[tag.full.0..tag.full.1]);
                    self.open.clear();
                    self.state = State::Body { start: tag.end };
                    self.consumed = tag.end;
                    self.at = tag.end;
                    return Some(Piece::BodyStart(&self.text[tag.start..tag.end]));
                }
                State::Head | State::Between if opens(Name::Binary) => {
                    if self.bodies > 0 {
                        self.pictures_tail = Some(self.text.len() - tag.start);
                        self.state = State::Done;
                        return None;
                    }
                    self.skipped_binaries = true;
                    self.at = tag.end;
                }
                State::Between if opens(Name::Description) && !tag.self_closing => {
                    self.state = State::Late { start: tag.start };
                    self.at = tag.end;
                }
                State::Late { start } => {
                    // It ends at its end tag, or, where that is missing,
                    // at what cannot be part of it.
                    let end = match tag.name {
                        Name::Description if tag.closing => tag.end,
                        Name::Body | Name::Binary if !tag.closing => tag.start,
                        _ => {
                            self.at = tag.end;
                            continue;
                        }
                    };
                    self.consumed = end;
                    self.at = end;
                    self.state = State::Between;
                    return Some(Piece::Description(&self.text[start..end]));
                }
                State::Body { start } => {
                    let nested = !self.open.is_empty();
                    match (tag.name, tag.closing) {
                        (Name::Section, false) if !tag.self_closing => {
                            if !nested {
                                // What lay before the section goes out first.
                                if has_content(&self.text[start..tag.start]) {
                                    return Some(self.cut(start, tag.start, false));
                                }
                                self.state = State::Body { start: tag.start };
                            }
                            self.open.push(self.text[tag.full.0..tag.full.1].into());
                            self.at = tag.end;
                        }
                        // Inside a section a body is content, like any element.
                        (Name::Body, false) if nested => {
                            if !tag.self_closing {
                                self.open.push(self.text[tag.full.0..tag.full.1].into());
                            }
                            self.at = tag.end;
                        }
                        (Name::Section | Name::Body, true) => {
                            let name = &self.text[tag.full.0..tag.full.1];
                            if let Some(depth) = self.open.iter().rposition(|open| &**open == name) {
                                // It closes that element and all left open in it.
                                self.open.truncate(depth);
                                self.at = tag.end;
                                if depth == 0 {
                                    return Some(self.cut(start, tag.end, true));
                                }
                            } else if tag.name == Name::Body && name == self.body_name {
                                return Some(self.end_body(start, tag.start, tag.end));
                            } else {
                                // An end tag of nothing that is open.
                                self.at = tag.end;
                            }
                        }
                        // The body ends, its end tag missing, at whatever
                        // follows a body.
                        (Name::Body | Name::Binary, false) => {
                            return Some(self.end_body(start, tag.start, tag.start));
                        }
                        _ => self.at = tag.end,
                    }
                }
                _ => self.at = tag.end,
            }
        }
    }

    /// Hand out the text `start..end` of a body as a piece, and go on
    /// from `end`.
    fn cut(&mut self, start: usize, end: usize, section: bool) -> Piece<'_> {
        self.state = State::Body { start: end };
        self.consumed = end;
        self.at = end;
        let piece = &self.text[start..end];
        if section {
            Piece::Section(piece)
        } else {
            Piece::Loose(piece)
        }
    }

    /// The body in hand ends at `end`: hand out what is left of it
    /// first (the body then ends on the next call), and go on from
    /// `after`.
    fn end_body(&mut self, start: usize, end: usize, after: usize) -> Piece<'_> {
        if has_content(&self.text[start..end]) {
            let section = !self.open.is_empty();
            self.open.clear();
            return self.cut(start, end, section);
        }
        self.open.clear();
        self.consumed = after;
        self.at = after;
        self.state = State::Between;
        Piece::BodyEnd
    }

    /// The text has ended: hand out what is left, as far as it goes.
    fn close(&mut self) -> Option<Piece<'_>> {
        let len = self.text.len();
        match self.state {
            State::Head => {
                let head = self.consumed..len;
                self.consumed = len;
                self.at = len;
                self.state = State::Done;
                Some(Piece::Head(&self.text[head]))
            }
            State::Body { start } => Some(self.end_body(start, len, len)),
            State::Late { start } => {
                self.consumed = len;
                self.at = len;
                self.state = State::Done;
                Some(Piece::Description(&self.text[start..len]))
            }
            State::Between | State::Done => {
                self.state = State::Done;
                None
            }
        }
    }

    /// The next tag of interest at or after `self.at`, whole. `None`:
    /// there is none in the text so far; `self.at` is then where to
    /// look again when more has come.
    fn find_tag(&mut self) -> Option<Tag> {
        loop {
            let Some(start) = self.text[self.at..].find('<').map(|offset| self.at + offset) else {
                self.at = self.text.len();
                self.searched = 0;
                return None;
            };
            let rest = &self.text[start..];
            // Comments, literal text and processing instructions may hold
            // what looks like tags. Each ends at its mark, looked for from
            // where the parser looks for it.
            let passed = [("<!--", "-->", 0), ("<![CDATA[", "]]>", 9), ("<?", "?>", 0)];
            if passed.iter().any(|(open, ..)| open.len() > rest.len() && open.starts_with(rest))
                || rest == "<?"
            {
                // Not enough of it yet to tell what it is.
                return self.wait(start);
            }
            // (A processing instruction has a name; `<?` alone is text.)
            let begins =
                |open: &str| rest.starts_with(open) && (open != "<?" || rest[2..].starts_with(name_start));
            if let Some(&(_, close, skip)) = passed.iter().find(|(open, ..)| begins(open)) {
                let from = floor_char_boundary(
                    &self.text,
                    (start + skip).max(self.searched.saturating_sub(close.len() - 1)),
                );
                match self.text[from..].find(close) {
                    Some(found) => self.pass(from + found + close.len()),
                    None => return self.wait(start),
                }
                continue;
            }
            if rest.starts_with("<!") {
                match declaration_length(rest) {
                    Some(length) => self.pass(start + length),
                    None if rest.len() > LONGEST_DECLARATION => self.pass(start + 2),
                    None => return self.wait(start),
                }
                continue;
            }
            let closing = rest[1..].starts_with('/');
            if !closing && !rest[1..].starts_with(name_start) {
                // A lone `<` is text.
                self.pass(start + 1);
                continue;
            }
            let name_start = if closing { 2 } else { 1 };
            let found = if closing {
                // An end tag is all name, up to its `>`.
                let from = floor_char_boundary(rest, name_start.max(self.searched.saturating_sub(start)));
                rest[from..].find('>').map(|at| from + at - name_start)
            } else {
                rest[name_start..].find(|ch: char| ch.is_whitespace() || ch == '>' || ch == '/')
            };
            let Some(name_len) = found else {
                if rest.len() > LONGEST_TAG {
                    // No name is that long: text.
                    self.pass(start + name_start);
                    continue;
                }
                return self.wait(start);
            };
            let raw = &rest[name_start..name_start + name_len];
            let full = if closing { raw.trim() } else { raw };
            let offset = start + name_start + (raw.len() - raw.trim_start().len()) * usize::from(closing);
            // A prefix (`fb:section`) is not part of the name.
            let name = match full.rsplit(':').next() {
                Some("description") => Name::Description,
                Some("body") => Name::Body,
                Some("section") => Name::Section,
                Some("binary") => Name::Binary,
                _ => {
                    self.pass(start + name_start + name_len);
                    continue;
                }
            };
            let full = (offset, offset + full.len());
            let length = if closing {
                Some(name_start + name_len + 1)
            } else {
                tag_length(rest, self.searched.saturating_sub(start))
            };
            let Some(length) = length else {
                return self.wait(start);
            };
            self.searched = 0;
            let self_closing = !closing && rest[..length - 1].ends_with('/');
            return Some(Tag { start, end: start + length, name, full, closing, self_closing });
        }
    }

    /// What begins at `start` has not ended in the text so far: look
    /// again from there when more has come, but not through the same
    /// text twice.
    fn wait(&mut self, start: usize) -> Option<Tag> {
        self.at = start;
        self.searched = self.text.len();
        None
    }

    /// What was looked at is of no interest: go on from `after`.
    fn pass(&mut self, after: usize) {
        self.at = after;
        self.searched = 0;
    }
}

/// Whether a name can begin with this character (as the parser has it).
fn name_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}

/// The nearest place at or before `at` that does not cut a character.
fn floor_char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The length of the tag `text` begins with, its `>` included: the
/// first `>` outside quotes. `None` if it has not ended yet; the first
/// `searched` bytes are then known to hold no `>` that would end it.
fn tag_length(text: &str, searched: usize) -> Option<usize> {
    let mut quote = None;
    for (at, ch) in text.char_indices() {
        if at > LONGEST_TAG {
            // A quote that never closes: the first `>` will do.
            if let Some(found) = text[..at].find('>') {
                return Some(found + 1);
            }
            let from = floor_char_boundary(text, at.max(searched));
            return text[from..].find('>').map(|found| from + found + 1);
        }
        match (quote, ch) {
            (None, '>') => return Some(at + 1),
            (None, '"' | '\'') => quote = Some(ch),
            (Some(open), _) if open == ch => quote = None,
            _ => {}
        }
    }
    None
}

/// The length of the declaration (`<!DOCTYPE ...>`) `text` begins with:
/// to its `>`, past any part in brackets. `None` if it has not ended
/// within the length a declaration may have.
fn declaration_length(text: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (at, byte) in text.bytes().enumerate().take(LONGEST_DECLARATION) {
        match byte {
            b'[' => depth += 1,
            b']' => depth -= 1,
            b'>' if depth <= 0 => return Some(at + 1),
            _ => {}
        }
    }
    None
}

fn has_content(text: &str) -> bool {
    text.chars().any(|ch| !ch.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut `text`, fed in portions of `size` bytes, and show the pieces.
    fn pieces(text: &str, size: usize) -> Vec<String> {
        let mut scanner = Scanner::default();
        let mut out = Vec::new();
        let mut rest = text;
        loop {
            let end = rest.is_empty();
            let mut cut = size.min(rest.len());
            while !rest.is_char_boundary(cut) {
                cut += 1;
            }
            scanner.text().push_str(&rest[..cut]);
            rest = &rest[cut..];
            while let Some(piece) = scanner.next(end) {
                out.push(match piece {
                    Piece::Head(text) => format!("head {text}"),
                    Piece::BodyStart(text) => format!("body {text}"),
                    Piece::Section(text) => format!("section {text}"),
                    Piece::Loose(text) => format!("loose {text}"),
                    Piece::BodyEnd => "end".to_owned(),
                    Piece::Description(text) => format!("description {text}"),
                });
            }
            if end || scanner.is_done() {
                return out;
            }
        }
    }

    const BOOK: &str = "<?xml?><FictionBook><description><a>d</a></description>\
        <body><title><p>T</p></title> <section id=\"a>b\"><p>1</p><section><p>1.1</p></section></section>\
        <section><p>2 <!-- </section> --></p></section><epigraph/></body>\
        <body name='notes'><section><p>n</p></section></body>\
        <binary id='x'>AAAA</binary><body><section>never read</section></body></FictionBook>";

    #[test]
    fn a_book_is_cut_into_its_pieces_however_it_arrives() {
        let expected = [
            "head <?xml?><FictionBook><description><a>d</a></description>",
            "body <body>",
            "loose <title><p>T</p></title> ",
            "section <section id=\"a>b\"><p>1</p><section><p>1.1</p></section></section>",
            "section <section><p>2 <!-- </section> --></p></section>",
            "loose <epigraph/>",
            "end",
            "body <body name='notes'>",
            "section <section><p>n</p></section>",
            "end",
        ];
        for size in [1, 2, 3, 7, 16, 61, 10_000] {
            assert_eq!(pieces(BOOK, size), expected, "in portions of {size}");
        }
    }

    #[test]
    fn only_what_the_parser_takes_for_a_tag_is_one() {
        let book = "<?xml?><!DOCTYPE F [<!ENTITY e '<body>'>]><F><description><?pi <body> ?>\
            <annotation><body><p>blurb</p></body></annotation></description><<body>< body>\
            <section><p>a <?\u{bb} <? </fb:section>b</p><body><section><p>in</p></body><p>c</p></section>\
            <section><p>2</p></ section ></body ><description><d/></description><binary id='x'>";
        let expected = [
            "head <?xml?><!DOCTYPE F [<!ENTITY e '<body>'>]><F><description><?pi <body> ?>\
             <annotation><body><p>blurb</p></body></annotation></description><",
            "body <body>",
            "loose < body>",
            "section <section><p>a <?\u{bb} <? </fb:section>b</p><body><section><p>in</p></body><p>c</p></section>",
            "section <section><p>2</p></ section >",
            "end",
            "description <description><d/></description>",
        ];
        for size in [1, 2, 3, 7, 16, 61, 10_000] {
            assert_eq!(pieces(book, size), expected, "in portions of {size}");
        }
        // A description that is not closed ends where the pictures begin.
        assert_eq!(
            pieces("<F><body><section>s</section></body><description><a>b</a><binary id='x'>", 5),
            [
                "head <F>",
                "body <body>",
                "section <section>s</section>",
                "end",
                "description <description><a>b</a>"
            ]
        );
    }

    #[test]
    fn what_is_waited_for_is_not_looked_for_twice_in_the_same_text() {
        // Long things that end at last, and one that never does, given
        // in small portions: each is passed over once it is whole.
        let long = "x".repeat(300_000);
        let book = format!(
            "<F><body><section><!-- {long} --><p>1</p><![CDATA[{long}]]><?pi {long}?></section>\
             <section id=\"{long}><p>2</p></section><section><p>3</p><!-- {long}"
        );
        let found = pieces(&book, 1000);
        assert_eq!(found.len(), 6, "head, body, three sections, end");
        assert!(found[2].ends_with("?></section>") && found[3].ends_with("<p>2</p></section>"));
        assert!(found[4].starts_with("section <section><p>3</p><!-- xxx"));
        let mut scanner = Scanner::default();
        scanner.text().push_str("<F><body><section><!-- ");
        while scanner.next(false).is_some() {}
        scanner.text().push_str(&long);
        assert!(scanner.next(false).is_none());
        assert_eq!(scanner.searched, scanner.text.len(), "the comment's end is looked for in new text only");
    }

    #[test]
    fn what_is_handed_out_is_let_go() {
        let mut scanner = Scanner::default();
        scanner.text().push_str("<FictionBook><body><section>one</section><section>two");
        assert_eq!(scanner.next(false), Some(Piece::Head("<FictionBook>")));
        assert_eq!(scanner.next(false), Some(Piece::BodyStart("<body>")));
        assert_eq!(scanner.next(false), Some(Piece::Section("<section>one</section>")));
        assert_eq!(scanner.next(false), None, "the second section is not whole yet");
        // Only the unfinished piece is kept.
        assert_eq!(scanner.text(), "<section>two");
        scanner.text().push_str("</section></body><binary id='i'>");
        assert_eq!(scanner.next(false), Some(Piece::Section("<section>two</section>")));
        assert_eq!(scanner.next(false), Some(Piece::BodyEnd));
        assert_eq!(scanner.next(false), None);
        assert!(scanner.is_done() && !scanner.skipped_binaries());
        assert_eq!(scanner.pictures_tail(), Some("<binary id='i'>".len()));
    }

    #[test]
    fn damaged_and_unusual_files_are_cut_as_far_as_they_go() {
        // Cut off in the middle of a section: what there is of it.
        assert_eq!(
            pieces("<FictionBook><body><section><p>one</p><section><p>two", 5),
            ["head <FictionBook>", "body <body>", "section <section><p>one</p><section><p>two", "end"]
        );
        // A body that is not closed ends where the next thing begins.
        assert_eq!(
            pieces("<F><body><p>a</p><body><section/>b</body><binary>", 4),
            ["head <F>", "body <body>", "loose <p>a</p>", "end", "body <body>", "loose <section/>b", "end"]
        );
        // No body at all: everything is the head.
        assert_eq!(pieces("<html>no</html>", 4), ["head <html>no</html>"]);
        // Pictures before the body are passed over, and that is noted.
        let mut scanner = Scanner::default();
        scanner.text().push_str("<F><binary id='c'>AA</binary><fb:body><fb:section>s</fb:section></fb:body>");
        let mut count = 0;
        while scanner.next(true).is_some() {
            count += 1;
        }
        assert_eq!(count, 4, "head, body, section, end");
        assert!(scanner.skipped_binaries());
        // A quote that never closes does not swallow the file.
        let long =
            format!("<F><body><section id=\"x><p>{}</p></section></body>", "y".repeat(LONGEST_TAG * 2));
        assert_eq!(pieces(&long, 1000).len(), 4);
    }
}
