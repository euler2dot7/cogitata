//! The file's bytes, read from disk only as they are wanted: a DjVu
//! book is hundreds of pages each compressed by itself, and reading one
//! page needs only its own stretch of the file.

use std::io;
use std::path::Path;

#[derive(Debug)]
pub(crate) enum Source {
    /// Bytes already in memory (used by the tests).
    #[allow(dead_code)]
    Memory(Vec<u8>),
    Disk {
        file: std::fs::File,
        len: usize,
    },
}

impl Source {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = std::fs::File::open(path)?;
        let len = usize::try_from(file.metadata()?.len()).unwrap_or(usize::MAX);
        Ok(Source::Disk { file, len })
    }

    pub fn len(&self) -> usize {
        match self {
            Source::Memory(data) => data.len(),
            Source::Disk { len, .. } => *len,
        }
    }

    /// `len` bytes from `start`, or as many as there are.
    pub fn read(&self, start: usize, len: usize) -> Vec<u8> {
        let end = start.saturating_add(len).min(self.len());
        if start >= end {
            return Vec::new();
        }
        match self {
            Source::Memory(data) => data[start..end].to_vec(),
            Source::Disk { file, .. } => {
                let mut buffer = vec![0u8; end - start];
                match read_at(file, &mut buffer, start as u64) {
                    Ok(()) => buffer,
                    Err(_) => Vec::new(),
                }
            }
        }
    }
}

#[cfg(unix)]
fn read_at(file: &std::fs::File, buffer: &mut [u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buffer, offset)
}

#[cfg(not(unix))]
fn read_at(file: &std::fs::File, buffer: &mut [u8], offset: u64) -> io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = file.try_clone()?;
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(buffer)
}
