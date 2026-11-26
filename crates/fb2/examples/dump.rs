//! Print what the FB2 backend makes of a book.
//!
//! ```text
//! cargo run -p cogitata-fb2 --example dump -- book.fb2        # overview
//! cargo run -p cogitata-fb2 --example dump -- book.fb2 3      # text of chapter 3
//! ```

use cogitata_fb2::Fb2Book;
use cogitata_model::{Block, BookSource, Inline, TocEntry};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: dump <book.fb2> [chapter]")?;
    let started = std::time::Instant::now();
    let book = Fb2Book::open(&path)?;
    let opened = started.elapsed();

    if let Some(index) = args.next() {
        let chapter = book.chapter(index.parse()?)?;
        for block in &chapter.blocks {
            let Block::Paragraph(p) = block else {
                println!("--------");
                continue;
            };
            let s = &p.style;
            print!("[{:?} top={} left={} indent={}] ", s.align, s.margin_top, s.margin_left, s.text_indent);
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
        println!("links: {:?}", chapter.links);
        return Ok(());
    }

    let meta = book.metadata();
    println!("{} - {:?} [{:?}], opened in {opened:.1?}", meta.title, meta.authors, meta.language);
    let weights: Vec<u64> = (0..book.chapter_count()).map(|i| book.chapter_weight(i)).collect();
    println!("{} chapters, text bytes: {weights:?}", book.chapter_count());
    TocEntry::walk(book.toc(), &mut |depth, entry| {
        println!(
            "{}{} -> {} {:?}",
            "  ".repeat(depth + 1),
            entry.title,
            entry.target.chapter,
            entry.target.anchor
        );
    });
    Ok(())
}
