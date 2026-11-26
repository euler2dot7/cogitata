//! Computed style of one element: browser-like defaults per tag, then the
//! book's CSS on top.

use cogitata_css::values::{parse_box, parse_length, Length};
use cogitata_css::Declaration;
use cogitata_model::{Align, Baseline, FontFamily};

/// `100%` of the page width, in em, for percentage margins. The real width
/// is unknown here (it depends on the window), so assume a typical column.
const PERCENT_BASE_EM: f32 = 30.0;
const MIN_FONT_SIZE: f32 = 0.5;
const MAX_FONT_SIZE: f32 = 4.0;
/// Books sometimes use huge margins for print layout; cap them.
const MAX_MARGIN_EM: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Display {
    Inline,
    Block,
    ListItem,
    None,
}

/// Sides of a box, in CSS order.
const TOP: usize = 0;
const RIGHT: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;

/// All lengths are in em of the *reader's base font size*.
#[derive(Debug, Clone)]
pub(crate) struct Style {
    // Inherited properties.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub family: FontFamily,
    pub baseline: Baseline,
    pub align: Align,
    pub text_indent: f32,
    pub preformatted: bool,
    // Properties that apply to the element itself only.
    pub display: Display,
    margin: [f32; 4],
    padding: [f32; 4],
    pub break_before: bool,
    pub break_after: bool,
    pub keep_with_next: bool,
}

impl Style {
    /// Style of the document root.
    pub fn root() -> Self {
        Self {
            size: 1.0,
            bold: false,
            italic: false,
            underline: false,
            family: FontFamily::Serif,
            baseline: Baseline::Normal,
            align: Align::Left,
            text_indent: 0.0,
            preformatted: false,
            display: Display::Block,
            margin: [0.0; 4],
            padding: [0.0; 4],
            break_before: false,
            break_after: false,
            keep_with_next: false,
        }
    }

