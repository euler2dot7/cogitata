//! Draw one page with the built-in renderer: `draw FILE PAGE WIDTH OUT.ppm`.
//! With `--time`, draw the page and say how long it took.

use cogitata_model::BookSource;
use std::rc::Rc;

use cogitata_pdf::{FontRequest, JpegDecoder, Native, PageRenderer, PdfBook, Pixels, SubstituteFonts};

struct Jpeg;

impl JpegDecoder for Jpeg {
    fn decode(&self, jpeg: &[u8]) -> Option<Pixels> {
        let (width, height, channels, data) = cogitata_render::decode_jpeg(jpeg)?;
        Some(Pixels { width, height, channels, data })
    }

    fn decode_at_least(&self, jpeg: &[u8], width: u32, height: u32) -> Option<Pixels> {
        let (width, height, channels, data) = cogitata_render::decode_jpeg_at_least(jpeg, width, height)?;
        Some(Pixels { width, height, channels, data })
    }
}

/// The system's Noto fonts, for fonts a file does not carry.
struct Noto;

impl SubstituteFonts for Noto {
    fn font(&self, wanted: &FontRequest<'_>) -> Option<Rc<[u8]>> {
        let family = match (wanted.monospace, wanted.serif) {
            (true, _) => "SansMono",
            (false, true) => "Serif",
            (false, false) => "Sans",
        };
        let style = match (wanted.bold, wanted.italic && !wanted.monospace) {
            (false, false) => "Regular",
            (true, false) => "Bold",
            (false, true) => "Italic",
            (true, true) => "BoldItalic",
        };
        std::fs::read(format!("/usr/share/fonts/noto/Noto{family}-{style}.ttf")).ok().map(Rc::from)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, page, width, out] = &args[..] else {
        eprintln!("usage: draw FILE PAGE WIDTH OUT.ppm");
        std::process::exit(2);
    };
    let book = PdfBook::open(file).expect("open");
    let page: usize = page.parse::<usize>().expect("page").saturating_sub(1);
    let width: u32 = width.parse().expect("width");
    let (w, h) = book.page_size(page).expect("page size");
    let height = (width as f32 * h / w).round() as u32;
    let started = std::time::Instant::now();
    let ppm = Native::new()
        .with_jpeg(Box::new(Jpeg))
        .with_fonts(Box::new(Noto))
        .render(&book, page, width, height)
        .expect("render");
    eprintln!("{} pages, page {} at {width}x{height}: {:?}", book.page_count(), page + 1, started.elapsed());
    let _ = book.metadata();
    std::fs::write(out, ppm).expect("write");
}
