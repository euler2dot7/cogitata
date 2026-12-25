//! The panel of how the book looks: a setting on each line, with its
//! choices side by side and the one in force raised. Unlike a menu
//! it stays open, so that the effect of each choice is seen on the page.
//!
//! [`Setting`]s say what there is to choose; [`Appearance`] shows them.

use std::borrow::Cow;

use cogitata_fonts::FontBackend;
use cogitata_locale::{keys, say, Text};
use cogitata_render::{draw_text, Canvas, Color, Theme};

use crate::chrome::{border, draw_popup, elide, fill_rounded, surface, UI_BOLD, UI_FONT};
use crate::command::Command;

/// Sizes in logical pixels.
const PADDING: f32 = 14.0;
const HEADING_HEIGHT: f32 = 38.0;
const ROW_HEIGHT: f32 = 38.0;
const CONTROL_HEIGHT: f32 = 28.0;
/// At least; more where the words of a language need it.
const LABEL_WIDTH: f32 = 94.0;
const CONTROL_WIDTH: f32 = 190.0;
const KEYS_WIDTH: f32 = 48.0;
const PX: f32 = 13.5;
const ROUND: f32 = 5.0;

/// One of the choices of a setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    /// The one in force.
    pub on: bool,
    /// What choosing it does; `None` where that would change nothing.
    pub command: Option<Command>,
}

/// A line of the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub label: Text,
    /// The key that does the same.
    pub keys: Cow<'static, str>,
    pub choices: Vec<Choice>,
    /// Less, the value there is now, more - rather than values.
    steps: bool,
}

impl Setting {
    /// A setting that has one of a few values.
    pub fn one_of<L: Into<String>>(
        label: Text,
        written: &'static str,
        choices: impl IntoIterator<Item = (L, bool, Command)>,
    ) -> Self {
        let choices = choices.into_iter().map(|(label, on, command)| Choice {
            label: label.into(),
            on,
            command: (!on).then_some(command),
        });
        Self { label, keys: keys(written), choices: choices.collect(), steps: false }
    }

    /// A setting that is made smaller or larger step by step; a click
    /// on its value makes it what it usually is.
    pub fn stepped(label: Text, value: String, less: Command, usual: Command, more: Command) -> Self {
        let choice = |label: &str, on, command| Choice { label: label.into(), on, command: Some(command) };
        let choices =
            vec![choice("\u{2212}", false, less), choice(&value, true, usual), choice("+", false, more)];
        Self { label, keys: "\u{2212}  +".into(), choices, steps: true }
    }

    /// What the arrow keys to the sides do here: a step, or the choice
    /// beside the one in force.
    fn beside(&self, forward: bool) -> Option<Command> {
        let last = self.choices.len().checked_sub(1)?;
        let index = match self.choices.iter().position(|choice| choice.on) {
            _ if self.steps => last * usize::from(forward),
            Some(on) if forward => on + 1,
            Some(on) => on.checked_sub(1)?,
            // None is in force (pages zoomed by hand, say).
            None => last * usize::from(!forward),
        };
        self.choices.get(index)?.command
    }
}

/// What is at a point of the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookHit {
    /// A choice of a setting: (setting, choice).
    Choice(usize, usize),
    /// The panel, but no choice.
    Inside,
    Outside,
}

/// A rectangle: left, top, width, height.
type Frame = (f32, f32, f32, f32);

/// The trough that the choices lie in, and the one in force, raised from
/// it. Made of the theme's page and text colours only, so that the panel
/// stays as quiet as the page; raised is always the lighter of the two.
fn trough_and_raised(theme: &Theme) -> (Color, Color) {
    let light = |Color(r, g, b): Color| u32::from(r) + u32::from(g) + u32::from(b);
    if light(theme.background) > light(theme.text) {
        (surface(theme).mix(theme.text, 26), theme.background)
    } else {
        (theme.background, surface(theme).mix(theme.text, 42))
    }
}

#[derive(Debug)]
pub struct Appearance {
    settings: Vec<Setting>,
    /// The line the keys are on, once they have been used.
    selected: Option<usize>,
    /// The choice under the pointer.
    hovered: Option<(usize, usize)>,
    // Geometry of the last draw, for hit-testing: the panel, and the
    // control of each line.
    frame: Frame,
    controls: Vec<Frame>,
}

impl Appearance {
    pub fn new(settings: Vec<Setting>) -> Self {
        Self { settings, selected: None, hovered: None, frame: (0.0, 0.0, 0.0, 0.0), controls: Vec::new() }
    }

    /// Show the settings as they are now, after a choice was made.
    pub fn set(&mut self, settings: Vec<Setting>) {
        self.settings = settings;
    }

    pub fn move_by(&mut self, delta: isize) {
        let last = self.settings.len().saturating_sub(1);
        self.selected = Some(self.selected.map_or(0, |row| row.saturating_add_signed(delta).min(last)));
    }

