use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

use ab_glyph::{point, Font, FontArc, FontRef, FontVec, GlyphId, PxScale};

use crate::locate::{FontLocator, FontQuery, FontSource, Fontconfig};
use crate::{Family, FontKey, FontMetrics, GlyphBitmap, GlyphSource, VMetrics, SUBPIXEL_STEPS};

/// Drop all cached glyph bitmaps once this many are held. Simple and
/// bounded; a page needs a few hundred.
const GLYPH_CACHE_LIMIT: usize = 6000;
/// Glyph sizes are cached in steps of 1/4 px.
const SIZE_STEPS: f32 = 4.0;

/// The font family names to use for each generic family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontNames {
    pub serif: String,
    pub sans: String,
    pub mono: String,
}

impl Default for FontNames {
    fn default() -> Self {
        Self { serif: "serif".into(), sans: "sans-serif".into(), mono: "monospace".into() }
    }
}

/// Characters below this code point (Latin, Greek, Cyrillic) are cached in
/// a flat array instead of a hash map: one indexed load per character on
/// the hottest path of layout.
const DIRECT_CHARS: usize = 0x530;
/// Forget cached kerning pairs of a face beyond this many.
const KERN_CACHE_LIMIT: usize = 16_384;

/// A minimal multiplicative hasher for the small integer keys used here.
/// The default SipHash defends against hostile keys, which glyph ids are
/// not, and it dominated layout time when profiled.
#[derive(Default)]
struct FastHasher(u64);

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }
    fn write_u8(&mut self, value: u8) {
        self.write_u64(u64::from(value));
    }
    fn write_u16(&mut self, value: u16) {
        self.write_u64(u64::from(value));
    }
    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// One loaded font face.
struct Face {
    font: FontArc,
    units_per_em: f32,
    /// Kerning in em by `(left glyph << 16) | right glyph`.
    kerning: FastMap<u32, f32>,
}

impl Face {
    fn kerning(&mut self, left: GlyphId, right: GlyphId) -> f32 {
        let key = (u32::from(left.0) << 16) | u32::from(right.0);
        if let Some(&known) = self.kerning.get(&key) {
            return known;
        }
        if self.kerning.len() >= KERN_CACHE_LIMIT {
            self.kerning.clear();
        }
        let value = self.font.kern_unscaled(left, right) / self.units_per_em;
        self.kerning.insert(key, value);
        value
    }
}

/// What is known about one character in one font key.
#[derive(Clone, Copy)]
enum Slot {
    Unknown,
    /// Looked up before: `None` means no font can be loaded at all.
    Known(Option<Resolved>),
}

/// Character lookups for one [`FontKey`].
struct CharCache {
    direct: Box<[Slot]>,
    others: FastMap<char, Option<Resolved>>,
}

impl CharCache {
    fn new() -> Self {
        Self { direct: vec![Slot::Unknown; DIRECT_CHARS].into_boxed_slice(), others: FastMap::default() }
    }

    fn get(&self, ch: char) -> Slot {
        match self.direct.get(ch as usize) {
            Some(&slot) => slot,
            None => self.others.get(&ch).map_or(Slot::Unknown, |&resolved| Slot::Known(resolved)),
        }
    }

    fn set(&mut self, ch: char, resolved: Option<Resolved>) {
        match self.direct.get_mut(ch as usize) {
            Some(slot) => *slot = Slot::Known(resolved),
            None => {
                self.others.insert(ch, resolved);
            }
        }
    }
}

/// Number of distinct [`FontKey`]s: 3 families x bold x italic.
const KEY_COUNT: usize = 12;

fn key_index(key: FontKey) -> usize {
    (key.family as usize) * 4 + usize::from(key.bold) * 2 + usize::from(key.italic)
}

/// Where a character's glyph comes from, and how wide it is.
#[derive(Clone, Copy)]
struct Resolved {
    face: u16,
    glyph: GlyphId,
    /// Advance in em; multiply by the font size.
    advance: f32,
}

#[derive(PartialEq, Eq, Hash)]
struct GlyphKey {
    face: u16,
    glyph: u16,
    size: u16,
    subpixel: u8,
}

