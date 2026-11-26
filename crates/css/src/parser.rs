use crate::selector::Selector;
use crate::{Declaration, Rule, Stylesheet};

pub(crate) fn parse_stylesheet(source: &str) -> Stylesheet {
    let source = strip_comments(source);
    let mut rules = Vec::new();
    let mut rest = source.as_str();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        if rest.starts_with('@') {
            rest = skip_at_rule(rest);
            continue;
        }
        let Some(open) = rest.find('{') else { break };
        let prelude = &rest[..open];
        let body_start = &rest[open + 1..];
        let close = body_start.find('}').unwrap_or(body_start.len());
        let body = &body_start[..close];
        rest = body_start.get(close + 1..).unwrap_or("");

        let selectors: Vec<Selector> = prelude.split(',').filter_map(Selector::parse).collect();
        let declarations = parse_declarations(body);
        if !selectors.is_empty() && !declarations.is_empty() {
            rules.push(Rule { selectors, declarations });
        }
    }
    Stylesheet { rules }
}

/// Parse the inside of a `{ ... }` block or of a `style="..."` attribute.
pub fn parse_declarations(source: &str) -> Vec<Declaration> {
    split_top_level(source, ';')
        .filter_map(|item| {
            let (name, value) = item.split_once(':')?;
            let name = name.trim();
            let mut value = value.trim();
            let mut important = false;
            if let Some(bang) = value.rfind('!') {
                if value[bang + 1..].trim().eq_ignore_ascii_case("important") {
                    important = true;
                    value = value[..bang].trim_end();
                }
            }
            (!name.is_empty() && !value.is_empty() && !name.contains(char::is_whitespace)).then(|| {
                Declaration { name: name.to_ascii_lowercase().into(), value: value.into(), important }
            })
        })
        .collect()
}

/// Split on `separator`, ignoring separators inside quotes or parentheses.
fn split_top_level(source: &str, separator: char) -> impl Iterator<Item = &str> {
    let mut start = 0;
    let mut quote: Option<char> = None;
    let mut depth = 0u32;
    let mut chars = source.char_indices();
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        for (i, c) in chars.by_ref() {
            match (quote, c) {
                (Some(q), _) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => depth = depth.saturating_sub(1),
                (None, _) if c == separator && depth == 0 => {
                    let item = &source[start..i];
                    start = i + c.len_utf8();
                    return Some(item);
                }
                _ => {}
            }
        }
        done = true;
        Some(&source[start..])
    })
}

/// Skip `@import ...;` or `@media ... { ... { ... } ... }`.
fn skip_at_rule(rest: &str) -> &str {
    let mut depth = 0u32;
    for (i, b) in rest.bytes().enumerate() {
        match b {
            b';' if depth == 0 => return &rest[i + 1..],
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return &rest[i + 1..];
                }
            }
            _ => {}
        }
    }
    ""
}

fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        out.push(' ');
        rest = rest[start + 2..].split_once("*/").map_or("", |(_, after)| after);
    }
    out.push_str(rest);
    // HTML comment markers are legal (and ignored) at the top of a sheet.
    out.replace("<!--", "").replace("-->", "")
}
