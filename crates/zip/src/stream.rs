//! Reading one entry of an archive in parts, from any place in it.
//!
//! [`crate::ZipArchive::read`] gives an entry whole, which for a large
//! one is a large piece of memory. [`EntryStream`] gives any part of it
//! on request and keeps little: a deflate stream can only be inflated
//! from its start, so the stream remembers its state at intervals as it
//! goes (*checkpoints*) and a later request starts from the nearest one
//! behind it instead of from the beginning. Reading onwards from where
//! the last request ended costs nothing extra.
//!
//! What it keeps is about 100 KB to work in, and about 45 KB for each
//! checkpoint: one for every megabyte of the entry gone through, and
//! never more than [`MOST_CHECKPOINTS`] of them - past that every other
//! one is let go, and they are made half as often.
//!
//! Parts are not checked against the entry's CRC-32, which covers only
//! the whole.

use std::io::{Read, Seek, SeekFrom};

use miniz_oxide::inflate::core::inflate_flags::TINFL_FLAG_HAS_MORE_INPUT;
use miniz_oxide::inflate::core::{decompress, DecompressorOxide, TINFL_LZ_DICT_SIZE};
use miniz_oxide::inflate::TINFLStatus;

use crate::ZipError;

/// A deflate stream being inflated, a step at a time. It can be cloned
/// in mid-stream, and the clone carries on from the same place.
#[derive(Clone)]
pub struct Inflater {
    core: Box<DecompressorOxide>,
    /// The last 32 KB of output, which later data refers back to.
    window: Box<[u8]>,
    /// Where in the window the next output goes.
    at: usize,
    done: bool,
}

impl std::fmt::Debug for Inflater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inflater").field("done", &self.done).finish_non_exhaustive()
    }
}

impl Default for Inflater {
    fn default() -> Self {
        Self {
            core: Box::default(),
            window: vec![0; TINFL_LZ_DICT_SIZE].into_boxed_slice(),
            at: 0,
            done: false,
        }
    }
}

impl Inflater {
    /// Whether the end of the stream was reached.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Inflate some of `input` (`more`: further input exists beyond it)
    /// and append what comes out - at most 32 KB - to `out`. Returns how
    /// many bytes of input were used and how many were appended.
    pub fn step(&mut self, input: &[u8], more: bool, out: &mut Vec<u8>) -> Result<(usize, usize), ZipError> {
        if self.done {
            return Ok((0, 0));
        }
        let flags = if more { TINFL_FLAG_HAS_MORE_INPUT } else { 0 };
        let (status, used, made) = decompress(&mut self.core, input, &mut self.window, self.at, flags);
        out.extend_from_slice(&self.window[self.at..self.at + made]);
        self.at = (self.at + made) & (TINFL_LZ_DICT_SIZE - 1);
        match status {
            TINFLStatus::Done => self.done = true,
            TINFLStatus::HasMoreOutput => {}
            // Wanting input that does not exist: the data is cut short.
            TINFLStatus::NeedsMoreInput if more || used > 0 || made > 0 => {}
            _ => return Err(ZipError::Corrupt("deflate data".to_owned())),
        }
        Ok((used, made))
    }
}

/// Where inflating stands: the state, and how far it has come.
#[derive(Clone)]
struct Place {
    inflater: Inflater,
    /// Compressed bytes used so far.
    taken: u64,
    /// Bytes of the entry made so far.
    made: u64,
}

/// A state to start again from is remembered every so many bytes of
/// the entry, to begin with. Each takes about 45 KB.
const CHECKPOINT_EVERY: u64 = 1 << 20;
/// No more states than this are remembered (about 3 MB of them).
pub const MOST_CHECKPOINTS: usize = 64;
/// Compressed data is read from the archive this much at a time.
const INPUT_BYTES: usize = 32 * 1024;

/// One entry of an archive, readable in parts. Made by
/// [`crate::ZipArchive::into_stream`].
pub struct EntryStream<R> {
    reader: R,
    /// Where the entry's data begins in the archive.
    data: u64,
    compressed: u64,
    size: u64,
    deflated: bool,
    place: Place,
    /// The bytes last made: they end at `place.made`.
    block: Vec<u8>,
    /// Earlier places, in order.
    checkpoints: Vec<Place>,
    /// How far apart they are made now, and how many there may be.
    every: u64,
    most: usize,
    /// Compressed bytes read ahead, and where in the entry's data they
    /// begin.
    input: Vec<u8>,
    input_at: u64,
}

impl<R> std::fmt::Debug for EntryStream<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntryStream")
            .field("size", &self.size)
            .field("checkpoints", &self.checkpoints.len())
            .finish_non_exhaustive()
    }
}