    /// What an arrow key to the side does on the selected line.
    pub fn beside(&self, forward: bool) -> Option<Command> {
        self.settings.get(self.selected?)?.beside(forward)
    }

    pub fn command(&self, setting: usize, choice: usize) -> Option<Command> {
        self.settings.get(setting)?.choices.get(choice)?.command
    }

    #[cfg(test)]
    pub fn settings(&self) -> &[Setting] {
        &self.settings
    }

    pub fn hit(&self, x: f32, y: f32) -> LookHit {
        let inside =
            |(left, top, width, height): Frame| x >= left && x < left + width && y >= top && y < top + height;
        if !inside(self.frame) {
            return LookHit::Outside;
        }
        let Some(row) = self.controls.iter().position(|&control| inside(control)) else {
            return LookHit::Inside;
        };
        let (left, _, width, _) = self.controls[row];
        let count = self.settings[row].choices.len();
        LookHit::Choice(row, (((x - left) / width * count as f32) as usize).min(count - 1))
    }

    /// The pointer moved. Returns whether the panel looks different now.
    pub fn hover(&mut self, x: f32, y: f32) -> bool {
        let hovered = match self.hit(x, y) {
            LookHit::Choice(row, choice) => Some((row, choice)),
            _ => None,
        };
        std::mem::replace(&mut self.hovered, hovered) != hovered
    }

