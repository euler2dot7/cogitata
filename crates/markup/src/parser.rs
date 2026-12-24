use crate::entities::decode;
use crate::tree::{Document, NodeId};

/// Which dialect to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    /// Plain XML: every element is closed explicitly. Use for OPF, NCX and
    /// other package files.
    Xml,
    /// XHTML content: additionally treats `<br>`, `<img>`... as empty
    /// elements and the bodies of `<style>` / `<script>` as raw text.
    Html,
}

/// Elements nest at most this deep in the tree, so that whoever walks it
/// may call itself for each level. Deeper ones are kept, each with its
/// text, but side by side at this depth. (Real books stay far below.)
const MAX_DEPTH: usize = 256;
const VOID_ELEMENTS: &[&str] = &["area", "base", "br", "col", "hr", "img", "input", "link", "meta", "wbr"];
const RAW_TEXT_ELEMENTS: &[&str] = &["script", "style"];

/// Parse bytes, tolerating a UTF-8 byte-order mark and invalid sequences.
pub fn parse_bytes(bytes: &[u8], syntax: Syntax) -> Document {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    parse(&String::from_utf8_lossy(bytes), syntax)
}

/// Parse a document. Never fails; malformed input yields a best-effort tree.
pub fn parse(input: &str, syntax: Syntax) -> Document {
    let mut parser = Parser { input, pos: 0, syntax, doc: Document::new(), open: vec![Document::ROOT] };
    parser.run();
    parser.doc
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
    syntax: Syntax,
    doc: Document,
    /// Stack of currently open elements; never empty (bottom is the root).
    open: Vec<NodeId>,
}

