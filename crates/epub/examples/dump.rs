//! Print what the EPUB backend makes of a book.
//!
//! ```text
//! cargo run -p cogitata-epub --example dump -- book.epub        # overview
//! cargo run -p cogitata-epub --example dump -- book.epub 3      # text of chapter 3
//! ```

use cogitata_epub::EpubBook;
use cogitata_model::{Block, BookSource, Inline, TocEntry};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: dump <book.epub> [chapter]")?;
    let started = std::time::Instant::now();
    let book = EpubBook::open(&path)?;
    let opened = started.elapsed();

    if let Some(index) = args.next() {
        let chapter = book.chapter(index.parse()?)?;
        for block in &chapter.blocks {
            match block {
                Block::Rule => println!("--------"),
                Block::Paragraph(p) => {
                    let s = &p.style;
                    print!(
                        "[{:?} top={} left={} indent={}] ",
                        s.align, s.margin_top, s.margin_left, s.text_indent
                    );
                    for inline in &p.inlines {
                        match inline {
                            Inline::Text(run) if run.link.is_some() => print!("[{}]", run.text),
                            Inline::Text(run) => print!("{}", run.text),
                            Inline::Image(image) => print!("<img {}>", image.src),
                            Inline::Anchor(id) => print!("{{#{id}}}"),
                            Inline::LineBreak => print!(" / "),
                        }
                    }
                    println!();
                }
            }
        }
        println!("links: {:?}", chapter.links);
        return Ok(());
    }

    let meta = book.metadata();
    println!("title:    {}", meta.title);
    println!("authors:  {}", meta.authors.join(", "));
    println!("language: {}", meta.language.as_deref().unwrap_or("-"));
    println!("opened in {opened:?}; {} chapters", book.chapter_count());
    println!("contents:");
    TocEntry::walk(book.toc(), &mut |depth, entry| {
        let anchor = entry.target.anchor.as_deref().map(|a| format!("#{a}")).unwrap_or_default();
        println!("  {}{}  -> {}{anchor}", "  ".repeat(depth), entry.title, entry.target.chapter);
    });

    let started = std::time::Instant::now();
    let (mut blocks, mut chars, mut images) = (0usize, 0usize, 0usize);
    for index in 0..book.chapter_count() {
        let chapter = book.chapter(index)?;
        blocks += chapter.blocks.len();
        for block in &chapter.blocks {
            if let Block::Paragraph(p) = block {
                for inline in &p.inlines {
                    match inline {
                        Inline::Text(run) => chars += run.text.chars().count(),
                        Inline::Image(_) => images += 1,
                        _ => {}
                    }
                }
            }
        }
    }
    println!(
        "all chapters parsed in {:?}: {blocks} blocks, {chars} characters, {images} images",
        started.elapsed()
    );
    Ok(())
}
