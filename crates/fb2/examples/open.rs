//! Open a book and wait: `open book.fb2 [seconds]`. For looking at the
//! memory the backend holds once a book is open.

use cogitata_fb2::Fb2Book;
use cogitata_model::BookSource;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: open <book.fb2> [seconds]")?;
    let book = Fb2Book::open(&path)?;
    let first = book.chapter(0)?;
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = |name: &str| status.lines().find(|l| l.starts_with(name)).unwrap_or("").to_owned();
    println!(
        "{} chapters, {} blocks in the first; {}; {}",
        book.chapter_count(),
        first.blocks.len(),
        line("VmRSS"),
        line("VmHWM")
    );
    std::thread::sleep(std::time::Duration::from_secs(args.next().and_then(|s| s.parse().ok()).unwrap_or(0)));
    Ok(())
}