    /// Compute the style of a child element named `tag`.
    ///
    /// `declarations` must already be in cascade order (later wins).
    pub fn derive<'a>(&self, tag: &str, declarations: impl Iterator<Item = &'a Declaration> + Clone) -> Self {
        let mut style = Self {
            display: Display::Inline,
            margin: [0.0; 4],
            padding: [0.0; 4],
            break_before: false,
            break_after: false,
            keep_with_next: false,
            ..self.clone()
        };
        style.apply_tag_defaults(tag, self.size);
        // Font size first: em-based lengths below are relative to it.
        for d in declarations.clone().filter(|d| &*d.name == "font-size") {
            style.apply_font_size(&d.value, self.size);
        }
        for d in declarations.filter(|d| &*d.name != "font-size") {
            style.apply(d);
        }
        if style.display != Display::Inline {
            // Vertical alignment does not carry across block boundaries.
            style.baseline = Baseline::Normal;
        }
        style
    }

    /// Outer spacing on one side: margin plus padding, never negative.
    fn spacing(&self, side: usize) -> f32 {
        (self.margin[side] + self.padding[side]).clamp(0.0, MAX_MARGIN_EM)
    }

    pub fn space_top(&self) -> f32 {
        self.spacing(TOP)
    }
    pub fn space_right(&self) -> f32 {
        self.spacing(RIGHT)
    }
    pub fn space_bottom(&self) -> f32 {
        self.spacing(BOTTOM)
    }
    pub fn space_left(&self) -> f32 {
        self.spacing(LEFT)
    }

    /// Drop the element's own spacing (used for `<body>`: the reader, not
    /// the book, decides the page margins).
    pub fn without_spacing(mut self) -> Self {
        self.margin = [0.0; 4];
        self.padding = [0.0; 4];
        self
    }

    fn block(&mut self, top_bottom_em: f32) {
        self.display = Display::Block;
        self.margin[TOP] = top_bottom_em * self.size;
        self.margin[BOTTOM] = top_bottom_em * self.size;
    }

    fn heading(&mut self, scale: f32, parent_size: f32) {
        self.size = parent_size * scale;
        self.bold = true;
        self.keep_with_next = true;
        self.text_indent = 0.0;
        self.block(0.8);
    }

    fn apply_tag_defaults(&mut self, tag: &str, parent_size: f32) {
        match tag {
            "html" | "body" | "div" | "section" | "article" | "aside" | "nav" | "header" | "footer"
            | "main" | "address" | "dl" | "dt" | "form" | "fieldset" | "table" | "thead" | "tbody"
            | "tfoot" | "tr" | "td" | "caption" | "figcaption" | "details" | "summary" | "hgroup" => {
                self.display = Display::Block
            }
            "th" => {
                self.display = Display::Block;
                self.bold = true;
            }
            "p" => self.block(0.5),
            "h1" => self.heading(1.6, parent_size),
            "h2" => self.heading(1.4, parent_size),
            "h3" => self.heading(1.2, parent_size),
            "h4" => self.heading(1.1, parent_size),
            "h5" => self.heading(1.0, parent_size),
            "h6" => self.heading(0.9, parent_size),
            "blockquote" => {
                self.block(0.8);
                self.margin[LEFT] = 2.0 * self.size;
                self.margin[RIGHT] = 2.0 * self.size;
            }
            "figure" => self.block(1.0),
            "ul" | "ol" => {
                self.block(0.5);
                self.padding[LEFT] = 1.5 * self.size;
            }
            "li" => self.display = Display::ListItem,
            "dd" => {
                self.display = Display::Block;
                self.margin[LEFT] = 2.0 * self.size;
            }
            "pre" => {
                self.block(0.8);
                self.preformatted = true;
                self.family = FontFamily::Mono;
                self.text_indent = 0.0;
                self.align = Align::Left;
            }
            "center" => {
                self.display = Display::Block;
                self.align = Align::Center;
            }
            "hr" => self.display = Display::Block,
            "b" | "strong" => self.bold = true,
            "i" | "em" | "cite" | "dfn" | "var" => self.italic = true,
            "u" | "ins" => self.underline = true,
            "code" | "tt" | "kbd" | "samp" => self.family = FontFamily::Mono,
            "small" => self.size = parent_size * 0.83,
            "big" => self.size = parent_size * 1.2,
            "sup" => {
                self.baseline = Baseline::Superscript;
                self.size = parent_size * 0.75;
            }
            "sub" => {
                self.baseline = Baseline::Subscript;
                self.size = parent_size * 0.75;
            }
            "head" | "script" | "style" | "title" | "meta" | "link" | "template" | "noscript" | "audio"
            | "video" | "iframe" | "object" | "embed" | "math" => self.display = Display::None,
            _ => {}
        }
    }

    fn apply_font_size(&mut self, value: &str, parent_size: f32) {
        let size = match value.trim().to_ascii_lowercase().as_str() {
            "xx-small" => 0.58,
            "x-small" => 0.69,
            "small" => 0.83,
            "medium" => 1.0,
            "large" => 1.2,
            "x-large" => 1.5,
            "xx-large" => 2.0,
            "smaller" => parent_size * 0.83,
            "larger" => parent_size * 1.2,
            other => match parse_length(other) {
                Some(Length::Em(v)) => parent_size * v,
                Some(Length::Percent(v)) => parent_size * v / 100.0,
                Some(px @ Length::Px(_)) => px.to_em(0.0),
                None => return,
            },
        };
        self.size = size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    }

    /// Resolve a length against this element's font size.
    fn length(&self, value: &str) -> Option<f32> {
        parse_length(value).map(|l| match l {
            Length::Em(v) => v * self.size,
            other => other.to_em(PERCENT_BASE_EM),
        })
    }

    fn apply_box(&mut self, value: &str, padding: bool) {
        let Some(sides) = parse_box(value) else {
            return;
        };
        for (side, length) in sides.into_iter().enumerate() {
            let em = match length {
                Some(Length::Em(v)) => v * self.size,
                Some(other) => other.to_em(PERCENT_BASE_EM),
                // `auto` and friends: no spacing.
                None => 0.0,
            };
            if padding {
                self.padding[side] = em;
            } else {
                self.margin[side] = em;
            }
        }
    }

    fn apply(&mut self, declaration: &Declaration) {
        let value = declaration.value.trim().to_ascii_lowercase();
        let value = value.as_str();
        let side = |name: &str| match name.rsplit('-').next() {
            Some("top") => TOP,
            Some("right") => RIGHT,
            Some("bottom") => BOTTOM,
            _ => LEFT,
        };
        match &*declaration.name {
            "font-weight" => match value {
                "bold" | "bolder" => self.bold = true,
                "normal" | "lighter" => self.bold = false,
                number => {
                    if let Ok(weight) = number.parse::<u32>() {
                        self.bold = weight >= 600;
                    }
                }
            },
            "font-style" => match value {
                "italic" | "oblique" => self.italic = true,
                "normal" => self.italic = false,
                _ => {}
            },
            "font-family" => {
                if let Some(family) = classify_family(value) {
                    self.family = family;
                }
            }
            "text-align" => match value {
                "left" | "start" => self.align = Align::Left,
                "right" | "end" => self.align = Align::Right,
                "center" => self.align = Align::Center,
                "justify" => self.align = Align::Justify,
                _ => {}
            },
            "text-indent" => {
                if let Some(em) = self.length(value) {
                    self.text_indent = em.clamp(-MAX_MARGIN_EM, MAX_MARGIN_EM);
                }
            }
            "text-decoration" | "text-decoration-line" => {
                if value.contains("underline") {
                    self.underline = true;
                } else if value.contains("none") {
                    self.underline = false;
                }
            }
            "vertical-align" => match value {
                "super" => self.baseline = Baseline::Superscript,
                "sub" => self.baseline = Baseline::Subscript,
                "baseline" => self.baseline = Baseline::Normal,
                _ => {}
            },
            "white-space" => self.preformatted = value.starts_with("pre"),
            "display" => {
                self.display = match value {
                    "none" => Display::None,
                    "inline" | "inline-block" | "inline-flex" | "contents" => Display::Inline,
                    "list-item" => Display::ListItem,
                    _ => Display::Block,
                }
            }
            "margin" => self.apply_box(value, false),
            "padding" => self.apply_box(value, true),
            name @ ("margin-top" | "margin-right" | "margin-bottom" | "margin-left") => {
                self.margin[side(name)] = self.length(value).unwrap_or(0.0);
            }
            name @ ("padding-top" | "padding-right" | "padding-bottom" | "padding-left") => {
                self.padding[side(name)] = self.length(value).unwrap_or(0.0);
            }
            "page-break-before" | "break-before" => {
                self.break_before = matches!(value, "always" | "page" | "left" | "right" | "recto" | "verso");
            }
            "page-break-after" | "break-after" => {
                self.break_after = matches!(value, "always" | "page" | "left" | "right" | "recto" | "verso");
                if value == "avoid" {
                    self.keep_with_next = true;
                }
            }
            _ => {}
        }
    }
}

