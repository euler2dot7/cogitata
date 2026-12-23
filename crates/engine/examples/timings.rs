//! Measure the reading pipeline on a real book.
//!
//! ```text
//! cargo run --release -p cogitata-engine --example timings -- book.epub
//! ```
//!
//! Prints how long it takes to open the book, to load and lay out every
//! chapter, and to paint pages, plus the peak memory of the process.

use std::rc::Rc;
use std::time::{Duration, Instant};

use cogitata_engine::{Session, ViewSettings};
use cogitata_epub::EpubBook;
use cogitata_fonts::{FontBackend, FontNames, FontSet};
use cogitata_render::Canvas;

const SIZE: (u32, u32) = (820, 1040);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: timings <book.epub>")?;

    let started = Instant::now();
    let book = EpubBook::open(&path)?;
    let fonts: Rc<dyn FontBackend> = Rc::new(FontSet::system(FontNames::default()));
    let opened = started.elapsed();
    let language = cogitata_model::BookSource::metadata(&book).language.clone().unwrap_or_default();
    let mut session = Session::open(Box::new(book), fonts, ViewSettings::default(), SIZE, None);
    if let Some(hyphenator) = cogitata_hyphen::SyllableHyphenator::for_language(&language) {
        session = session.with_hyphenator(Box::new(hyphenator));
    }
    let first_page_ready = started.elapsed();

    let mut pixels = vec![0u32; (SIZE.0 * SIZE.1) as usize];
    let mut canvas = Canvas::new(&mut pixels, SIZE.0, SIZE.1).ok_or("canvas")?;
    let paint_started = Instant::now();
    session.paint(&mut canvas);
    let first_paint = paint_started.elapsed();

    // Walk the whole book: every chapter is loaded and laid out once.
    let mut chapters: Vec<(usize, usize, Duration)> = Vec::new();
    let mut pages = 0usize;
    let mut paint_total = Duration::ZERO;
    let mut paint_max = Duration::ZERO;
    loop {
        let info = session.page_info();
        pages += info.page_count;
        // Paint up to five pages of each chapter.
        for _ in 0..info.page_count.min(5) {
            let t = Instant::now();
            session.paint(&mut canvas);
            let elapsed = t.elapsed();
            paint_total += elapsed;
            paint_max = paint_max.max(elapsed);
            session.next_page();
        }
        let chapter = session.page_info().chapter;
        let t = Instant::now();
        if chapter == info.chapter && !session.next_chapter() {
            break;
        }
        // If the paint loop already crossed into the next chapter, time a
        // font-size change instead (a pure re-layout of that chapter).
        let elapsed = if chapter == info.chapter { t.elapsed() } else { relayout(&mut session) };
        chapters.push((session.page_info().chapter, session.page_info().page_count, elapsed));
    }
    let painted = chapters.len().max(1) * 5;

    let relayout_time = relayout(&mut session);
    // (The re-layout has made all the pages to be counted anew.)
    let count_started = Instant::now();
    let mut count_slowest = Duration::ZERO;
    loop {
        let t = Instant::now();
        if !session.count_pages() {
            break;
        }
        count_slowest = count_slowest.max(t.elapsed());
    }
    let count_time = count_started.elapsed();
    chapters.sort_by_key(|&(_, _, time)| std::cmp::Reverse(time));
    let total: Duration = chapters.iter().map(|&(_, _, time)| time).sum();

    println!("open book + fonts:        {opened:>10.2?}");
    println!("first page ready:         {first_page_ready:>10.2?}");
    println!("first paint (cold cache): {first_paint:>10.2?}");
    println!("chapters: {}, pages: {pages}", chapters.len() + 1);
    println!("load + layout, all:       {total:>10.2?}");
    if let Some(&(chapter, page_count, time)) = chapters.first() {
        println!("load + layout, slowest:   {time:>10.2?}  (chapter {}, {page_count} pages)", chapter + 1);
    }
    println!("re-layout (font change):  {relayout_time:>10.2?}  (last chapter)");
    println!("count all pages:          {count_time:>10.2?}  (slowest chapter {count_slowest:.2?})");
    println!("paint, average:           {:>10.2?}", paint_total / painted as u32);
    println!("paint, slowest:           {paint_max:>10.2?}");
    if let Some(peak) = peak_memory_kb() {
        println!("peak memory:              {:>7.1} MB", peak as f64 / 1024.0);
    }
    Ok(())
}

fn relayout(session: &mut Session) -> Duration {
    let px = session.settings().font_px;
    let t = Instant::now();
    session.set_font_px(px + 1.0);
    let elapsed = t.elapsed();
    session.set_font_px(px);
    elapsed
}

/// Peak resident set size of this process (Linux).
fn peak_memory_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:")?.trim().strip_suffix("kB")?.trim().parse().ok())
}
