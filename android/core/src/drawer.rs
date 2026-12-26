//! Pages drawn beside the reading.
//!
//! Drawing a page of a PDF or a scan takes as long as the screen shows
//! ten pictures. Done on the thread that moves the pages under the
//! finger, it holds them still for that long, once for every page that
//! comes into view. So a second thread has the book open a second time,
//! and does nothing but draw: the reading asks it for a page
//! ([`Wanted`]) and takes the page when it is done ([`Finished`]).
//!
//! The two share nothing of the book. What crosses between them is a
//! page's number and size one way, and its pixels the other.

use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;

use cogitata_engine::{Finished, Wanted};
use cogitata_model::BookSource;

/// How the book is opened for the thread that draws: run there.
pub type Opener = Arc<dyn Fn() -> Option<Box<dyn BookSource>> + Send + Sync>;

/// Room for the deepest page: as much as the thread has on which the
/// formats' limits of depth were tried.
const STACK: usize = 8 * 1024 * 1024;

pub struct Drawer {
    asks: Sender<Wanted>,
    done: Receiver<Finished>,
    /// The page it was asked for and has not given yet.
    busy: Option<Wanted>,
    /// It has ended: the book could not be opened a second time, or a
    /// page was its undoing.
    gone: bool,
}

impl std::fmt::Debug for Drawer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawer").field("busy", &self.busy).field("gone", &self.gone).finish_non_exhaustive()
    }
}

impl Drawer {
    /// Start the thread. It opens the book for itself and waits to be
    /// asked; it ends when this is dropped, after the page it is at.
    /// `None` if the device gives no thread.
    pub fn start(open: Opener) -> Option<Self> {
        let (asks, asked) = channel::<Wanted>();
        let (finished, done) = channel();
        let work = move || {
            let Some(book) = open() else { return };
            let Some(pages) = book.pages() else { return };
            for wanted in asked {
                if finished.send(wanted.draw(pages)).is_err() {
                    break;
                }
            }
        };
        thread::Builder::new().name("cogitata-pages".into()).stack_size(STACK).spawn(work).ok()?;
        Some(Self { asks, done, busy: None, gone: false })
    }

    /// Ask for a page. One at a time: what is asked while it is busy is
    /// not taken, and neither is anything once it is gone.
    pub fn ask(&mut self, wanted: Wanted) -> bool {
        if self.busy.is_some() || self.gone {
            return false;
        }
        match self.asks.send(wanted) {
            Ok(()) => self.busy = Some(wanted),
            Err(_) => self.gone = true,
        }
        !self.gone
    }

    /// The page it is drawing.
    pub fn busy(&self) -> Option<&Wanted> {
        self.busy.as_ref()
    }

    pub fn is_gone(&self) -> bool {
        self.gone
    }

    /// The page it was asked for, if it is done.
    pub fn take(&mut self) -> Option<Finished> {
        self.busy?;
        match self.done.try_recv() {
            Ok(page) => {
                self.busy = None;
                Some(page)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => self.lost(),
        }
    }

    /// The page it was asked for, waited for.
    pub fn wait(&mut self) -> Option<Finished> {
        self.busy?;
        match self.done.recv() {
            Ok(page) => {
                self.busy = None;
                Some(page)
            }
            Err(_) => self.lost(),
        }
    }

    fn lost(&mut self) -> Option<Finished> {
        (self.busy, self.gone) = (None, true);
        None
    }
}