/// Map a `font-family` list to a generic family, if it names one we can
/// recognise. The reader chooses the actual fonts.
fn classify_family(value: &str) -> Option<FontFamily> {
    const MONO: &[&str] = &["monospace", "courier", "consolas", "menlo", "mono"];
    const SANS: &[&str] = &["sans", "arial", "helvetica", "verdana", "tahoma", "roboto", "calibri", "segoe"];
    const SERIF: &[&str] =
        &["serif", "times", "georgia", "garamond", "palatino", "book", "minion", "charter"];
    let has = |names: &[&str]| names.iter().any(|n| value.contains(n));
    if has(MONO) {
        Some(FontFamily::Mono)
    } else if has(SANS) {
        Some(FontFamily::Sans)
    } else if has(SERIF) {
        Some(FontFamily::Serif)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cogitata_css::parse_declarations;

    fn derive(parent: &Style, tag: &str, css: &str) -> Style {
        let declarations = parse_declarations(css);
        parent.derive(tag, declarations.iter())
    }

    #[test]
    fn tag_defaults_and_inheritance() {
        let root = Style::root();
        let h1 = derive(&root, "h1", "");
        assert!(h1.bold && h1.keep_with_next);
        assert_eq!(h1.display, Display::Block);
        assert!((h1.size - 1.6).abs() < 1e-6);
        // Inline child inherits text properties but not box properties.
        let em = derive(&h1, "em", "");
        assert!(em.bold && em.italic && !em.keep_with_next);
        assert_eq!(em.display, Display::Inline);
        assert_eq!(em.space_top(), 0.0);
        assert_eq!(derive(&root, "script", "").display, Display::None);
    }

    #[test]
    fn em_lengths_follow_the_elements_own_font_size() {
        let root = Style::root();
        // Declared in the "wrong" order on purpose.
        let s = derive(&root, "p", "margin-left: 2em; text-indent: 1em; font-size: 50%");
        assert!((s.size - 0.5).abs() < 1e-6);
        assert!((s.space_left() - 1.0).abs() < 1e-6);
        assert!((s.text_indent - 0.5).abs() < 1e-6);
        let px = derive(&root, "p", "margin: 16px auto 32px; padding-left: 8px");
        assert_eq!(
            (px.space_top(), px.space_right(), px.space_bottom(), px.space_left()),
            (1.0, 0.0, 2.0, 0.5)
        );
    }

    #[test]
    fn text_properties() {
        let root = Style::root();
        let s = derive(
            &root,
            "span",
            "font-weight: 700; font-style: italic; text-align: JUSTIFY; font-family: 'Courier New', monospace;
             vertical-align: super; text-decoration: underline; display: block; page-break-before: always",
        );
        assert!(s.bold && s.italic && s.underline && s.break_before);
        assert_eq!(s.align, Align::Justify);
        assert_eq!(s.family, FontFamily::Mono);
        assert_eq!(s.display, Display::Block);
        // Became a block, so vertical alignment is reset.
        assert_eq!(s.baseline, Baseline::Normal);
        assert_eq!(derive(&root, "sup", "").baseline, Baseline::Superscript);
    }

    #[test]
    fn extreme_values_are_clamped() {
        let root = Style::root();
        let s = derive(&root, "p", "font-size: 900px; margin-left: 500em; margin-top: -3em");
        assert_eq!(s.size, MAX_FONT_SIZE);
        assert_eq!(s.space_left(), MAX_MARGIN_EM);
        assert_eq!(s.space_top(), 0.0);
    }
}
