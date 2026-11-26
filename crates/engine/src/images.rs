use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use cogitata_layout::ImageSizes;
use cogitata_model::BookSource;
use cogitata_render::Bitmap;

/// Decoded bitmaps kept in memory at most (a few full-page images).
const BITMAP_BUDGET_BYTES: usize = 48 * 1024 * 1024;

/// Natural size per image key; `None` for images that cannot be read.
type SizeCache = HashMap<Box<str>, Option<(u32, u32)>>;

struct Cached {
    src: Box<str>,
    bitmap: Rc<Bitmap>,
}

/// Image sizes and decoded bitmaps of the open book.
///
/// Sizes are tiny and kept for the whole session, so re-layout after a font
/// size change never touches the book file. Bitmaps are large and kept in a
/// least-recently-used list under a fixed byte budget.
#[derive(Default)]
pub(crate) struct ImageStore {
    sizes: RefCell<SizeCache>,
    /// Most recently used last.
    bitmaps: Vec<Cached>,
    bytes: usize,
}

impl ImageStore {
    fn size(&self, book: &dyn BookSource, src: &str) -> Option<(u32, u32)> {
        if let Some(&known) = self.sizes.borrow().get(src) {
            return known;
        }
        // Ask the book first: it may know without unpacking the image.
        let size = book.image_size(src).or_else(|| read_size(book, src));
        self.sizes.borrow_mut().insert(src.into(), size);
        size
    }

    /// The image scaled to `width` x `height`, decoding it if necessary.
    pub fn bitmap(
        &mut self,
        book: &dyn BookSource,
        src: &str,
        width: u32,
        height: u32,
    ) -> Option<Rc<Bitmap>> {
        let hit = self
            .bitmaps
            .iter()
            .position(|c| &*c.src == src && c.bitmap.width() == width && c.bitmap.height() == height);
        if let Some(index) = hit {
            let cached = self.bitmaps.remove(index);
            let bitmap = Rc::clone(&cached.bitmap);
            self.bitmaps.push(cached);
            return Some(bitmap);
        }
        // A book that draws its pictures makes this one at the size
        // needed; otherwise the stored picture is scaled.
        let encoded = book.image_scaled(src, width, height).or_else(|| book.resource(src).ok())?;
        let bitmap = Rc::new(decode(&encoded, width, height)?);
        self.bytes += bitmap.byte_len();
        self.bitmaps.push(Cached { src: src.into(), bitmap: Rc::clone(&bitmap) });
        // Evict the least recently used, but never the one just added.
        while self.bytes > BITMAP_BUDGET_BYTES && self.bitmaps.len() > 1 {
            self.bytes -= self.bitmaps.remove(0).bitmap.byte_len();
        }
        Some(bitmap)
    }

    /// Drop decoded bitmaps (sizes are kept).
    pub fn release_bitmaps(&mut self) {
        self.bitmaps.clear();
        self.bytes = 0;
    }

    /// View of this store as the layout engine's image-size provider.
    pub fn sizes<'a>(&'a self, book: &'a dyn BookSource) -> impl ImageSizes + 'a {
        struct Sizes<'a>(&'a ImageStore, &'a dyn BookSource);
        impl ImageSizes for Sizes<'_> {
            fn size(&self, src: &str) -> Option<(u32, u32)> {
                self.0.size(self.1, src)
            }
        }
        Sizes(self, book)
    }
}

/// The size of a stored picture, from its own header.
#[cfg(feature = "images")]
fn read_size(book: &dyn BookSource, src: &str) -> Option<(u32, u32)> {
    book.resource(src).ok().and_then(|encoded| cogitata_render::decode_size(&encoded))
}

#[cfg(feature = "images")]
fn decode(encoded: &[u8], width: u32, height: u32) -> Option<Bitmap> {
    cogitata_render::decode_scaled(encoded, width, height)
}

/// Built without a decoder: only a book that knows the sizes of its
/// pictures has any, and none is drawn.
#[cfg(not(feature = "images"))]
fn read_size(_: &dyn BookSource, _: &str) -> Option<(u32, u32)> {
    None
}

#[cfg(not(feature = "images"))]
fn decode(_: &[u8], _: u32, _: u32) -> Option<Bitmap> {
    None
}
