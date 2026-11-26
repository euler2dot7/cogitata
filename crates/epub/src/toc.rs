//! Table of contents: EPUB 3 navigation documents and EPUB 2 NCX files.

use cogitata_markup::{parse_bytes, NodeRef, Syntax};
use cogitata_model::{Target, TocEntry};

use crate::path::squeeze;

/// Turns an `href` found in a table of contents into a book target.
/// Returns `None` for references that do not point into the reading order.
pub(crate) type ResolveTarget<'a> = &'a dyn Fn(&str) -> Option<Target>;

/// Parse an EPUB 3 navigation document (`<nav epub:type="toc">`).
pub(crate) fn parse_nav(bytes: &[u8], resolve: ResolveTarget<'_>) -> Vec<TocEntry> {
    let doc = parse_bytes(bytes, Syntax::Html);
    let navs: Vec<NodeRef<'_>> = doc.root().descendants().filter(|n| n.local_name() == "nav").collect();
    let toc = navs
        .iter()
        .find(|n| n.attr("type").is_some_and(|t| t.split_whitespace().any(|t| t == "toc")))
        .or(navs.first());
    toc.and_then(|nav| nav.find("ol")).map(|ol| nav_list(ol, resolve)).unwrap_or_default()
}

fn nav_list(list: NodeRef<'_>, resolve: ResolveTarget<'_>) -> Vec<TocEntry> {
    let mut entries = Vec::new();
    for item in list.elements().filter(|e| e.local_name() == "li") {
        let children = item.child("ol").map(|ol| nav_list(ol, resolve)).unwrap_or_default();
        let label = item.elements().find(|e| matches!(e.local_name(), "a" | "span"));
        let title = label.map(|l| squeeze(&l.text())).unwrap_or_default();
        let target = label.and_then(|l| l.attr("href")).and_then(resolve);
        push_entry(&mut entries, title, target, children);
    }
    entries
}

/// Parse an EPUB 2 NCX document (`<navMap>` of nested `<navPoint>`s).
pub(crate) fn parse_ncx(bytes: &[u8], resolve: ResolveTarget<'_>) -> Vec<TocEntry> {
    let doc = parse_bytes(bytes, Syntax::Xml);
    doc.root().find("navMap").map(|map| nav_points(map, resolve)).unwrap_or_default()
}

fn nav_points(parent: NodeRef<'_>, resolve: ResolveTarget<'_>) -> Vec<TocEntry> {
    let mut entries = Vec::new();
    for point in parent.elements().filter(|e| e.local_name() == "navPoint") {
        let title = point.child("navLabel").map(|l| squeeze(&l.text())).unwrap_or_default();
        let target = point.child("content").and_then(|c| c.attr("src")).and_then(resolve);
        push_entry(&mut entries, title, target, nav_points(point, resolve));
    }
    entries
}

/// Add an entry, repairing the two defects common in real books: headings
/// without a link (borrow the first child's target) and links that point
/// nowhere (keep the children, drop the entry).
fn push_entry(entries: &mut Vec<TocEntry>, title: String, target: Option<Target>, children: Vec<TocEntry>) {
    let target = target.or_else(|| children.first().map(|c| c.target.clone()));
    match target {
        Some(target) if !title.is_empty() => entries.push(TocEntry { title, target, children }),
        _ => entries.extend(children),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(href: &str) -> Option<Target> {
        let (file, anchor) = href.split_once('#').map_or((href, None), |(f, a)| (f, Some(a.to_owned())));
        let chapter = file.strip_prefix("ch")?.strip_suffix(".xhtml")?.parse().ok()?;
        Some(Target { chapter, anchor })
    }

    fn outline(entries: &[TocEntry]) -> Vec<String> {
        let mut out = Vec::new();
        TocEntry::walk(entries, &mut |depth, e| {
            out.push(format!(
                "{}{}@{}{}",
                "-".repeat(depth),
                e.title,
                e.target.chapter,
                e.target.anchor.as_deref().unwrap_or("")
            ));
        });
        out
    }

    #[test]
    fn nav_document() {
        let nav = r#"<html><body>
          <nav epub:type="landmarks"><ol><li><a href="ch9.xhtml">Cover</a></li></ol></nav>
          <nav epub:type="toc"><h1>Contents</h1><ol>
            <li><a href="ch0.xhtml">One</a></li>
            <li><span>Part  Two</span><ol>
                <li><a href="ch1.xhtml#a"> Two <i>A</i> </a></li>
                <li><a href="elsewhere.html">Broken</a></li>
            </ol></li>
          </ol></nav></body></html>"#;
        assert_eq!(outline(&parse_nav(nav.as_bytes(), &resolve)), ["One@0", "Part Two@1a", "-Two A@1a"]);
    }

    #[test]
    fn ncx_document() {
        let ncx = r#"<ncx><navMap>
          <navPoint id="1"><navLabel><text>One</text></navLabel><content src="ch0.xhtml"/>
            <navPoint id="2"><navLabel><text>Inner</text></navLabel><content src="ch0.xhtml#x"/></navPoint>
          </navPoint>
          <navPoint id="3"><navLabel><text>Two</text></navLabel><content src="ch1.xhtml"/></navPoint>
        </navMap></ncx>"#;
        assert_eq!(outline(&parse_ncx(ncx.as_bytes(), &resolve)), ["One@0", "-Inner@0x", "Two@1"]);
    }
}