/// Whether a name (of an element, of a processing instruction) can
/// begin with this character.
fn name_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    /// The innermost open element: text belongs to it.
    fn current(&self) -> NodeId {
        *self.open.last().expect("root is never popped")
    }

    /// The element a new one is put into: the innermost open one, unless
    /// that is as deep as elements go.
    fn parent_of_next(&self) -> NodeId {
        // (The root is open too, at depth 0.)
        self.open.get(MAX_DEPTH - 1).copied().unwrap_or_else(|| self.current())
    }

    /// Advance past the next occurrence of `end`, or to the end of input.
    fn skip_past(&mut self, end: &str) {
        self.pos = self.rest().find(end).map_or(self.input.len(), |i| self.pos + i + end.len());
    }

    fn run(&mut self) {
        while self.pos < self.input.len() {
            let rest = self.rest();
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.doc.push_text(self.current(), &decode(&rest[..end]));
                self.pos += end;
            } else if rest.starts_with("<!--") {
                self.skip_past("-->");
            } else if let Some(cdata) = rest.strip_prefix("<![CDATA[") {
                let end = cdata.find("]]>").unwrap_or(cdata.len());
                self.doc.push_text(self.current(), &cdata[..end]);
                self.pos += 9;
                self.skip_past("]]>");
            } else if rest.starts_with("<?") && rest[2..].starts_with(name_start) {
                // (A processing instruction has a name. `<?` before
                // anything else is text - in a book that writes its
                // formulas with a bare `<`, text that must not swallow
                // the rest of the book.)
                self.skip_past("?>");
            } else if rest.starts_with("<!") {
                self.skip_declaration();
            } else if rest.starts_with("</") {
                self.close_tag();
            } else if rest[1..].starts_with(name_start) {
                self.open_tag();
            } else {
                // A lone '<' that does not start a tag is literal text.
                self.doc.push_text(self.current(), "<");
                self.pos += 1;
            }
        }
    }

    /// `<!DOCTYPE ...>`, including an internal subset in brackets.
    fn skip_declaration(&mut self) {
        let mut depth = 0i32;
        for (i, b) in self.rest().bytes().enumerate() {
            match b {
                b'[' => depth += 1,
                b']' => depth -= 1,
                b'>' if depth <= 0 => {
                    self.pos += i + 1;
                    return;
                }
                _ => {}
            }
        }
        self.pos = self.input.len();
    }

    fn close_tag(&mut self) {
        let rest = self.rest();
        let end = rest.find('>').unwrap_or(rest.len());
        let name = rest[2..end].trim();
        // Close the nearest open element of that name, implicitly closing
        // anything left open inside it. A stray close tag is ignored.
        if let Some(depth) = self.open.iter().rposition(|&id| self.doc.name_of(id) == name) {
            if depth > 0 {
                self.open.truncate(depth);
            }
        }
        self.pos = (self.pos + end + 1).min(self.input.len());
    }

    fn open_tag(&mut self) {
        self.pos += 1;
        let name = self.take_while(|c| !c.is_whitespace() && c != '>' && c != '/');
        let mut attrs = Vec::new();
        let mut self_closing = false;
        loop {
            self.skip_whitespace();
            let rest = self.rest();
            if rest.is_empty() {
                break;
            } else if rest.starts_with('>') {
                self.pos += 1;
                break;
            } else if rest.starts_with("/>") {
                self.pos += 2;
                self_closing = true;
                break;
            } else if rest.starts_with('/') {
                self.pos += 1;
                continue;
            }
            let key = self.take_while(|c| !c.is_whitespace() && !matches!(c, '=' | '>' | '/'));
            if key.is_empty() {
                // Unparseable byte; skip it rather than loop forever.
                self.pos += self.rest().chars().next().map_or(1, char::len_utf8);
                continue;
            }
            self.skip_whitespace();
            let value = if self.rest().starts_with('=') {
                self.pos += 1;
                self.skip_whitespace();
                self.attribute_value()
            } else {
                ""
            };
            attrs.push((Box::from(key), Box::from(&*decode(value))));
        }

        let id = self.doc.push_element(self.parent_of_next(), name, attrs);
        if self_closing {
            return;
        }
        if self.syntax == Syntax::Html {
            if VOID_ELEMENTS.contains(&name) {
                return;
            }
            if RAW_TEXT_ELEMENTS.contains(&name) {
                self.raw_text(id, name);
                return;
            }
        }
        self.open.push(id);
    }

    fn attribute_value(&mut self) -> &'a str {
        let rest = self.rest();
        match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let body = &rest[1..];
                let end = body.find(quote).unwrap_or(body.len());
                self.pos = (self.pos + end + 2).min(self.input.len());
                &body[..end]
            }
            _ => self.take_while(|c| !c.is_whitespace() && c != '>'),
        }
    }

    /// Consume everything up to the matching close tag as one text node.
    fn raw_text(&mut self, element: NodeId, name: &str) {
        let rest = self.rest();
        let close = format!("</{name}");
        let end = rest.find(&close).unwrap_or(rest.len());
        let body = rest[..end].trim();
        // Stylesheets inside XHTML are often wrapped in CDATA markers.
        let body = body.strip_prefix("<![CDATA[").unwrap_or(body);
        let body = body.strip_suffix("]]>").unwrap_or(body);
        self.doc.push_text(element, body);
        self.pos += end;
        if self.pos < self.input.len() {
            self.skip_past(">");
        }
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c| !keep(c)).unwrap_or(rest.len());
        self.pos += end;
        &rest[..end]
    }

    fn skip_whitespace(&mut self) {
        self.take_while(char::is_whitespace);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_elements_and_attributes() {
        let doc = parse(r#"<a x="1" y='two' z=3 flag><b/>text<c>more</c></a>"#, Syntax::Xml);
        let a = doc.root().child("a").unwrap();
        assert_eq!(a.attr("x"), Some("1"));
        assert_eq!(a.attr("y"), Some("two"));
        assert_eq!(a.attr("z"), Some("3"));
        assert_eq!(a.attr("flag"), Some(""));
        assert_eq!(a.attr("nope"), None);
        let kids: Vec<_> = a.children().map(|n| format!("{n:?}")).collect();
        assert_eq!(kids, ["<b>", "\"text\"", "<c>"]);
        assert_eq!(a.text(), "textmore");
        assert_eq!(a.child("c").unwrap().parent().unwrap().id(), a.id());
    }

    #[test]
    fn a_tree_has_a_greatest_depth_and_loses_nothing_to_it() {
        let deep = 100_000;
        let source = format!("<r>{}<p>in</p>{}<p>after</p></r>", "<div>".repeat(deep), "</div>".repeat(deep));
        let doc = parse(&source, Syntax::Xml);
        let root = doc.root().child("r").unwrap();
        // Text stays in its own element, and every close tag closes its own.
        let paragraphs: Vec<_> =
            root.descendants().filter(|node| node.local_name() == "p").map(|node| node.text()).collect();
        assert_eq!(paragraphs, ["in", "after"]);
        let names: Vec<_> = root.elements().map(|node| node.local_name().to_owned()).collect();
        assert_eq!(names, ["div", "p"]);
        let (mut node, mut depth) = (root, 1);
        while let Some(child) = node.child("div") {
            (node, depth) = (child, depth + 1);
        }
        assert_eq!(depth, MAX_DEPTH);
    }

    #[test]
    fn skips_prolog_comments_and_doctype() {
        let src =
            "\u{feff}<?xml version='1.0'?><!DOCTYPE html [ <!ENTITY x 'y'> ]><!-- c --><r>ok<!-- <x> --></r>";
        let doc = parse_bytes(src.as_bytes(), Syntax::Xml);
        assert_eq!(doc.root().elements().count(), 1);
        assert_eq!(doc.root().child("r").unwrap().text(), "ok");
    }

    #[test]
    fn a_processing_instruction_has_a_name_or_it_is_text() {
        let doc = parse("<r><?pi <x>?><p>a <?\u{bb}, b</p><p>c <? d</p></r>", Syntax::Xml);
        let texts: Vec<String> = doc.root().child("r").unwrap().elements().map(|p| p.text()).collect();
        assert_eq!(texts, ["a <?\u{bb}, b", "c <? d"]);
    }

    #[test]
    fn namespaces_resolve_by_local_name() {
        let doc = parse(r##"<dc:title xml:lang="en">T</dc:title><image xlink:href="#a"/>"##, Syntax::Xml);
        let title = doc.root().child("title").unwrap();
        assert_eq!(title.name(), "dc:title");
        assert_eq!(title.attr("xml:lang"), Some("en"));
        assert_eq!(doc.root().child("image").unwrap().attr("href"), Some("#a"));
    }

    #[test]
    fn html_void_and_raw_text_elements() {
        let doc = parse(
            "<p>a<br>b<img src=x>c</p><style><![CDATA[p > b { x: '<' }]]></style><p>d</p>",
            Syntax::Html,
        );
        let ps: Vec<_> = doc.root().elements().filter(|e| e.name() == "p").collect();
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[0].text(), "abc");
        assert_eq!(doc.root().child("style").unwrap().text(), "p > b { x: '<' }");
    }

    #[test]
    fn xml_meta_keeps_its_text() {
        let doc = parse(r#"<meta property="dcterms:modified">2020</meta>"#, Syntax::Xml);
        assert_eq!(doc.root().child("meta").unwrap().text(), "2020");
    }

    #[test]
    fn recovers_from_malformed_input() {
        let doc = parse("<a><b>one</a></zzz>two<c", Syntax::Xml);
        let a = doc.root().child("a").unwrap();
        assert_eq!(a.text(), "one");
        assert_eq!(doc.root().text(), "onetwo");
        // Must terminate on any garbage.
        parse("<<<>>> < a <b =>&;&#;<!", Syntax::Html);
        parse("<a b='unterminated", Syntax::Html);
    }

    #[test]
    fn descendants_stay_inside_subtree() {
        let doc = parse("<r><a><b/><c/></a><d/></r>", Syntax::Xml);
        let a = doc.root().find("a").unwrap();
        let names: Vec<_> = a.descendants().map(|n| n.name()).collect();
        assert_eq!(names, ["b", "c"]);
        let all: Vec<_> = doc.root().descendants().map(|n| n.name()).collect();
        assert_eq!(all, ["r", "a", "b", "c", "d"]);
    }
}
