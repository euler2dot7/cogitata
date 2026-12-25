//! The list of keys that a front end shows as its help: the form of it;
//! what is in it each front end says for itself.

use std::borrow::Cow;

use cogitata_locale::{keys, Text};

/// What is pressed or done with the mouse.
#[derive(Debug, Clone, Copy)]
pub enum Press {
    /// Keys, by their English names: "Shift+Del", "F  or  F11".
    Keys(&'static str),
    /// Something done with the mouse, in words.
    Mouse(Text),
}

impl Press {
    /// As it is said to the reader.
    pub fn words(self) -> Cow<'static, str> {
        match self {
            Self::Keys(written) => keys(written),
            Self::Mouse(text) => Cow::Borrowed(text.text()),
        }
    }
}

/// A group of related entries.
#[derive(Debug)]
pub struct HelpSection {
    pub title: Text,
    /// What is pressed, and what it does.
    pub entries: &'static [(Press, Text)],
}
