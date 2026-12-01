//! Decode a JBIG2 picture taken out of a PDF: `jbig2 GLOBALS PAGE OUT.pbm`.
//! `GLOBALS` is the stream the pages share, or `-` if there is none;
//! `PAGE` is the stream of one page. With `--time` as a fourth word,
//! decode it several times and say how long the fastest took.
//!
//! The result is a PBM file, to compare with what another decoder
//! makes of the same streams (`jbig2dec -e -o OUT.pbm GLOBALS PAGE`).

use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (globals, page, out) = match &args[..] {
        [globals, page, out] | [globals, page, out, _] => (globals, page, out),
        _ => {
            eprintln!("usage: jbig2 GLOBALS|- PAGE OUT.pbm [--time]");
            std::process::exit(2);
        }
    };
    let globals = if globals == "-" { Vec::new() } else { std::fs::read(globals).expect("read globals") };
    let page = std::fs::read(page).expect("read page");
    if args.len() == 4 {
        let fastest = (0..5)
            .map(|_| {
                let start = Instant::now();
                std::hint::black_box(cogitata_pdf::decode_jbig2(&globals, &page));
                start.elapsed()
            })
            .min()
            .unwrap_or_default();
        println!("{:.1} ms", fastest.as_secs_f64() * 1000.0);
    }
    let Some((width, height, rows)) = cogitata_pdf::decode_jbig2(&globals, &page) else {
        eprintln!("no page in the data");
        std::process::exit(1);
    };
    let mut file = format!("P4\n{width} {height}\n").into_bytes();
    file.extend(rows);
    std::fs::write(out, file).expect("write");
}
