//! Open a book and paint its first pages into a file, without the app.
//!
//! This is run on a device through `adb shell`, to see that the core
//! lives there: on an Android older than the app has been tried on, say.
//!
//!     draw BOOK OUT.ppm [VIEW LINE]

use std::io::Write;
use std::path::Path;
use std::time::Instant;

use cogitata::{Reading, View};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(book), Some(out)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: draw BOOK OUT.ppm [the numbers of a view]");
        std::process::exit(2);
    };
    let line = args.get(3).map_or("800 1280 1.33 0 18 1 1 0 0 0 0 0 0 1 1 0 0 0", String::as_str);
    let Some(view) = View::parse(line) else {
        eprintln!("not the numbers of a view: {line}");
        std::process::exit(2);
    };
    let (width, height) = (view.width, view.height);
    // A fault in a book is caught where the app calls the core: that it can be caught here
    // is part of what is tried.
    let caught = std::panic::catch_unwind(|| panic!("tried")).is_err();
    println!("a fault is caught: {caught}");
    let name =
        Path::new(book).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let began = Instant::now();
    let mut reading = match Reading::open(Path::new(book), &name, None, view, None, "", false) {
        Ok(reading) => reading,
        Err(refusal) => {
            println!("refused: {}", refusal.words);
            std::process::exit(1);
        }
    };
    let opened = began.elapsed();
    let mut pixels = vec![0u32; (width * height) as usize];
    let began = Instant::now();
    let painted = reading.paint(&mut pixels, width, height);
    let first = began.elapsed();
    // Three pages on, for the time of a page that is not the first.
    let mut turned = Vec::new();
    for _ in 0..3 {
        reading.act(cogitata::wire::ask::NEXT, 0.0, 0.0, 0);
        let began = Instant::now();
        reading.paint(&mut pixels, width, height);
        turned.push(began.elapsed().as_millis());
    }
    let paper = pixels[0];
    let inked = pixels.iter().filter(|pixel| **pixel != paper).count();
    println!(
        "opened in {} ms, first page painted ({painted}) in {} ms, the next three in {turned:?} ms; {} of {} points are not paper",
        opened.as_millis(),
        first.as_millis(),
        inked,
        pixels.len()
    );
    let mut file = std::fs::File::create(out).expect("the picture can be written");
    write!(file, "P6\n{width} {height}\n255\n").expect("written");
    let bytes: Vec<u8> =
        pixels.iter().flat_map(|pixel| [(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8]).collect();
    file.write_all(&bytes).expect("written");
}
