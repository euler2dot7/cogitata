//! Putting text on the system's clipboard.
//!
//! Done by the small tools made for it (`wl-copy` under Wayland,
//! `xclip` or `xsel` under X11): a clipboard has to outlive the copy,
//! which those tools take care of, and nothing has to be linked in.

use std::io::Write;
use std::process::{Command, Stdio};

/// Which of the two clipboards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    /// What Ctrl+V pastes.
    Clipboard,
    /// What the middle mouse button pastes: the text last selected.
    Primary,
}

/// Somewhere text can be copied to. The reader copies through this,
/// and does not know how it is done.
pub trait Clipboard {
    /// Copy text; `false` if it could not be done.
    fn copy(&self, text: &str, selection: Selection) -> bool;
}

/// The system's clipboards, through the tools installed for them.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClipboard;

impl Clipboard for SystemClipboard {
    fn copy(&self, text: &str, selection: Selection) -> bool {
        let primary = selection == Selection::Primary;
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let tools: [(&str, &[&str]); 3] = [
            ("wl-copy", if primary { &["--primary"] } else { &[] }),
            ("xclip", if primary { &["-selection", "primary"] } else { &["-selection", "clipboard"] }),
            ("xsel", if primary { &["--primary", "--input"] } else { &["--clipboard", "--input"] }),
        ];
        let usable = tools.iter().filter(|(name, _)| wayland == (*name == "wl-copy"));
        for (program, arguments) in usable {
            let child = Command::new(program)
                .args(*arguments)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(mut child) = child {
                let written =
                    child.stdin.take().is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
                // The tool takes the text and leaves a copy of itself
                // behind to serve the clipboard: what was started here
                // ends at once, and says whether that went well (it does
                // not where it cannot reach the display: the next tool
                // is tried then).
                if written && child.wait().is_ok_and(|status| status.success()) {
                    return true;
                }
            }
        }
        false
    }
}
