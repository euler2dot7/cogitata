use std::cell::RefCell;
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::{Path, PathBuf};

use cogitata_model::{BookError, Result};
use cogitata_zip::{ZipArchive, ZipError};

/// Where the files of an EPUB come from.
///
/// Paths are container-relative, `/`-separated, without a leading slash
/// (`OEBPS/chapter1.xhtml`).
pub trait Container {
    fn read(&self, path: &str) -> Result<Vec<u8>>;

    /// Uncompressed size of a file, if it exists.
    fn size(&self, path: &str) -> Option<u64>;
}

/// An EPUB stored as a ZIP archive - the normal `.epub` file.
#[derive(Debug)]
pub struct ZipContainer<R> {
    // Reading an entry seeks, which needs `&mut`; the `Container` API is
    // logically read-only, hence interior mutability.
    archive: RefCell<ZipArchive<R>>,
}

impl ZipContainer<BufReader<File>> {
    pub fn open(path: &Path) -> Result<Self> {
        Self::new(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> ZipContainer<R> {
    pub fn new(reader: R) -> Result<Self> {
        let archive = ZipArchive::new(reader).map_err(convert)?;
        Ok(Self { archive: RefCell::new(archive) })
    }
}

impl<R: Read + Seek> Container for ZipContainer<R> {
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        self.archive.borrow_mut().read(path).map_err(convert)
    }

    fn size(&self, path: &str) -> Option<u64> {
        self.archive.borrow().entry(path).map(cogitata_zip::Entry::size)
    }
}

fn convert(error: ZipError) -> BookError {
    match error {
        ZipError::Io(e) => BookError::Io(e),
        ZipError::NotFound(name) => BookError::NotFound(name),
        ZipError::Unsupported(what) => BookError::Unsupported(what.to_owned()),
        other => BookError::Format(other.to_string()),
    }
}

/// An unpacked EPUB: a directory containing `META-INF/container.xml`.
#[derive(Debug)]
pub struct DirContainer {
    root: PathBuf,
}

impl DirContainer {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Map a container path to a file, refusing to leave the root.
    fn locate(&self, path: &str) -> Option<PathBuf> {
        let safe = path.split('/').all(|part| !part.is_empty() && part != ".." && part != ".");
        safe.then(|| self.root.join(path))
    }
}

impl Container for DirContainer {
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        let file = self.locate(path).ok_or_else(|| BookError::NotFound(path.to_owned()))?;
        std::fs::read(file).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => BookError::NotFound(path.to_owned()),
            _ => BookError::Io(e),
        })
    }

    fn size(&self, path: &str) -> Option<u64> {
        std::fs::metadata(self.locate(path)?).ok().map(|m| m.len())
    }
}
