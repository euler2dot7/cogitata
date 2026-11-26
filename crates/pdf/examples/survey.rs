//! Read every chapter of PDF files and report how it went, without
//! printing their text.
//!
//! ```text
//! cargo run --release -p cogitata-pdf --example survey -- a.pdf b.pdf ...
//! cargo run --release -p cogitata-pdf --example survey -- --text book.pdf 3   # chapter 3 as text
//! ```
//!
//! One line per file, tab-separated: status, pages, chapters, contents
//! entries, milliseconds to open, milliseconds to read all chapters,
//! characters of text, characters that could not be decoded, pictures.

use std::time::Instant;

use cogitata_model::{Block, BookSource, Inline};
use cogitata_pdf::PdfBook;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--text") {
        let book = PdfBook::open(&args[1]).expect("open");
        let chapter = book.chapter(args.get(2).and_then(|n| n.parse().ok()).unwrap_or(0)).expect("chapter");
        for block in &chapter.blocks {
            let Block::Paragraph(paragraph) = block else { continue };
            let mut line = format!(
                "[{:?} x{:.2}] ",
                paragraph.style.align,
                paragraph
                    .inlines
                    .iter()
                    .find_map(|i| if let Inline::Text(r) = i { Some(r.style.size) } else { None })
                    .unwrap_or(1.0)
            );
            for inline in &paragraph.inlines {
                match inline {
                    Inline::Text(run) => line.push_str(&run.text),
                    Inline::Image(image) => line.push_str(&format!("<{}>", image.src)),
                    Inline::Anchor(name) => line.push_str(&format!("{{{name}}}")),
                    Inline::LineBreak => line.push_str(" / "),
                }
            }
            println!("{line}");
        }
        return;
    }
    if args.first().map(String::as_str) == Some("--fonts") {
        for path in &args[1..] {
            if let Ok(book) = PdfBook::open(path) {
                println!("{}", book.font_kinds(30).join(" "));
            }
        }
        return;
    }
    if args.first().map(String::as_str) == Some("--pieces") {
        let book = PdfBook::open(&args[1]).expect("open");
        for piece in book.page_pieces(args.get(2).and_then(|n| n.parse().ok()).unwrap_or(0)) {
            println!("{piece}");
        }
        return;
    }
    for path in &args {
        let started = Instant::now();
        let book = match PdfBook::open(path) {
            Ok(book) => book,
            Err(error) => {
                let kind = format!("{error}").split(':').next().unwrap_or("error").replace(' ', "_");
                println!("{kind}\t0\t0\t0\t0\t0\t0\t0\t0\t{path}");
                continue;
            }
        };
        let opened = started.elapsed();
        let started = Instant::now();
        let (mut characters, mut unknown, mut pictures, mut failed) = (0usize, 0usize, 0usize, 0usize);
        for index in 0..book.chapter_count() {
            let Ok(chapter) = book.chapter(index) else {
                failed += 1;
                continue;
            };
            for block in &chapter.blocks {
                let Block::Paragraph(paragraph) = block else { continue };
                for inline in &paragraph.inlines {
                    match inline {
                        Inline::Text(run) => {
                            characters += run.text.chars().count();
                            unknown += run.text.chars().filter(|ch| *ch == '\u{fffd}').count();
                        }
                        Inline::Image(image) => pictures += usize::from(book.resource(&image.src).is_ok()),
                        _ => {}
                    }
                }
            }
        }
        let mut entries = 0;
        cogitata_model::TocEntry::walk(book.toc(), &mut |_, _| entries += 1);
        let status = if failed > 0 { "chapter_failed" } else { "ok" };
        println!(
            "{status}\t{}\t{}\t{entries}\t{:.1}\t{:.1}\t{characters}\t{unknown}\t{pictures}\t{path}",
            book.page_count(),
            book.chapter_count(),
            opened.as_secs_f64() * 1e3,
            started.elapsed().as_secs_f64() * 1e3
        );
    }
}
