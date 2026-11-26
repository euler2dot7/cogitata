//! Print a fingerprint of everything the FB2 backend makes of a book:
//! `digest book.fb2`. Two versions of the backend that print the same
//! read the book alike. Also says how long opening took.

use cogitata_fb2::Fb2Book;
use cogitata_model::{pack, Block, BookSource, Inline, TocEntry};

fn hash(bytes: &[u8], seed: u64) -> u64 {
    bytes.iter().fold(seed, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: digest <book.fb2>")?;
    let started = std::time::Instant::now();
    let book = Fb2Book::open(&path)?;
    let opened = started.elapsed();
    let mut all = 0xcbf2_9ce4_8422_2325u64;
    let mut images = Vec::new();
    for index in 0..book.chapter_count() {
        let chapter = book.chapter(index)?;
        all = hash(&pack::pack(&chapter), all);
        all = hash(&book.chapter_weight(index).to_le_bytes(), all);
        for block in &chapter.blocks {
            if let Block::Paragraph(paragraph) = block {
                for inline in &paragraph.inlines {
                    if let Inline::Image(image) = inline {
                        images.push(image.src.to_string());
                    }
                }
            }
        }
    }
    TocEntry::walk(book.toc(), &mut |depth, entry| {
        all = hash(format!("{depth}|{}|{:?}", entry.title, entry.target).as_bytes(), all);
    });
    let meta = book.metadata();
    all = hash(format!("{meta:?}").as_bytes(), all);
    let read = std::time::Instant::now();
    let mut bytes = 0;
    for src in &images {
        match book.resource(src) {
            Ok(data) => {
                bytes += data.len();
                all = hash(&data, all);
            }
            Err(_) => all = hash(b"missing", all),
        }
    }
    println!("{all:016x} chapters {} images {} ({bytes} bytes)", book.chapter_count(), images.len());
    eprintln!("opened in {opened:?}; images read in {:?}", read.elapsed());
    Ok(())
}
