//! Parsers for common CSS value types.

/// CSS pixels per em at the default font size.
pub const PX_PER_EM: f32 = 16.0;

/// A CSS length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    /// Relative to the element's font size (`em`, `rem`, `ex`, `ch`).
    Em(f32),
    /// Absolute, in CSS pixels (`px`, `pt`, `in`, `cm`, `mm`, `pc`).
    Px(f32),
    Percent(f32),
}

impl Length {
    /// Convert to em. `percent_base` is what `100%` means, in em.
    pub fn to_em(self, percent_base: f32) -> f32 {
        match self {
            Self::Em(v) => v,
            Self::Px(v) => v / PX_PER_EM,
            Self::Percent(v) => v / 100.0 * percent_base,
        }
    }
}

/// Parse a length such as `1.5em`, `12pt`, `50%` or a bare `0`.
pub fn parse_length(value: &str) -> Option<Length> {
    let value = value.trim();
    let split =
        value.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(value.len());
    let number: f32 = value[..split].parse().ok()?;
    if !number.is_finite() {
        return None;
    }
    Some(match value[split..].to_ascii_lowercase().as_str() {
        "em" | "rem" => Length::Em(number),
        "ex" | "ch" => Length::Em(number * 0.5),
        "px" => Length::Px(number),
        "pt" => Length::Px(number * 96.0 / 72.0),
        "pc" => Length::Px(number * 16.0),
        "in" => Length::Px(number * 96.0),
        "cm" => Length::Px(number * 96.0 / 2.54),
        "mm" => Length::Px(number * 96.0 / 25.4),
        "%" => Length::Percent(number),
        "" if number == 0.0 => Length::Px(0.0),
        _ => return None,
    })
}

/// Expand a 1-4 value box shorthand (`margin: 1em 2em`) into
/// `[top, right, bottom, left]`. Unparseable parts (e.g. `auto`) are `None`.
pub fn parse_box(value: &str) -> Option<[Option<Length>; 4]> {
    let parts: Vec<Option<Length>> = value.split_whitespace().map(parse_length).collect();
    Some(match parts[..] {
        [a] => [a, a, a, a],
        [v, h] => [v, h, v, h],
        [t, h, b] => [t, h, b, h],
        [t, r, b, l] => [t, r, b, l],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths() {
        assert_eq!(parse_length("1.5em"), Some(Length::Em(1.5)));
        assert_eq!(parse_length(" -2EM "), Some(Length::Em(-2.0)));
        assert_eq!(parse_length("12pt"), Some(Length::Px(16.0)));
        assert_eq!(parse_length("50%"), Some(Length::Percent(50.0)));
        assert_eq!(parse_length("0"), Some(Length::Px(0.0)));
        assert_eq!(parse_length("5"), None);
        assert_eq!(parse_length("auto"), None);
        assert_eq!(parse_length("NaNem"), None);
        assert_eq!(Length::Px(32.0).to_em(0.0), 2.0);
        assert_eq!(Length::Percent(50.0).to_em(4.0), 2.0);
    }

    #[test]
    fn box_shorthand() {
        let em = |v| Some(Length::Em(v));
        assert_eq!(parse_box("1em"), Some([em(1.0); 4]));
        assert_eq!(parse_box("1em 2em"), Some([em(1.0), em(2.0), em(1.0), em(2.0)]));
        assert_eq!(parse_box("1em auto 3em"), Some([em(1.0), None, em(3.0), None]));
        assert_eq!(parse_box(""), None);
    }
}
