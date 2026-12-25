//! The package document (`.opf`): metadata, manifest and reading order.

use std::collections::HashMap;

use cogitata_markup::{parse_bytes, Syntax};
use cogitata_model::{BookError, Metadata, Result};

use crate::container::Container;
use crate::path::{resolve, squeeze};

/// Everything the package document tells us, with paths already resolved
/// to container paths.
#[derive(Debug)]
pub(crate) struct Package {
    pub metadata: Metadata,
    /// Content documents in reading order.
    pub spine: Vec<String>,
    /// EPUB 3 navigation document.
    pub nav: Option<String>,
    /// EPUB 2 NCX table of contents.
    pub ncx: Option<String>,
    /// The picture named as the cover; the container may not have it.
    pub cover: Option<String>,
}

/// Find the package document through `META-INF/container.xml` and parse it.
pub(crate) fn load(container: &dyn Container) -> Result<Package> {
    let index = container.read("META-INF/container.xml")?;
    let index = parse_bytes(&index, Syntax::Xml);
    let opf_path = index
        .root()
        .find("rootfile")
        .and_then(|r| r.attr("full-path"))
        .ok_or_else(|| BookError::Format("container.xml names no package document".into()))?
        .to_owned();
    parse(&opf_path, &container.read(&opf_path)?)
}

