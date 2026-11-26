//! Resolving the relative references found inside EPUB files.

/// A reference split into a container path and an optional `#fragment`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Reference {
    pub path: String,
    pub fragment: Option<String>,
}

/// True for references that leave the book (`https:`, `mailto:`, `data:`).
pub(crate) fn is_external(href: &str) -> bool {
    let Some((scheme, _)) = href.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// Resolve `href` relative to the file `base` (itself a container path).
pub(crate) fn resolve(base: &str, href: &str) -> Reference {
    let (raw_path, fragment) = match href.split_once('#') {
        Some((p, f)) => (p, Some(percent_decode(f)).filter(|f| !f.is_empty())),
        None => (href, None),
    };
    // Query strings have no meaning inside a container.
    let raw_path = raw_path.split('?').next().unwrap_or("");
    if raw_path.is_empty() {
        return Reference { path: base.to_owned(), fragment };
    }
    let decoded = percent_decode(raw_path);
    let mut parts: Vec<&str> = if decoded.starts_with('/') {
        Vec::new()
    } else {
        let mut dir: Vec<&str> = base.split('/').collect();
        dir.pop();
        dir
    };
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    Reference { path: parts.join("/"), fragment }
}

fn percent_decode(input: &str) -> String {
    if !input.contains('%') {
        return input.to_owned();
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| input.get(i + 1..i + 3)).flatten();
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Collapse runs of whitespace and trim; used for titles and labels.
pub(crate) fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(path: &str, fragment: Option<&str>) -> Reference {
        Reference { path: path.into(), fragment: fragment.map(Into::into) }
    }

    #[test]
    fn resolves_relative_references() {
        assert_eq!(resolve("OEBPS/text/ch1.xhtml", "ch2.xhtml#n1"), r("OEBPS/text/ch2.xhtml", Some("n1")));
        assert_eq!(resolve("OEBPS/text/ch1.xhtml", "../img/a%20b.png"), r("OEBPS/img/a b.png", None));
        assert_eq!(resolve("OEBPS/text/ch1.xhtml", "#top"), r("OEBPS/text/ch1.xhtml", Some("top")));
        assert_eq!(resolve("content.opf", "./x/../y.html"), r("y.html", None));
        assert_eq!(resolve("a/b.opf", "../../../c.html"), r("c.html", None));
        assert_eq!(resolve("a/b.opf", "/root.html#"), r("root.html", None));
        assert_eq!(resolve("a/b.opf", "%D0%B0.html"), r("a/а.html", None));
    }

    #[test]
    fn detects_external_references() {
        assert!(is_external("https://example.org/x"));
        assert!(is_external("mailto:a@b.c"));
        assert!(is_external("data:image/png;base64,AAAA"));
        assert!(!is_external("chapter.xhtml#a:b"));
        assert!(!is_external("../x.html"));
        assert!(!is_external("#note"));
    }
}
