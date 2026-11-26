//! A CSS subset: enough to honour the typography of real e-books.
//!
//! Supported: type, class, id and universal selectors, descendant (` `) and
//! child (`>`) combinators, selector lists, `!important`, and the cascade
//! (specificity, then source order). Rules using anything else (attribute
//! selectors, pseudo-classes, sibling combinators) are skipped, as are all
//! at-rules.
//!
//! The crate does not know what a DOM is. To match selectors it only asks
//! for the small [`Element`] trait, so it can be reused with any tree.
//!
//! Declarations are kept as `(property, value)` strings. Interpreting the
//! values is the caller's business; [`values`] has parsers for the common
//! value types.

mod parser;
mod selector;
pub mod values;

pub use parser::parse_declarations;
pub use selector::{Element, Specificity};

use selector::Selector;

/// One `property: value` pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// Lower-cased property name.
    pub name: Box<str>,
    pub value: Box<str>,
    pub important: bool,
}

#[derive(Debug)]
struct Rule {
    selectors: Vec<Selector>,
    declarations: Vec<Declaration>,
}

/// A parsed style sheet.
#[derive(Debug, Default)]
pub struct Stylesheet {
    rules: Vec<Rule>,
}

/// A declaration that applies to an element, with its cascade priority.
#[derive(Debug, Clone, Copy)]
pub struct Matched<'a> {
    pub declaration: &'a Declaration,
    priority: (bool, Specificity, u32),
}

impl Stylesheet {
    /// Parse a style sheet. Never fails; unparseable parts are skipped.
    pub fn parse(source: &str) -> Self {
        parser::parse_stylesheet(source)
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Append to `out` every declaration that applies to `element`.
    ///
    /// `order_base` offsets source order so that several sheets can be
    /// cascaded together: pass a larger base for sheets that come later.
    pub fn collect<'a, E: Element>(&'a self, element: &E, order_base: u32, out: &mut Vec<Matched<'a>>) {
        for (index, rule) in self.rules.iter().enumerate() {
            // Several selectors of one rule may match; the most specific wins.
            let best = rule.selectors.iter().filter(|s| s.matches(element)).map(Selector::specificity).max();
            if let Some(specificity) = best {
                let order = order_base + index as u32;
                out.extend(rule.declarations.iter().map(|declaration| Matched {
                    declaration,
                    priority: (declaration.important, specificity, order),
                }));
            }
        }
    }
}

/// Sort matched declarations into cascade order: apply them front to back
/// and the last write to each property wins.
pub fn cascade(matched: &mut [Matched<'_>]) {
    matched.sort_by_key(|m| m.priority);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny element chain for tests: `(tag, id, classes)` from root to leaf.
    #[derive(Clone, Copy)]
    struct Chain<'a>(&'a [(&'a str, &'a str, &'a [&'a str])]);

    impl Element for Chain<'_> {
        fn tag(&self) -> &str {
            self.0.last().unwrap().0
        }
        fn id(&self) -> Option<&str> {
            Some(self.0.last().unwrap().1).filter(|s| !s.is_empty())
        }
        fn has_class(&self, class: &str) -> bool {
            self.0.last().unwrap().2.contains(&class)
        }
        fn parent(&self) -> Option<Self> {
            (self.0.len() > 1).then(|| Chain(&self.0[..self.0.len() - 1]))
        }
    }

    fn resolve(css: &str, chain: Chain<'_>, property: &str) -> Option<String> {
        let sheet = Stylesheet::parse(css);
        let mut matched = Vec::new();
        sheet.collect(&chain, 0, &mut matched);
        cascade(&mut matched);
        matched
            .iter()
            .rev()
            .find(|m| &*m.declaration.name == property)
            .map(|m| m.declaration.value.to_string())
    }

    const P_IN_DIV: Chain<'static> =
        Chain(&[("body", "", &[]), ("div", "main", &["box"]), ("p", "", &["note", "big"])]);

    #[test]
    fn specificity_beats_order() {
        let css = "p.note { color: red } p { color: blue } * { color: green }";
        assert_eq!(resolve(css, P_IN_DIV, "color").as_deref(), Some("red"));
    }

    #[test]
    fn later_rule_wins_on_equal_specificity() {
        assert_eq!(
            resolve("p { margin: 1em } p { margin: 2em }", P_IN_DIV, "margin").as_deref(),
            Some("2em")
        );
    }

    #[test]
    fn important_beats_specificity() {
        let css = "p { color: blue !important } #main p.note { color: red }";
        assert_eq!(resolve(css, P_IN_DIV, "color").as_deref(), Some("blue"));
    }

    #[test]
    fn combinators() {
        assert_eq!(resolve("div > p { a: 1 }", P_IN_DIV, "a").as_deref(), Some("1"));
        assert_eq!(resolve("body p { a: 1 }", P_IN_DIV, "a").as_deref(), Some("1"));
        assert_eq!(resolve("body > p { a: 1 }", P_IN_DIV, "a"), None);
        assert_eq!(resolve("#main .big { a: 1 }", P_IN_DIV, "a").as_deref(), Some("1"));
        assert_eq!(resolve("span p { a: 1 }", P_IN_DIV, "a"), None);
    }

    #[test]
    fn selector_lists_comments_and_at_rules() {
        let css = "/* c */ @import 'x.css'; @media print { p { a: 9 } }
                   @font-face { font-family: X; src: url(x.ttf) }
                   h1, p.big , h2 { a : 1 ; b:2 }";
        assert_eq!(resolve(css, P_IN_DIV, "a").as_deref(), Some("1"));
        assert_eq!(resolve(css, P_IN_DIV, "b").as_deref(), Some("2"));
    }

    #[test]
    fn unsupported_selectors_are_skipped() {
        let css = "p:first-child { a: 1 } p[lang] { a: 2 } div + p { a: 3 } p::before { a: 4 }";
        assert_eq!(resolve(css, P_IN_DIV, "a"), None);
    }

    #[test]
    fn inline_declarations() {
        let d = parse_declarations("Text-Align: center; font: 12px 'a;b'; ; broken");
        assert_eq!(d.len(), 2);
        assert_eq!((&*d[0].name, &*d[0].value), ("text-align", "center"));
        assert_eq!(&*d[1].value, "12px 'a;b'");
    }
}