struct State {
    faces: Vec<Face>,
    face_by_source: HashMap<FontSource, Option<u16>>,
    /// The configured face for each key (`None`: could not be loaded).
    primary: HashMap<FontKey, Option<u16>>,
    /// Faces loaded to cover characters the primary faces lack, and
    /// whether each was found for bold text.
    fallbacks: Vec<(bool, u16)>,
    characters: [Option<Box<CharCache>>; KEY_COUNT],
    glyphs: FastMap<GlyphKey, Option<Rc<GlyphBitmap>>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            faces: Vec::new(),
            face_by_source: HashMap::new(),
            primary: HashMap::new(),
            fallbacks: Vec::new(),
            characters: std::array::from_fn(|_| None),
            glyphs: FastMap::default(),
        }
    }
}

/// The reader's fonts: implements [`FontMetrics`] and [`GlyphSource`].
///
/// Faces are loaded lazily - a book that never uses bold monospace never
/// loads it. The type is single-threaded by design (`RefCell` caches), which
/// matches how a UI uses it and avoids locking on the hottest path.
pub struct FontSet<L = Fontconfig> {
    locator: L,
    names: FontNames,
    state: RefCell<State>,
}

impl<L> std::fmt::Debug for FontSet<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = self.state.borrow();
        f.debug_struct("FontSet")
            .field("names", &self.names)
            .field("faces", &state.faces.len())
            .field("cached_glyphs", &state.glyphs.len())
            .finish()
    }
}

impl FontSet<Fontconfig> {
    /// Fonts chosen by the system's fontconfig.
    pub fn system(names: FontNames) -> Self {
        Self::new(Fontconfig, names)
    }
}

impl<L: FontLocator> FontSet<L> {
    pub fn new(locator: L, names: FontNames) -> Self {
        Self { locator, names, state: RefCell::new(State::default()) }
    }

    fn family_name(&self, family: Family) -> &str {
        match family {
            Family::Serif => &self.names.serif,
            Family::Sans => &self.names.sans,
            Family::Mono => &self.names.mono,
        }
    }

    /// Locate and load a face, remembering failures so they are not retried.
    fn load(&self, state: &mut State, query: &FontQuery<'_>) -> Option<u16> {
        let source = self.locator.locate(query)?;
        if let Some(&known) = state.face_by_source.get(&source) {
            return known;
        }
        let font = match &source {
            FontSource::File(file) => std::fs::read(&file.path)
                .ok()
                .and_then(|data| FontVec::try_from_vec_and_index(data, file.index).ok())
                .map(FontArc::new),
            // Used where it lies in the program's own memory: no copy.
            FontSource::Embedded(embedded) => FontRef::try_from_slice(embedded.data).ok().map(FontArc::new),
        };
        let loaded = font.and_then(|font| {
            let units_per_em = font.units_per_em().filter(|u| *u > 0.0)?;
            state.faces.push(Face { font, units_per_em, kerning: FastMap::default() });
            u16::try_from(state.faces.len() - 1).ok()
        });
        state.face_by_source.insert(source, loaded);
        loaded
    }

    fn primary(&self, state: &mut State, key: FontKey) -> Option<u16> {
        if let Some(&face) = state.primary.get(&key) {
            return face;
        }
        let query = FontQuery {
            family: self.family_name(key.family),
            bold: key.bold,
            italic: key.italic,
            covering: None,
        };
        let face = self.load(state, &query);
        state.primary.insert(key, face);
        face
    }

    /// Find the face and glyph for a character, falling back to other fonts
    /// when the configured one does not have it.
    fn resolve(&self, key: FontKey, ch: char) -> Option<Resolved> {
        self.resolve_in(&mut self.state.borrow_mut(), key, ch)
    }

    /// [`FontSet::resolve`] for callers that already hold the state, so a
    /// whole string costs one borrow.
    fn resolve_in(&self, state: &mut State, key: FontKey, ch: char) -> Option<Resolved> {
        let index = key_index(key);
        if let Some(Slot::Known(resolved)) = state.characters[index].as_ref().map(|cache| cache.get(ch)) {
            return resolved;
        }
        let resolved = self.resolve_uncached(state, key, ch);
        state.characters[index].get_or_insert_with(|| Box::new(CharCache::new())).set(ch, resolved);
        resolved
    }

