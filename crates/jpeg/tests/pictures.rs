//! Whole files, as a JPEG program writes them (the files in `data` were
//! made with libjpeg's `cjpeg` from one small picture), decoded small
//! and held against the same file decoded whole and averaged down.

use cogitata_jpeg::{decode_at_least, size, Picture};

const COLOUR_420: &[u8] = include_bytes!("data/colour_420.jpg");
const COLOUR_422: &[u8] = include_bytes!("data/colour_422.jpg");
const COLOUR_444: &[u8] = include_bytes!("data/colour_444.jpg");
const GREY: &[u8] = include_bytes!("data/grey.jpg");
const RESTART_ROWS: &[u8] = include_bytes!("data/restart_rows.jpg");
const RESTART_BLOCKS: &[u8] = include_bytes!("data/restart_blocks.jpg");
const PROGRESSIVE: &[u8] = include_bytes!("data/progressive.jpg");
const RGB: &[u8] = include_bytes!("data/rgb.jpg");

const WIDTH: u32 = 97;
const HEIGHT: u32 = 61;

/// The file decoded whole by another decoder, every `by` x `by` pixels
/// averaged into one (fewer at the right and bottom edges).
fn averaged(jpeg: &[u8], by: u32, channels: u8) -> Picture {
    let whole = image::load_from_memory(jpeg).unwrap().to_rgb8();
    let (width, height) = (whole.width().div_ceil(by), whole.height().div_ceil(by));
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let mut sums = [0u32; 3];
            let mut count = 0;
            for row in y * by..((y + 1) * by).min(whole.height()) {
                for column in x * by..((x + 1) * by).min(whole.width()) {
                    let pixel = whole.get_pixel(column, row).0;
                    sums.iter_mut().zip(pixel).for_each(|(sum, value)| *sum += u32::from(value));
                    count += 1;
                }
            }
            let pixel = sums.map(|sum| ((sum + count / 2) / count) as u8);
            data.extend(&pixel[..usize::from(channels)]);
        }
    }
    Picture { width, height, channels, data }
}

/// How far two pictures of one size are apart: the mean difference of
/// their bytes, and the share of bytes more than 24 apart.
fn apart(a: &Picture, b: &Picture) -> (f32, f32) {
    assert_eq!((a.width, a.height, a.channels), (b.width, b.height, b.channels));
    assert_eq!(a.data.len(), (a.width * a.height) as usize * usize::from(a.channels));
    assert_eq!(a.data.len(), b.data.len());
    let differences = a.data.iter().zip(&b.data).map(|(&x, &y)| x.abs_diff(y));
    let total: u32 = differences.clone().map(u32::from).sum();
    let far = differences.filter(|&difference| difference > 24).count();
    (total as f32 / a.data.len() as f32, far as f32 / a.data.len() as f32)
}

#[test]
fn every_way_of_storing_a_picture_decodes_to_the_picture_made_smaller() {
    let files = [
        ("colour at half its resolution both ways", COLOUR_420, 3),
        ("colour at half its resolution across", COLOUR_422, 3),
        ("colour in full", COLOUR_444, 3),
        ("grey", GREY, 1),
        ("restarting at every row of units", RESTART_ROWS, 3),
        ("restarting every three units, with codes of its own", RESTART_BLOCKS, 3),
        ("red, green and blue as they are", RGB, 3),
    ];
    for (what, jpeg, channels) in files {
        assert_eq!(size(jpeg), Some((WIDTH, HEIGHT)), "{what}");
        for by in [2u32, 4, 8] {
            // Asked for exactly the size that reduction gives.
            let small = decode_at_least(jpeg, WIDTH.div_ceil(by), HEIGHT.div_ceil(by)).unwrap();
            assert_eq!((small.width, small.height), (WIDTH.div_ceil(by), HEIGHT.div_ceil(by)), "{what}");
            let (mean, far) = apart(&small, &averaged(jpeg, by, channels));
            // (At half size, colour stored at half the resolution is
            // not made finer than it was stored: a little further off
            // at the edges of colours in so small and sharp a picture.)
            let coarse_colour = by == 2 && jpeg.len() != COLOUR_444.len() && channels == 3 && jpeg != RGB;
            let (most, most_far) = if coarse_colour { (4.5, 0.03) } else { (3.0, 0.005) };
            assert!(
                mean < most && far < most_far,
                "{what}, 1/{by}: {mean} apart on average, {far} far apart"
            );
        }
    }
}

#[test]
fn the_reduction_is_the_most_that_still_gives_the_size_asked_for() {
    let size_for = |width, height| decode_at_least(COLOUR_420, width, height).map(|p| (p.width, p.height));
    assert_eq!(size_for(1, 1), Some((13, 8)), "an eighth");
    assert_eq!(size_for(13, 8), Some((13, 8)));
    assert_eq!(size_for(14, 8), Some((25, 16)), "a quarter, for one pixel more");
    assert_eq!(size_for(13, 9), Some((25, 16)));
    assert_eq!(size_for(26, 3), Some((49, 31)), "a half");
    assert_eq!(size_for(49, 31), Some((49, 31)));
    assert_eq!(size_for(50, 31), None, "more than a half: decode it whole");
    assert_eq!(size_for(97, 61), None);
}

#[test]
fn what_is_not_a_plain_jpeg_is_left_to_another_decoder() {
    assert_eq!(size(PROGRESSIVE), Some((WIDTH, HEIGHT)), "its size can be told");
    assert!(decode_at_least(PROGRESSIVE, 1, 1).is_none(), "progressive");
    assert!(decode_at_least(b"", 1, 1).is_none());
    assert!(decode_at_least(b"\x89PNG\r\n\x1a\n", 1, 1).is_none());
    assert!(size(b"not a picture").is_none());
}

#[test]
fn damaged_files_are_refused_or_decoded_as_far_as_they_go_but_never_crash() {
    // Cut short anywhere: headers alone are not a picture; a scan cut
    // short is the picture as far as it goes (the rest grey), or refused.
    for end in 0..COLOUR_420.len() {
        if let Some(picture) = decode_at_least(&COLOUR_420[..end], 1, 1) {
            assert_eq!(picture.data.len(), (picture.width * picture.height * 3) as usize, "cut at {end}");
        }
    }
    // Every byte spoiled in turn, in a file of each kind.
    for jpeg in [COLOUR_420, GREY, RESTART_BLOCKS] {
        for at in 0..jpeg.len() {
            for spoiled in [0x00u8, 0xff, jpeg[at] ^ 0x55] {
                let mut copy = jpeg.to_vec();
                copy[at] = spoiled;
                if let Some(picture) = decode_at_least(&copy, 20, 10) {
                    let bytes = (picture.width * picture.height) as usize * usize::from(picture.channels);
                    assert_eq!(picture.data.len(), bytes, "byte {at} made {spoiled}");
                }
            }
        }
    }
}
