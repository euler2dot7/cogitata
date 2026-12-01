//! The books that can be opened from inside the reader: those read
//! before, and those the folders of the disk hold.
//!
//! [`Library`] is the port the reader asks through; it does not know
//! where the answers come from. [`Disk`] answers from the state file
//! and the file system.

use std::io;
use std::path::{Path, PathBuf};

use crate::book;
use crate::store::{self, Store};

/// A book that was read before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    pub path: PathBuf,
    /// What the book is called; empty if that is not known.
    pub title: String,
    /// How long ago it was last opened, in seconds.
    pub age: u64,
    /// Its file is no longer where it was.
    pub missing: bool,
}

/// What a folder holds that the reader can do something with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
}

/// Where books are found.
pub trait Library {
    /// The books read before, the one opened last first.
    fn recent(&self) -> Vec<Recent>;
    /// The folders and the books in a folder: folders first, each kind
    /// by name. Hidden files are left out.
    fn folder(&self, path: &Path) -> io::Result<Vec<Item>>;
    /// The folder to begin in when nothing says otherwise.
    fn home(&self) -> PathBuf;
}

/// No books anywhere: what a reader has until it is given a library.
#[derive(Debug, Clone, Copy, Default)]
pub struct Nowhere;

impl Library for Nowhere {
    fn recent(&self) -> Vec<Recent> {
        Vec::new()
    }
    fn folder(&self, _: &Path) -> io::Result<Vec<Item>> {
        Ok(Vec::new())
    }
    fn home(&self) -> PathBuf {
        PathBuf::from("/")
    }
}

/// The books of this computer: the recent ones from the state file,
/// the others from its folders.
#[derive(Debug)]
pub struct Disk {
    store: Option<Store>,
}

/// A folder with more entries than this is shown up to here.
const FOLDER_LIMIT: usize = 5000;

impl Disk {
    pub fn new(store: Option<Store>) -> Self {
        Self { store }
    }
}

impl Library for Disk {
    fn recent(&self) -> Vec<Recent> {
        let state = self.store.as_ref().map(Store::load).unwrap_or_default();
        let now = store::now();
        let recent = |book: store::RecentBook| {
            let path = PathBuf::from(&book.path);
            let missing = !path.exists();
            Recent { path, title: book.title, age: now.saturating_sub(book.opened), missing }
        };
        state.recent.into_iter().map(recent).collect()
    }

    fn folder(&self, path: &Path) -> io::Result<Vec<Item>> {
        let mut items = Vec::new();
        for entry in std::fs::read_dir(path)?.flatten().take(FOLDER_LIMIT) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            // (Through a link, what it leads to counts.)
            let folder = path.is_dir();
            if folder || book::named_format(&path).is_some() {
                items.push(Item { name, path, folder });
            }
        }
        items.sort_by_cached_key(|item| (!item.folder, item.name.to_lowercase()));
        Ok(items)
    }

    fn home(&self) -> PathBuf {
        std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_dir()).unwrap_or_else(|| "/".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_lists_its_folders_and_its_books_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("cogitata-library-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("novels")).unwrap();
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        std::fs::create_dir_all(dir.join("Atlas")).unwrap();
        for name in ["b.epub", "A.PDF", "notes.txt", ".secret.pdf", "c.fb2.zip", "d.djvu"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let library = Disk::new(None);
        let items = library.folder(&dir).unwrap();
        let names: Vec<(&str, bool)> = items.iter().map(|item| (item.name.as_str(), item.folder)).collect();
        assert_eq!(
            names,
            [
                ("Atlas", true),
                ("novels", true),
                ("A.PDF", false),
                ("b.epub", false),
                ("c.fb2.zip", false),
                ("d.djvu", false)
            ]
        );
        assert_eq!(items[2].path, dir.join("A.PDF"));
        assert!(library.folder(&dir.join("none")).is_err());
        assert!(library.recent().is_empty(), "no state file: no recent books");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recent_books_come_from_the_state_file_and_say_if_their_file_is_gone() {
        let dir = std::env::temp_dir().join(format!("cogitata-library-test-recent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let here = dir.join("here.epub");
        std::fs::write(&here, b"").unwrap();
        let store = Store::at(dir.join("state"));
        store
            .update(|state| {
                state.remember(&dir.join("gone.pdf").to_string_lossy(), "Gone", store::now() - 86_400);
                state.remember(&here.to_string_lossy(), "Here", store::now() - 60);
            })
            .unwrap();
        let recent = Disk::new(Some(store)).recent();
        assert_eq!(recent.len(), 2);
        assert_eq!((recent[0].title.as_str(), recent[0].missing, &recent[0].path), ("Here", false, &here));
        assert_eq!((recent[1].title.as_str(), recent[1].missing), ("Gone", true));
        assert!(recent[0].age < 3_600 && recent[1].age >= 86_400);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