impl<R: Read + Seek> EntryStream<R> {
    pub(crate) fn new(reader: R, data: u64, compressed: u64, size: u64, deflated: bool) -> Self {
        Self {
            reader,
            data,
            compressed,
            size,
            deflated,
            place: Place { inflater: Inflater::default(), taken: 0, made: 0 },
            block: Vec::new(),
            checkpoints: Vec::new(),
            every: CHECKPOINT_EVERY,
            most: MOST_CHECKPOINTS,
            input: Vec::new(),
            input_at: 0,
        }
    }

    /// The size of the entry, unpacked.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Append to `out` bytes of the entry from offset `at`: at least
    /// one, unless `at` is at or past the end, and at most `max`.
    /// Returns how many.
    pub fn read_at(&mut self, at: u64, out: &mut Vec<u8>, max: usize) -> Result<usize, ZipError> {
        // A stored entry is no longer than its data, whatever it says.
        let size = if self.deflated { self.size } else { self.size.min(self.compressed) };
        if at >= size || max == 0 {
            return Ok(0);
        }
        if !self.deflated {
            let count = max.min((size - at) as usize);
            let from = out.len();
            out.resize(from + count, 0);
            self.reader.seek(SeekFrom::Start(self.data + at))?;
            self.reader.read_exact(&mut out[from..])?;
            return Ok(count);
        }
        self.start_before(at);
        loop {
            let block_start = self.place.made - self.block.len() as u64;
            if at < self.place.made {
                let from = (at - block_start) as usize;
                // (Nor is a deflated one longer than it says.)
                let count = max.min(self.block.len() - from).min((size - at) as usize);
                out.extend_from_slice(&self.block[from..from + count]);
                return Ok(count);
            }
            if self.place.inflater.is_done() {
                return Ok(0);
            }
            self.step()?;
        }
    }

    /// For tests: how many places are remembered, and the span of the
    /// entry that was inflated last.
    #[cfg(test)]
    pub(crate) fn remember_at_most(&mut self, most: usize) {
        self.most = most;
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> (usize, std::ops::Range<u64>) {
        (self.checkpoints.len(), self.place.made - self.block.len() as u64..self.place.made)
    }

    /// Put the place of inflating at or before `at`, as near as can be:
    /// where it stands, if that will do, or the last checkpoint behind
    /// `at`, or the start.
    fn start_before(&mut self, at: u64) {
        let block_start = self.place.made - self.block.len() as u64;
        let behind = self.checkpoints.iter().rev().find(|place| place.made <= at);
        let standing = (block_start <= at).then_some(self.place.made);
        match (standing, behind) {
            // Standing behind `at`, and no checkpoint is nearer to it.
            (Some(made), nearer) if nearer.is_none_or(|place| place.made <= made) => {}
            (_, Some(place)) => {
                self.place = place.clone();
                self.block.clear();
            }
            (_, None) => {
                self.place = Place { inflater: Inflater::default(), taken: 0, made: 0 };
                self.block.clear();
            }
        }
    }

    /// Inflate the next block.
    fn step(&mut self) -> Result<(), ZipError> {
        let outcome = self.try_step();
        if outcome.is_err() {
            // The attempt left the inflater, its output and the bytes
            // read ahead in the middle of things: none of it is to be
            // gone on from. The next request starts from a checkpoint,
            // or from the beginning, and meets the damage again if it
            // goes that far.
            self.place = Place { inflater: Inflater::default(), taken: 0, made: 0 };
            self.block.clear();
            self.input.clear();
            self.input_at = 0;
        }
        outcome
    }

    fn try_step(&mut self) -> Result<(), ZipError> {
        // Remember this place, if it is new ground far enough on.
        let last = self.checkpoints.last().map_or(0, |place| place.made);
        if self.place.made >= last + self.every {
            self.checkpoints.push(self.place.clone());
            if self.checkpoints.len() > self.most {
                // Too many: every other one goes, and they are made
                // half as often from here on.
                let mut keep = false;
                self.checkpoints.retain(|_| {
                    keep = !keep;
                    keep
                });
                self.every *= 2;
            }
        }
        let taken = self.place.taken;
        let ahead = (self.input_at..self.input_at + self.input.len() as u64).contains(&taken);
        if !ahead && taken < self.compressed {
            let count = INPUT_BYTES.min((self.compressed - taken) as usize);
            self.input.resize(count, 0);
            self.reader.seek(SeekFrom::Start(self.data + taken))?;
            self.reader.read_exact(&mut self.input)?;
            self.input_at = taken;
        }
        let input = match taken.checked_sub(self.input_at) {
            Some(from) if (from as usize) <= self.input.len() && taken < self.compressed => {
                &self.input[from as usize..]
            }
            _ => &[][..],
        };
        let more = self.input_at + (self.input.len() as u64) < self.compressed && !input.is_empty();
        self.block.clear();
        let (used, made) = self.place.inflater.step(input, more, &mut self.block)?;
        self.place.taken += used as u64;
        self.place.made += made as u64;
        Ok(())
    }
}