    fn resolve_uncached(&self, state: &mut State, key: FontKey, ch: char) -> Option<Resolved> {
        let resolved = self.primary(state, key).map(|primary| {
            let lookup = |state: &State, face: u16| {
                let glyph = state.faces[face as usize].font.glyph_id(ch);
                (glyph.0 != 0).then_some((face, glyph))
            };
            let known = |state: &State, bold: bool| {
                let faces = state.fallbacks.iter().filter(|fallback| fallback.0 == bold);
                faces.into_iter().find_map(|&(_, face)| lookup(state, face))
            };
            let found = lookup(state, primary)
                .or_else(|| known(state, key.bold))
                .or_else(|| {
                    // Ask the system for any font that has this character.
                    let query = FontQuery {
                        family: self.family_name(key.family),
                        bold: key.bold,
                        italic: key.italic,
                        covering: Some(ch),
                    };
                    let face = self.load(state, &query)?;
                    if !state.fallbacks.contains(&(key.bold, face)) {
                        state.fallbacks.push((key.bold, face));
                    }
                    lookup(state, face)
                })
                // Of the wrong weight, but better than nothing.
                .or_else(|| known(state, !key.bold));
            // Nothing has it: use the primary face's "missing glyph" box.
            let (face, glyph) = found.unwrap_or((primary, GlyphId(0)));
            let data = &state.faces[face as usize];
            Resolved { face, glyph, advance: data.font.h_advance_unscaled(glyph) / data.units_per_em }
        });
        resolved
    }
}

/// Characters that take no space and draw nothing.
fn is_invisible(ch: char) -> bool {
    matches!(ch, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}') || ch.is_control()
}

impl<L: FontLocator> FontMetrics for FontSet<L> {
    fn v_metrics(&self, font: FontKey, px: f32) -> VMetrics {
        let state = &mut *self.state.borrow_mut();
        match self.primary(state, font) {
            Some(face) => {
                let face = &state.faces[face as usize];
                let scale = px / face.units_per_em;
                VMetrics {
                    ascent: face.font.ascent_unscaled() * scale,
                    descent: -face.font.descent_unscaled() * scale,
                }
            }
            // No usable font at all: plausible numbers keep layout sane.
            None => VMetrics { ascent: px * 0.8, descent: px * 0.2 },
        }
    }

    fn advance(&self, font: FontKey, px: f32, ch: char) -> f32 {
        if is_invisible(ch) {
            return 0.0;
        }
        self.resolve(font, ch).map_or(px * 0.5, |r| r.advance * px)
    }

    fn kerning(&self, font: FontKey, px: f32, left: char, right: char) -> f32 {
        let state = &mut *self.state.borrow_mut();
        let (Some(a), Some(b)) = (self.resolve_in(state, font, left), self.resolve_in(state, font, right))
        else {
            return 0.0;
        };
        pair_kerning(state, a, b) * px
    }

    // Same result as the default implementation, but resolving every
    // character once and borrowing the caches once per string. Layout
    // spends most of its time here.
    fn text_width(&self, font: FontKey, px: f32, text: &str) -> f32 {
        let state = &mut *self.state.borrow_mut();
        let mut em = 0.0;
        let mut fallback = 0.0;
        let mut previous: Option<Resolved> = None;
        for ch in text.chars() {
            if is_invisible(ch) {
                previous = None;
                continue;
            }
            match self.resolve_in(state, font, ch) {
                Some(resolved) => {
                    if let Some(left) = previous {
                        em += pair_kerning(state, left, resolved);
                    }
                    em += resolved.advance;
                    previous = Some(resolved);
                }
                None => {
                    fallback += 0.5;
                    previous = None;
                }
            }
        }
        (em + fallback) * px
    }
}

/// Kerning between two resolved glyphs, in em. Kerning only exists
/// between glyphs of the same face.
fn pair_kerning(state: &mut State, left: Resolved, right: Resolved) -> f32 {
    if left.face != right.face {
        return 0.0;
    }
    state.faces[left.face as usize].kerning(left.glyph, right.glyph)
}

