//! BZZ: the general-purpose compression of a DjVu file's text, bookmarks
//! and page list.
//!
//! Like bzip2: the data is cut into blocks, each block is sorted so
//! that like follows like (the Burrows-Wheeler transform), and what
//! comes out - long runs of few distinct bytes - is coded as positions
//! in a list of recently used bytes, with the ZP coder.

use crate::zp::{Context, Decoder};

/// Refuse blocks larger than this (the format's own limit is 4 MB).
const MAX_BLOCK: usize = 8 * 1024 * 1024;
/// Decompress no more than about this much: a few bytes can stand for a
/// great many, and no page has nearly so much text.
const MAX_OUTPUT: usize = 64 * 1024 * 1024;
/// How many of the list's first places keep a count of their use.
const COUNTED: usize = 4;

/// Decompress; damaged data gives what could be read of it.
pub(crate) fn decode(data: &[u8]) -> Vec<u8> {
    let mut decoder = Decoder::new(data);
    let mut contexts = [0 as Context; 300];
    let mut out = Vec::new();
    while let Some(block) = decode_block(&mut decoder, &mut contexts) {
        out.extend(block);
        if decoder.exhausted() || out.len() >= MAX_OUTPUT {
            break;
        }
    }
    out
}

/// A number of `bits` bits, most significant first, each decided in a
/// context of its own (those of the numbers already read).
fn number(decoder: &mut Decoder<'_>, contexts: &mut [Context], bits: u32) -> usize {
    let mut n = 1usize;
    while n < 1 << bits {
        n = n << 1 | usize::from(decoder.decode(&mut contexts[n - 1]));
    }
    n - (1 << bits)
}

#[allow(clippy::needless_range_loop)] // the position itself is wanted, for the marker
fn decode_block(decoder: &mut Decoder<'_>, contexts: &mut [Context; 300]) -> Option<Vec<u8>> {
    // The block's length: 24 bits without context. None ends the data.
    let mut size = 1usize;
    while size < 1 << 24 {
        size = size << 1 | usize::from(decoder.raw());
    }
    let size = size - (1 << 24);
    if size == 0 || size > MAX_BLOCK {
        return None;
    }
    // How quickly the counts of use forget.
    let mut speed = 0;
    if decoder.raw() {
        speed += 1;
        if decoder.raw() {
            speed += 1;
        }
    }
    // The list of bytes, most recently used first; counts for its head.
    let mut list: [u8; 256] = std::array::from_fn(|byte| byte as u8);
    let mut counts = [0u32; COUNTED];
    let mut gain = 4u32;
    let mut place = 3usize;
    let mut marker = None;
    let mut data = vec![0u8; size];
    for index in 0..size {
        if decoder.exhausted() {
            return None;
        }
        // Which place of the list: 0 and 1 are asked for directly (in a
        // context chosen by the last place), the rest by size class.
        let near = place.min(2);
        place = if decoder.decode(&mut contexts[near]) {
            0
        } else if decoder.decode(&mut contexts[3 + near]) {
            1
        } else {
            // Classes of 2, 4, 8... 128 places; each class has a
            // context for "is it this one" and a tree for which.
            let mut found = None;
            let mut at = 6;
            for bits in 1..=7u32 {
                if decoder.decode(&mut contexts[at]) {
                    found = Some((1 << bits) + number(decoder, &mut contexts[at + 1..], bits));
                    break;
                }
                at += 1 << bits;
            }
            match found {
                Some(place) => place,
                // None of them: the mark of where the sorted block
                // began.
                None => {
                    place = 256;
                    marker = Some(index);
                    continue;
                }
            }
        };
        let byte = list[place];
        data[index] = byte;
        // Move the byte towards the front: past the uncounted places,
        // then past counted ones used less.
        gain += gain >> speed;
        if gain > 0x1000_0000 {
            gain >>= 24;
            counts.iter_mut().for_each(|count| *count >>= 24);
        }
        let count = gain + counts.get(place).copied().unwrap_or(0);
        let mut k = place;
        while k >= COUNTED {
            list[k] = list[k - 1];
            k -= 1;
        }
        while k > 0 && count >= counts[k - 1] {
            list[k] = list[k - 1];
            counts[k] = counts[k - 1];
            k -= 1;
        }
        list[k] = byte;
        counts[k] = count;
    }
    unsort(data, marker?)
}

/// Undo the sorting: from the last column of the sorted block (with the
/// marker where the original's end was) back to the original.
fn unsort(mut data: Vec<u8>, marker: usize) -> Option<Vec<u8>> {
    let size = data.len();
    if marker < 1 || marker >= size {
        return None;
    }
    // For each position: its byte, and how many of that byte came before.
    let mut seen = [0u32; 256];
    let mut links = vec![0u32; size];
    for index in (0..size).filter(|&index| index != marker) {
        let byte = usize::from(data[index]);
        links[index] = (byte as u32) << 24 | seen[byte] & 0x00ff_ffff;
        seen[byte] += 1;
    }
    // Where each byte's run starts in the sorted first column (the
    // marker sorts before everything).
    let mut starts = [0u32; 256];
    let mut next = 1u32;
    for (start, count) in starts.iter_mut().zip(seen) {
        *start = next;
        next += count;
    }
    // Walk the links backwards from the end.
    let mut at = 0usize;
    let mut last = size - 1;
    while last > 0 {
        let link = *links.get(at)?;
        let byte = (link >> 24) as usize;
        last -= 1;
        data[last] = byte as u8;
        at = (starts[byte] + (link & 0x00ff_ffff)) as usize;
    }
    if at != marker {
        return None;
    }
    data.truncate(size - 1);
    Some(data)
}
