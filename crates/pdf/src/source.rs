//! Where the bytes of a PDF come from.
//!
//! A book in PDF is often tens of megabytes, most of it pictures that
//! are never looked at. Reading is therefore by position: only the
//! parts that are asked for come into memory.

use std::borrow::Cow;
use std::io;
use std::path::Path;

pub(crate) enum Source {
    /// The whole file, in memory.
    Memory(Vec<u8>),
    /// A file on disk, read piece by piece.
    #[cfg(unix)]
    Disk { file: std::fs::File, len: usize },
}

impl Source {
    pub fn open(path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        {
            let file = std::fs::File::open(path)?;
            let len = usize::try_from(file.metadata()?.len()).unwrap_or(usize::MAX);
            Ok(Source::Disk { file, len })
        }
        // Elsewhere there is no reading by position in the standard
        // library without moving a shared cursor: take the file whole.
        #[cfg(not(unix))]
        {
            std::fs::read(path).map(Source::Memory)
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Source::Memory(data) => data.len(),
            #[cfg(unix)]
            Source::Disk { len, .. } => *len,
        }
    }

    /// Up to `len` bytes from `start`; fewer at the end of the file,
    /// none beyond it or if the disk fails.
    pub fn read(&self, start: usize, len: usize) -> Cow<'_, [u8]> {
        let total = self.len();
        let start = start.min(total);
        let end = start.saturating_add(len).min(total);
        match self {
            Source::Memory(data) => Cow::Borrowed(&data[start..end]),
            #[cfg(unix)]
            Source::Disk { file, .. } => {
                use std::os::unix::fs::FileExt;
                let mut buffer = vec![0u8; end - start];
                match file.read_exact_at(&mut buffer, start as u64) {
                    Ok(()) => Cow::Owned(buffer),
                    Err(_) => Cow::Owned(Vec::new()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ranges_from_memory_and_disk() {
        let path = std::env::temp_dir().join(format!("cogitata-pdf-source-{}", std::process::id()));
        std::fs::write(&path, b"0123456789").unwrap();
        for source in [Source::Memory(b"0123456789".to_vec()), Source::open(&path).unwrap()] {
            assert_eq!(source.len(), 10);
            assert_eq!(&*source.read(2, 3), b"234");
            assert_eq!(&*source.read(8, 100), b"89", "cut at the end");
            assert_eq!(&*source.read(50, 5), b"");
        }
        std::fs::remove_file(&path).unwrap();
    }
}
