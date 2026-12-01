//! The window: translates window-system events into [`Reader`] calls and
//! presents the pixels. All behaviour lives in `reader.rs`; this file is
//! the only one that knows about winit and softbuffer.

use std::num::NonZeroU32;
use std::path::Path;
use std::rc::Rc;

use cogitata_render::Canvas;
use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{CursorIcon, Fullscreen, Window, WindowId};

use crate::command::{command_for, command_for_text, Command};
use crate::reader::{Effect, Reader};

/// Initial window size in logical pixels: roughly a book page.
pub const INITIAL_SIZE: (u32, u32) = (820, 1040);

/// A Tab press this soon after the window got the focus belongs to the
/// Alt+Tab that brought it there.
const FOCUS_KEY_GRACE: std::time::Duration = std::time::Duration::from_millis(150);

/// Touchpads and high-resolution wheels report pixels; this many count
/// as one notch of an ordinary wheel.
const PIXELS_PER_NOTCH: f32 = 60.0;

type Error = Box<dyn std::error::Error>;

struct Graphics {
    window: Rc<Window>,
    surface: Surface<Rc<Window>, Rc<Window>>,
}

/// What the window asks of the program around it: to keep what is to
/// be kept, and to open books. The window shows a reader and does not
/// know where readers come from.
pub trait Host {
    /// The reader's state is worth keeping now (on quit, on focus
    /// loss, before another book takes this one's place).
    fn save(&mut self, reader: &Reader);
    /// A reader of the book in a file, to take the place of `current`,
    /// set up as that one is; or why the book cannot be opened.
    fn open(&mut self, file: &Path, current: &Reader) -> Result<Reader, String>;
}

struct App<H: Host> {
    reader: Reader,
    graphics: Option<Graphics>,
    modifiers: ModifiersState,
    pointer: PhysicalPosition<f64>,
    button_down: bool,
    /// When the window last got the keyboard focus.
    focused_at: Option<std::time::Instant>,
    /// Print how long each frame took to draw (`COGITATA_TRACE=1`).
    trace: bool,
    host: H,
    error: Option<Error>,
}