impl<L: FontLocator> GlyphSource for FontSet<L> {
    fn glyph(&self, font: FontKey, px: f32, ch: char, subpixel: u8) -> Option<Rc<GlyphBitmap>> {
        if ch.is_whitespace() || is_invisible(ch) {
            return None;
        }
        let resolved = self.resolve(font, ch)?;
        let size = (px * SIZE_STEPS).round().clamp(1.0, f32::from(u16::MAX));
        let subpixel = subpixel % SUBPIXEL_STEPS;
        let key = GlyphKey { face: resolved.face, glyph: resolved.glyph.0, size: size as u16, subpixel };

        let state = &mut *self.state.borrow_mut();
        if let Some(cached) = state.glyphs.get(&key) {
            return cached.clone();
        }
        if state.glyphs.len() >= GLYPH_CACHE_LIMIT {
            state.glyphs.clear();
        }
        let face = &state.faces[resolved.face as usize];
        // ab_glyph scales by line height, we size by em.
        let scale = PxScale::from(size / SIZE_STEPS * face.font.height_unscaled() / face.units_per_em);
        let offset = f32::from(subpixel) / f32::from(SUBPIXEL_STEPS);
        let bitmap = face
            .font
            .outline_glyph(resolved.glyph.with_scale_and_position(scale, point(offset, 0.0)))
            .and_then(|outline| {
                let bounds = outline.px_bounds();
                let width = bounds.width().ceil() as u32;
                let height = bounds.height().ceil() as u32;
                if width == 0 || height == 0 {
                    return None;
                }
                let mut coverage = vec![0u8; (width * height) as usize].into_boxed_slice();
                outline.draw(|x, y, c| {
                    if let Some(cell) = coverage.get_mut((y * width + x) as usize) {
                        *cell = (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    }
                });
                Some(Rc::new(GlyphBitmap {
                    left: bounds.min.x.floor() as i32,
                    top: bounds.min.y.floor() as i32,
                    width,
                    height,
                    coverage,
                }))
            });
        state.glyphs.insert(key, bitmap.clone());
        bitmap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These tests need real fonts; skip quietly on machines without any.
    fn fonts() -> Option<FontSet> {
        let set = FontSet::system(FontNames::default());
        let usable = set.resolve(FontKey::regular(Family::Serif), 'a').is_some();
        usable.then_some(set)
    }

    #[test]
    fn measures_and_rasterises_text() {
        let Some(fonts) = fonts() else { return };
        let key = FontKey::regular(Family::Serif);
        let m = fonts.v_metrics(key, 20.0);
        assert!(m.ascent > 10.0 && m.ascent < 30.0 && m.descent > 1.0);
        let narrow = fonts.advance(key, 20.0, 'i');
        let wide = fonts.advance(key, 20.0, 'W');
        assert!(narrow > 0.0 && wide > narrow);
        // Advances scale linearly with size.
        assert!((fonts.advance(key, 40.0, 'W') - 2.0 * wide).abs() < 0.01);
        assert!(fonts.text_width(key, 20.0, "Wi") > wide);
        // The optimised string measurement agrees with summing characters.
        let text = "AV To. Привет, мир\u{ad}!";
        let mut expected = 0.0;
        let mut previous = None;
        for ch in text.chars() {
            if let Some(left) = previous {
                expected += fonts.kerning(key, 20.0, left, ch);
            }
            expected += fonts.advance(key, 20.0, ch);
            previous = Some(ch);
        }
        assert!((fonts.text_width(key, 20.0, text) - expected).abs() < 0.01);
        assert_eq!(fonts.advance(key, 20.0, '\u{ad}'), 0.0);

        let glyph = fonts.glyph(key, 20.0, 'W', 0).expect("glyph");
        assert_eq!(glyph.coverage.len() as u32, glyph.width * glyph.height);
        assert!(glyph.coverage.iter().any(|&c| c > 200));
        assert!(glyph.top < 0, "glyph should sit above the baseline");
        assert!(fonts.glyph(key, 20.0, ' ', 0).is_none());
        // Second request is served from the cache: same allocation.
        assert!(Rc::ptr_eq(&glyph, &fonts.glyph(key, 20.0, 'W', 0).unwrap()));
    }

    #[test]
    fn a_face_found_for_bold_text_is_not_used_for_regular_text() {
        let (Some(fresh), Some(used)) = (fonts(), fonts()) else { return };
        let regular = FontKey::regular(Family::Serif);
        let source = |fonts: &FontSet, key: FontKey| {
            let face = fonts.resolve(key, '\u{4e2d}')?.face;
            let state = fonts.state.borrow();
            state.face_by_source.iter().find(|known| *known.1 == Some(face)).map(|known| known.0.clone())
        };
        source(&used, FontKey { bold: true, ..regular });
        assert_eq!(source(&used, regular), source(&fresh, regular));
    }

    #[test]
    fn styles_resolve_to_different_faces() {
        let Some(fonts) = fonts() else { return };
        let regular = fonts.resolve(FontKey::regular(Family::Serif), 'a').unwrap();
        let bold = fonts.resolve(FontKey { family: Family::Serif, bold: true, italic: false }, 'a').unwrap();
        let mono = FontKey::regular(Family::Mono);
        assert_ne!(regular.face, bold.face);
        assert_eq!(fonts.advance(mono, 16.0, 'i'), fonts.advance(mono, 16.0, 'W'));
    }
}
