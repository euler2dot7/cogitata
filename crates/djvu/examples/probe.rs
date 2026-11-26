//! Draw a page of a DjVu file: `probe FILE PAGE WIDTH OUT.ppm` (pages
//! count from 1), and say how long it took and how many words of text
//! the page has.

use cogitata_model::BookSource;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, page, width, out] = &args[..] else {
        eprintln!("usage: probe FILE PAGE WIDTH OUT.ppm");
        std::process::exit(2);
    };
    let book = cogitata_djvu::DjvuBook::open(file).expect("open");
    let pages = book.pages().expect("pages");
    let page: usize = page.parse::<usize>().expect("page").saturating_sub(1);
    let width: u32 = width.parse().expect("width");
    let (w, h) = pages.page_size(page).expect("page size");
    let height = (width as f32 * h / w).round() as u32;
    let started = std::time::Instant::now();
    let pixels = pages.draw_page(page, width, height).expect("draw");
    let took = started.elapsed();
    let words = pages.page_text(page);
    eprintln!(
        "{} pages, {} contents entries; page {} at {width}x{height}: {took:?}; {} words",
        pages.page_count(),
        book.toc().len(),
        page + 1,
        words.len()
    );
    let mut file = format!("P6\n{width} {height}\n255\n").into_bytes();
    file.extend(pixels);
    std::fs::write(out, file).expect("write");
}