/// Open a window and run until the user quits.
pub fn run(reader: Reader, host: impl Host) -> Result<(), Error> {
    let event_loop = EventLoop::new()?;
    let mut app = App {
        reader,
        graphics: None,
        modifiers: ModifiersState::empty(),
        pointer: PhysicalPosition::new(0.0, 0.0),
        button_down: false,
        focused_at: None,
        trace: std::env::var_os("COGITATA_TRACE").is_some(),
        host,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

impl<H: Host> App<H> {
    /// Another book takes the place of the one in the window; if it
    /// cannot be opened, the one in the window stays and says why.
    fn open(&mut self, file: &Path) {
        // Where this one was left is kept first.
        self.host.save(&self.reader);
        match self.host.open(file, &self.reader) {
            Ok(reader) => {
                self.reader = reader;
                if let Some(graphics) = &self.graphics {
                    let size = graphics.window.inner_size();
                    self.reader.resize(size.width, size.height);
                    graphics.window.set_title(&format!("{} — cogitata", self.reader.window_title()));
                }
                self.reader.show_bar();
            }
            Err(message) => self.reader.notify(message),
        }
        if let Some(graphics) = &self.graphics {
            graphics.window.request_redraw();
        }
    }

    fn create_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        let attributes = Window::default_attributes()
            .with_title(format!("{} — cogitata", self.reader.window_title()))
            .with_inner_size(LogicalSize::new(INITIAL_SIZE.0, INITIAL_SIZE.1));
        let window = Rc::new(event_loop.create_window(attributes)?);
        let context = Context::new(Rc::clone(&window))?;
        let surface = Surface::new(&context, Rc::clone(&window))?;
        let size = window.inner_size();
        self.reader.set_scale(window.scale_factor() as f32);
        self.reader.resize(size.width, size.height);
        // Shown once at the start, so that it can be found.
        self.reader.show_bar();
        self.graphics = Some(Graphics { window, surface });
        Ok(())
    }

    fn redraw(&mut self) -> Result<(), Error> {
        let Some(graphics) = &mut self.graphics else {
            return Ok(());
        };
        let size = graphics.window.inner_size();
        let (Some(width), Some(height)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(()); // Minimised.
        };
        graphics.surface.resize(width, height)?;
        let mut buffer = graphics.surface.buffer_mut()?;
        if let Some(mut canvas) = Canvas::new(&mut buffer, size.width, size.height) {
            let started = std::time::Instant::now();
            self.reader.paint(&mut canvas);
            if self.trace {
                eprintln!(
                    "frame {}x{}: {:.2} ms",
                    size.width,
                    size.height,
                    started.elapsed().as_secs_f64() * 1e3
                );
            }
        }
        buffer.present()?;
        Ok(())
    }

    fn apply(&mut self, effect: Effect, event_loop: &ActiveEventLoop) {
        if effect == Effect::Open {
            if let Some(file) = self.reader.take_wanted() {
                self.open(&file);
            }
            return;
        }
        let Some(graphics) = &self.graphics else {
            return;
        };
        match effect {
            Effect::Open => {}
            Effect::None => {}
            Effect::Redraw => graphics.window.request_redraw(),
            Effect::ToggleFullscreen => {
                let next = match graphics.window.fullscreen() {
                    Some(_) => None,
                    None => Some(Fullscreen::Borderless(None)),
                };
                graphics.window.set_fullscreen(next);
            }
            Effect::Quit => {
                self.host.save(&self.reader);
                event_loop.exit();
            }
        }
    }

    fn update_cursor(&self) {
        let Some(graphics) = &self.graphics else {
            return;
        };
        let (x, y) = (self.pointer.x as f32, self.pointer.y as f32);
        let icon = if self.reader.on_sidebar_edge(x) {
            CursorIcon::ColResize
        } else if self.reader.is_clickable(x, y) {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        };
        graphics.window.set_cursor(icon);
    }
}

impl<H: Host> ApplicationHandler for App<H> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_none() {
            if let Err(error) = self.create_window(event_loop) {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // What is due by itself (the text moving on under a selection
        // held at the edge of the view) is done first.
        if self.reader.tick(std::time::Instant::now()) == Effect::Redraw {
            if let Some(graphics) = &self.graphics {
                graphics.window.request_redraw();
            }
        }
        // A quiet moment is used to draw the next page ahead; while
        // there is such work, do not sleep.
        if self.graphics.is_some() && self.reader.idle() {
            if self.reader.take_repaint() {
                if let Some(graphics) = &self.graphics {
                    graphics.window.request_redraw();
                }
            }
            event_loop.set_control_flow(ControlFlow::Poll);
            return;
        }
        match self.reader.next_wake() {
            Some(at) if at <= std::time::Instant::now() => {
                if let Some(graphics) = &self.graphics {
                    graphics.window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let effect = match event {
            WindowEvent::CloseRequested => Effect::Quit,
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.redraw() {
                    self.error = Some(error);
                    event_loop.exit();
                }
                Effect::None
            }
            WindowEvent::Resized(size) => {
                self.reader.resize(size.width, size.height);
                Effect::Redraw
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.reader.set_scale(scale_factor as f32);
                Effect::Redraw
            }
            WindowEvent::Focused(false) => {
                self.host.save(&self.reader);
                Effect::None
            }
            WindowEvent::DroppedFile(file) => self.reader.dropped(file),
            WindowEvent::Focused(true) => {
                self.focused_at = Some(std::time::Instant::now());
                Effect::None
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                Effect::None
            }
            // Keys already held when the window gets the focus are reported
            // as synthetic presses: the Tab of Alt+Tab, for one. They were
            // meant for the window manager, not for the reader.
            WindowEvent::KeyboardInput { is_synthetic: true, .. } => Effect::None,
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // Leave Ctrl/Alt/Super combinations to the window manager.
                let chord =
                    self.modifiers.control_key() || self.modifiers.alt_key() || self.modifiers.super_key();
                let shift = self.modifiers.shift_key();
                // Some systems deliver the Tab that switched to this window
                // as an ordinary key press, before saying that Alt is held.
                let switching = event.physical_key == PhysicalKey::Code(KeyCode::Tab)
                    && self.focused_at.is_some_and(|at| at.elapsed() < FOCUS_KEY_GRACE);
                // The two chords the reader has itself.
                let control =
                    self.modifiers.control_key() && !self.modifiers.alt_key() && !self.modifiers.super_key();
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::KeyF) if control => self.reader.execute(Command::Search),
                    PhysicalKey::Code(KeyCode::KeyC) if control => self.reader.execute(Command::Copy),
                    _ if chord || switching => Effect::None,
                    // While a note is being typed, keys are text, except
                    // the few that control the editor.
                    PhysicalKey::Code(code) if self.reader.wants_text() => match code {
                        KeyCode::Enter | KeyCode::NumpadEnter if shift => self.reader.insert_newline(),
                        KeyCode::Enter | KeyCode::NumpadEnter => self.reader.execute(Command::Confirm),
                        KeyCode::Escape => self.reader.execute(Command::Cancel),
                        KeyCode::Backspace => self.reader.backspace(),
                        _ => event.text.as_deref().map_or(Effect::None, |text| self.reader.insert_text(text)),
                    },
                    // A binding to the typed character wins over one to
                    // the key that produced it.
                    key => {
                        let by_text = event.text.as_deref().and_then(command_for_text);
                        let by_key = || match key {
                            PhysicalKey::Code(code) => command_for(code, shift),
                            PhysicalKey::Unidentified(_) => None,
                        };
                        by_text.or_else(by_key).map_or(Effect::None, |command| self.reader.execute(command))
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = position;
                if self.button_down {
                    self.reader.pointer_moved(position.x as f32, position.y as f32)
                } else {
                    self.update_cursor();
                    self.reader.hover(position.x as f32, position.y as f32)
                }
            }
            WindowEvent::CursorLeft { .. } => self.reader.pointer_left(),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let (x, y) = (self.pointer.x as f32, self.pointer.y as f32);
                self.button_down = state == ElementState::Pressed;
                match state {
                    ElementState::Pressed => self.reader.press(x, y),
                    ElementState::Released => self.reader.release(x, y),
                }
            }
            // The menu comes up as the button goes down, as menus do here.
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                self.reader.context(self.pointer.x as f32, self.pointer.y as f32)
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Back, .. } => {
                self.reader.execute(Command::Back)
            }
            WindowEvent::MouseInput {
                state: ElementState::Released, button: MouseButton::Forward, ..
            } => self.reader.execute(Command::Forward),
            WindowEvent::MouseWheel { delta, .. } => {
                // In wheel notches, positive towards the end of the book.
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y,
                    MouseScrollDelta::PixelDelta(position) => -position.y as f32 / PIXELS_PER_NOTCH,
                };
                if self.trace {
                    eprintln!("wheel {delta:?} = {notches:.2} notches");
                }
                if self.modifiers.control_key() {
                    self.reader.zoom_wheel(notches)
                } else {
                    self.reader.wheel(notches, std::time::Instant::now())
                }
            }
            _ => Effect::None,
        };
        self.apply(effect, event_loop);
        if effect == Effect::Redraw {
            self.update_cursor();
        }
    }
}