fn parse(opf_path: &str, bytes: &[u8]) -> Result<Package> {
    let doc = parse_bytes(bytes, Syntax::Xml);
    let package =
        doc.root().find("package").ok_or_else(|| BookError::Format("no <package> element".into()))?;

    let mut metadata = Metadata::default();
    if let Some(meta) = package.child("metadata") {
        for item in meta.elements() {
            let value = squeeze(&item.text());
            if value.is_empty() {
                continue;
            }
            match item.local_name() {
                "title" if metadata.title.is_empty() => metadata.title = value,
                "creator" => metadata.authors.push(value),
                "language" if metadata.language.is_none() => metadata.language = Some(value),
                "identifier" if metadata.identifier.is_none() => metadata.identifier = Some(value),
                _ => {}
            }
        }
    }

    struct Item {
        path: String,
        media_type: String,
    }
    impl Item {
        fn is_image(&self) -> bool {
            self.media_type.starts_with("image/")
        }
    }
    let mut manifest: HashMap<&str, Item> = HashMap::new();
    let mut nav = None;
    let mut cover = None;
    if let Some(list) = package.child("manifest") {
        for item in list.elements().filter(|e| e.local_name() == "item") {
            let (Some(id), Some(href)) = (item.attr("id"), item.attr("href")) else {
                continue;
            };
            let path = resolve(opf_path, href).path;
            let has = |property| {
                item.attr("properties").is_some_and(|p| p.split_whitespace().any(|p| p == property))
            };
            if has("nav") {
                nav = Some(path.clone());
            }
            let media_type = item.attr("media-type").unwrap_or("").trim().to_ascii_lowercase();
            let entry = Item { path, media_type };
            if cover.is_none() && has("cover-image") && entry.is_image() {
                cover = Some(entry.path.clone());
            }
            manifest.insert(id, entry);
        }
    }
    // EPUB 2 names the cover in the metadata, by the id of its item. Some
    // books put the item's path there instead.
    let cover = cover.or_else(|| {
        let metas = package.child("metadata")?;
        let mut named = metas
            .descendants()
            .filter(|e| e.local_name() == "meta" && e.attr("name") == Some("cover"))
            .filter_map(|e| e.attr("content").map(str::trim));
        named.find_map(|name| {
            let by_id = manifest.get(name).filter(|item| item.is_image());
            let item = by_id.or_else(|| {
                let path = resolve(opf_path, name).path;
                manifest.values().find(|item| item.is_image() && item.path == path)
            });
            item.map(|item| item.path.clone())
        })
    });

    let mut spine = Vec::new();
    let mut ncx = None;
    if let Some(list) = package.child("spine") {
        ncx = list.attr("toc").and_then(|id| manifest.get(id)).map(|item| item.path.clone());
        for itemref in list.elements().filter(|e| e.local_name() == "itemref") {
            let Some(item) = itemref.attr("idref").and_then(|id| manifest.get(id)) else {
                continue;
            };
            // Anything else in the spine (rare) is not readable content.
            if item.media_type.is_empty()
                || item.media_type.contains("html")
                || item.media_type.contains("xml")
            {
                spine.push(item.path.clone());
            }
        }
    }
    // Some EPUB 2 books declare the NCX only by media type.
    let ncx = ncx.or_else(|| {
        manifest.values().find(|i| i.media_type == "application/x-dtbncx+xml").map(|i| i.path.clone())
    });

    if spine.is_empty() {
        return Err(BookError::Format("package has an empty spine".into()));
    }
    Ok(Package { metadata, spine, nav, ncx, cover })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<?xml version="1.0"?>
    <package xmlns="http://www.idpf.org/2007/opf" version="3.0">
      <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
        <dc:title> The
            Title </dc:title>
        <dc:creator>First Author</dc:creator><dc:creator>Second Author</dc:creator>
        <dc:language>en</dc:language><dc:identifier>urn:isbn:123</dc:identifier>
        <meta property="dcterms:modified">2020-01-01</meta>
      </metadata>
      <manifest>
        <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
        <item id="c1" href="text/ch%201.xhtml" media-type="application/xhtml+xml"/>
        <item id="c2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
        <item id="css" href="style.css" media-type="text/css"/>
        <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
      </manifest>
      <spine toc="ncx"><itemref idref="c1"/><itemref idref="missing"/><itemref idref="c2" linear="no"/></spine>
    </package>"#;

    #[test]
    fn parses_package_document() {
        let p = parse("OEBPS/content.opf", OPF.as_bytes()).unwrap();
        assert_eq!(p.metadata.title, "The Title");
        assert_eq!(p.metadata.authors, ["First Author", "Second Author"]);
        assert_eq!(p.metadata.language.as_deref(), Some("en"));
        assert_eq!(p.metadata.identifier.as_deref(), Some("urn:isbn:123"));
        assert_eq!(p.spine, ["OEBPS/text/ch 1.xhtml", "OEBPS/text/ch2.xhtml"]);
        assert_eq!(p.nav.as_deref(), Some("OEBPS/nav.xhtml"));
        assert_eq!(p.ncx.as_deref(), Some("OEBPS/toc.ncx"));
    }

    /// The cover of a package with these elements in its metadata and
    /// its manifest.
    fn cover(metadata: &str, manifest: &str) -> Option<String> {
        let opf = format!(
            "<package><metadata>{metadata}</metadata><manifest>{manifest}\
             <item id='c1' href='ch1.xhtml' media-type='application/xhtml+xml'/></manifest>\
             <spine><itemref idref='c1'/></spine></package>"
        );
        parse("OEBPS/content.opf", opf.as_bytes()).unwrap().cover
    }

    #[test]
    fn finds_the_cover_picture() {
        let old = "<item id='old' href='img/old%201.jpg' media-type='image/jpeg'/>";
        let new = "<item id='new' href='img/new.png' media-type='image/png' properties='svg cover-image'/>";
        let by_id = "<meta name='cover' content='old'/>";
        let found = |metadata: &str, manifest: &str| cover(metadata, manifest).unwrap_or_default();
        assert_eq!(found("", &format!("{old}{new}")), "OEBPS/img/new.png");
        assert_eq!(found(by_id, old), "OEBPS/img/old 1.jpg");
        // The path of the item in place of its id.
        assert_eq!(found("<meta name='cover' content='img/old%201.jpg'/>", old), "OEBPS/img/old 1.jpg");
        // Both ways at once: the newer one counts.
        assert_eq!(found(by_id, &format!("{old}{new}")), "OEBPS/img/new.png");
        // In the older form of the metadata, a level deeper.
        assert_eq!(found(&format!("<x-metadata>{by_id}</x-metadata>"), old), "OEBPS/img/old 1.jpg");
    }

    #[test]
    fn only_a_picture_of_the_manifest_is_a_cover() {
        let picture = "<item id='pic' href='pic.jpg' media-type='image/jpeg'/>";
        assert_eq!(cover("", picture), None);
        assert_eq!(cover("<meta name='cover' content='missing'/>", picture), None);
        assert_eq!(cover("<meta name='cover'/><meta name='cover' content=''/>", picture), None);
        // A page, not a picture; a picture named after it is taken.
        let page = "<meta name='cover' content='c1'/>";
        assert_eq!(cover(page, picture), None);
        let both = format!("{page}<meta name='cover' content='pic'/>");
        assert_eq!(cover(&both, picture).as_deref(), Some("OEBPS/pic.jpg"));
        let marked =
            "<item id='p' href='p.xhtml' media-type='application/xhtml+xml' properties='cover-image'/>";
        assert_eq!(cover("", marked), None);
    }

    #[test]
    fn rejects_empty_spine() {
        assert!(parse("a.opf", b"<package><manifest/><spine/></package>").is_err());
        assert!(parse("a.opf", b"not xml at all").is_err());
    }
}