    /// Draw the panel with its right edge at `right`, hanging from `top`.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<'_>,
        fonts: &dyn FontBackend,
        theme: &Theme,
        scale: f32,
        (right, top): (f32, f32),
    ) {
        let px = PX * scale;
        let padding = PADDING * scale;
        let edge = 4.0 * scale;
        let (view_width, view_height) = (canvas.width() as f32, canvas.height() as f32);
        // In a small window: narrower, without the keys, and the lines
        // closer together, so that all are there.
        let width_of = |font, text: &str| fonts.text_width(font, px, text);
        let widest = |widths: &mut dyn Iterator<Item = f32>| widths.fold(0.0, f32::max);
        let labels = widest(&mut self.settings.iter().map(|setting| width_of(UI_FONT, setting.label.text())));
        let label_width = (LABEL_WIDTH * scale).max(labels + 10.0 * scale);
        let control_width = widest(&mut self.settings.iter().map(|setting| {
            let choice = widest(&mut setting.choices.iter().map(|choice| width_of(UI_BOLD, &choice.label)));
            (choice + 10.0 * scale) * setting.choices.len() as f32
        }));
        let control_width = control_width.max(CONTROL_WIDTH * scale);
        let keys = widest(&mut self.settings.iter().map(|setting| width_of(UI_FONT, &setting.keys)));
        let keys_width = (KEYS_WIDTH * scale).max(keys + 10.0 * scale);
        let wanted = (2.0 * padding + label_width + control_width + keys_width).round();
        let width = wanted.min(view_width - 2.0 * edge).max(1.0).round();
        let rows = self.settings.len() as f32;
        let heading = (HEADING_HEIGHT * scale).round();
        let row_height = ((view_height - top - heading - 3.0 * edge) / rows.max(1.0))
            .min(ROW_HEIGHT * scale)
            .max(px * 1.4)
            .floor();
        let height = heading + rows * row_height + (8.0 * scale).round();
        let left = (right - width).min(view_width - width - edge).max(edge).round();
        self.frame = (left, top, width, height);
        draw_popup(canvas, theme, scale, self.frame);
        draw_text(
            canvas,
            fonts,
            UI_BOLD,
            px,
            left + padding,
            top + heading * 0.66,
            say::APPEARANCE.text(),
            theme.text,
        );

        let keys_width = if width < wanted { 0.0 } else { keys_width };
        let label_width = label_width.min(width * 0.36);
        let control_x = (left + padding + label_width).round();
        let control_width = (left + width - padding - keys_width - control_x).max(1.0).round();
        let control_height = (CONTROL_HEIGHT * scale).min(row_height - 2.0).round();
        let round = ROUND * scale;
        let (trough, raised) = trough_and_raised(theme);
        self.controls.clear();
        for (row, setting) in self.settings.iter().enumerate() {
            let row_top = top + heading + row as f32 * row_height;
            let y = (row_top + (row_height - control_height) / 2.0).round();
            let baseline = y + (control_height + px * 0.7) / 2.0;
            let control = (control_x, y, control_width, control_height);
            self.controls.push(control);
            let label = elide(fonts, UI_FONT, px, setting.label.text(), label_width - 4.0 * scale);
            // The line the keys are on is in the full colour of text.
            let color = if self.selected == Some(row) { theme.text } else { theme.muted };
            draw_text(canvas, fonts, UI_FONT, px, left + padding, baseline, &label, color);
            if keys_width > 0.0 {
                let x = left + width - padding - fonts.text_width(UI_FONT, px, &setting.keys);
                draw_text(canvas, fonts, UI_FONT, px, x, baseline, &setting.keys, theme.muted);
            }

            // The trough the choices lie in, with a hairline around it;
            // the colour of text while the keys are on it.
            let line = if self.selected == Some(row) { theme.text } else { border(theme) };
            fill_rounded(canvas, control, (true, true), round, line);
            let inner = (control_x + 1.0, y + 1.0, control_width - 2.0, control_height - 2.0);
            fill_rounded(canvas, inner, (true, true), round - 1.0, trough);
            let count = setting.choices.len();
            for (index, choice) in setting.choices.iter().enumerate() {
                let at = |index: usize| (inner.0 + inner.2 * index as f32 / count as f32).round();
                let (from, to) = (at(index), at(index + 1));
                let hovered = self.hovered == Some((row, index));
                let shade = match (choice.on, hovered) {
                    // A size is a value, not one of the choices beside it.
                    (true, _) if !setting.steps => Some(raised),
                    (_, true) => Some(trough.mix(raised, 110)),
                    (_, false) => None,
                };
                if let Some(shade) = shade {
                    let ends = (index == 0, index + 1 == count);
                    fill_rounded(canvas, (from, inner.1, to - from, inner.3), ends, round - 1.0, shade);
                }
                let (font, color) = match (choice.on, hovered) {
                    (true, _) => (UI_BOLD, theme.text),
                    (false, true) => (UI_FONT, theme.text),
                    // Darker than other quiet text: the trough is not as light as the page.
                    (false, false) => (UI_FONT, theme.muted.mix(theme.text, 100)),
                };
                let label = elide(fonts, font, px, &choice.label, to - from);
                let x = from + (to - from - fonts.text_width(font, px, &label)) / 2.0;
                draw_text(canvas, fonts, font, px, x, baseline, &label, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::tests::BlockFont;

    fn panel() -> Appearance {
        let themes = [("Light", false), ("Sepia", true), ("Dark", false)];
        let themes = themes.iter().zip(0..).map(|(&(label, on), n)| (label, on, Command::SetTheme(n)));
        Appearance::new(vec![
            Setting::one_of(say::LOOK_THEME, "C", themes),
            Setting::stepped(
                say::LOOK_TEXT_SIZE,
                "19".into(),
                Command::FontSmaller,
                Command::FontReset,
                Command::FontLarger,
            ),
        ])
    }

    fn draw(panel: &mut Appearance, width: u32, height: u32) {
        let mut pixels = vec![0u32; (width * height) as usize];
        let mut canvas = Canvas::new(&mut pixels, width, height).unwrap();
        panel.draw(&mut canvas, &BlockFont, &Theme::LIGHT, 1.0, (width as f32 - 6.0, 41.0));
    }

    #[test]
    fn every_choice_is_found_in_windows_large_and_small() {
        for (width, height) in [(800, 600), (240, 130)] {
            let mut panel = panel();
            draw(&mut panel, width, height);
            let (left, top, w, h) = panel.frame;
            assert!(left >= 4.0 && left + w <= width as f32 && top + h <= height as f32, "{:?}", panel.frame);
            for row in 0..2 {
                let (x, y, w, h) = panel.controls[row];
                for choice in 0..3 {
                    let x = x + w * (choice as f32 + 0.5) / 3.0;
                    assert_eq!(panel.hit(x, y + h / 2.0), LookHit::Choice(row, choice));
                }
            }
            assert_eq!(panel.hit(left + 3.0, top + 3.0), LookHit::Inside);
            assert_eq!(panel.hit(left + 3.0, top - 3.0), LookHit::Outside);
        }
    }

    #[test]
    fn the_choice_in_force_is_raised_in_every_theme() {
        let light = |Color(r, g, b): Color| u32::from(r) + u32::from(g) + u32::from(b);
        for theme in [Theme::LIGHT, Theme::SEPIA, Theme::DARK] {
            let (trough, raised) = trough_and_raised(&theme);
            assert!(light(raised) > light(trough) + 30, "{raised:?} on {trough:?}");
        }
    }

    #[test]
    fn the_arrow_keys_go_to_the_choice_beside_or_take_a_step() {
        let mut panel = panel();
        assert_eq!(panel.beside(true), None, "no line is selected yet");
        panel.move_by(1);
        assert_eq!(panel.beside(true), Some(Command::SetTheme(2)));
        assert_eq!(panel.beside(false), Some(Command::SetTheme(0)));
        panel.move_by(1);
        assert_eq!(panel.beside(true), Some(Command::FontLarger));
        assert_eq!(panel.beside(false), Some(Command::FontSmaller));
        // The value in force does nothing, but a size goes back to the usual one.
        assert_eq!((panel.command(0, 1), panel.command(1, 1)), (None, Some(Command::FontReset)));
    }
}
