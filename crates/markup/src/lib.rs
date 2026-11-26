//! Tolerant XML / XHTML parser.
//!
//! Real-world e-books are rarely well-formed, so this parser never fails: it
//! recovers from stray close tags, unclosed elements, unknown entities and
//! unquoted attributes, and always returns a tree.
//!
//! The tree is an *arena*: all nodes live in one `Vec` and refer to each
//! other by index ([`NodeId`]). That means one allocation for the structure,
//! no reference counting, no lifetimes tangled between nodes, and the whole
//! document is freed in one go.
//!
//! ```
//! use cogitata_markup::{parse, Syntax};
//! let doc = parse("<p class='x'>Hi <b>there</b></p>", Syntax::Html);
//! let p = doc.root().find("p").unwrap();
//! assert_eq!(p.attr("class"), Some("x"));
//! assert_eq!(p.text(), "Hi there");
//! ```

mod entities;
mod parser;
mod tree;

pub use parser::{parse, parse_bytes, Syntax};
pub use tree::{Document, NodeId, NodeRef};
