use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use cogitata_model::Position;

use crate::store::AnnotationStore;
use crate::{Annotation, AnnotationId, HighlightColor};

/// All annotations of one book, in reading order.
///
/// The collection is the single owner of the data and of the rule that
/// every change is persisted immediately, so callers can never forget to
/// save and an annotation is never lost to a crash.
pub struct Annotations {
    items: Vec<Annotation>,
    store: Box<dyn AnnotationStore>,
    next_id: u64,
}

impl std::fmt::Debug for Annotations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Annotations").field("items", &self.items).finish_non_exhaustive()
    }
}

impl Annotations {
    /// Load the annotations kept in `store`.
    pub fn load(store: Box<dyn AnnotationStore>) -> io::Result<Self> {
        let mut items = store.load()?;
        items.sort_by_key(order);
        let next_id = items.iter().map(|a| a.id.0).max().map_or(1, |max| max + 1);
        Ok(Self { items, store, next_id })
    }

    /// An empty collection that will write to `store`.
    pub fn empty(store: Box<dyn AnnotationStore>) -> Self {
        Self { items: Vec::new(), store, next_id: 1 }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Every annotation, in reading order.
    pub fn iter(&self) -> impl Iterator<Item = &Annotation> {
        self.items.iter()
    }

    /// The annotations of one chapter, in reading order.
    pub fn in_chapter(&self, chapter: usize) -> impl Iterator<Item = &Annotation> {
        self.items.iter().filter(move |a| a.chapter == chapter)
    }

    pub fn get(&self, id: AnnotationId) -> Option<&Annotation> {
        self.items.iter().find(|a| a.id == id)
    }

    /// The annotation covering a position. Where several overlap, the one
    /// that starts last (the innermost) wins.
    pub fn at(&self, chapter: usize, position: Position) -> Option<&Annotation> {
        self.in_chapter(chapter).filter(|a| a.contains(position)).last()
    }

    /// Highlight `start..end` of a chapter. Returns `None` for an empty or
    /// reversed range.
    pub fn add(
        &mut self,
        chapter: usize,
        start: Position,
        end: Position,
        color: HighlightColor,
        quote: String,
    ) -> io::Result<Option<AnnotationId>> {
        if start >= end {
            return Ok(None);
        }
        self.insert(chapter, start, end, color, quote).map(Some)
    }

    /// Bookmark a place in a chapter. `label` is what lists show for it,
    /// normally the first words at that place.
    pub fn add_bookmark(&mut self, chapter: usize, at: Position, label: String) -> io::Result<AnnotationId> {
        self.insert(chapter, at, at, HighlightColor::default(), label)
    }

    fn insert(
        &mut self,
        chapter: usize,
        start: Position,
        end: Position,
        color: HighlightColor,
        quote: String,
    ) -> io::Result<AnnotationId> {
        let id = AnnotationId(self.next_id);
        self.next_id += 1;
        let created = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let annotation = Annotation { id, chapter, start, end, color, quote, note: String::new(), created };
        let at = self.items.partition_point(|existing| order(existing) <= order(&annotation));
        self.items.insert(at, annotation);
        self.persist().map(|()| id)
    }

    pub fn set_note(&mut self, id: AnnotationId, note: &str) -> io::Result<bool> {
        self.update(id, |a| a.note = note.trim().to_owned())
    }

    pub fn set_color(&mut self, id: AnnotationId, color: HighlightColor) -> io::Result<bool> {
        self.update(id, |a| a.color = color)
    }

    pub fn remove(&mut self, id: AnnotationId) -> io::Result<bool> {
        let before = self.items.len();
        self.items.retain(|a| a.id != id);
        if self.items.len() == before {
            return Ok(false);
        }
        self.persist().map(|()| true)
    }

    /// Apply a change to one annotation and persist. `Ok(false)` if there
    /// is no such annotation.
    fn update(&mut self, id: AnnotationId, change: impl FnOnce(&mut Annotation)) -> io::Result<bool> {
        match self.items.iter_mut().find(|a| a.id == id) {
            Some(annotation) => {
                change(annotation);
                self.persist().map(|()| true)
            }
            None => Ok(false),
        }
    }

    fn persist(&self) -> io::Result<()> {
        self.store.save(&self.items)
    }
}

/// Sort key: reading order, then creation order.
fn order(a: &Annotation) -> (usize, Position, AnnotationId) {
    (a.chapter, a.start, a.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;
    use std::rc::Rc;

    fn at(block: u32, byte: u32) -> Position {
        Position { block, inline: 0, byte }
    }

    /// A store handle the test can keep while the collection owns another.
    #[derive(Default, Clone)]
    struct Shared(Rc<MemoryStore>);

    impl AnnotationStore for Shared {
        fn load(&self) -> io::Result<Vec<Annotation>> {
            self.0.load()
        }
        fn save(&self, annotations: &[Annotation]) -> io::Result<()> {
            self.0.save(annotations)
        }
    }

    #[test]
    fn keeps_reading_order_and_persists_every_change() {
        let store = Shared::default();
        let mut notes = Annotations::load(Box::new(store.clone())).unwrap();
        assert!(notes.is_empty());

        let late = notes.add(2, at(5, 0), at(5, 9), HighlightColor::Yellow, "late".into()).unwrap().unwrap();
        let early = notes.add(0, at(1, 0), at(1, 4), HighlightColor::Green, "early".into()).unwrap().unwrap();
        let middle =
            notes.add(2, at(1, 3), at(2, 0), HighlightColor::Pink, "middle".into()).unwrap().unwrap();
        assert_eq!(notes.add(2, at(3, 0), at(3, 0), HighlightColor::Blue, String::new()).unwrap(), None);
        assert_eq!(notes.iter().map(|a| a.quote.as_str()).collect::<Vec<_>>(), ["early", "middle", "late"]);
        assert_eq!(notes.in_chapter(2).count(), 2);
        assert_eq!(store.load().unwrap().len(), 3, "written through without an explicit save");

        assert!(notes.set_note(middle, "  a thought \n").unwrap());
        assert!(notes.set_color(late, HighlightColor::Blue).unwrap());
        assert!(!notes.set_note(AnnotationId(999), "x").unwrap());
        assert!(notes.remove(early).unwrap());
        assert!(!notes.remove(early).unwrap());

        // A fresh collection over the same store sees the same state and
        // continues the id sequence without reuse.
        let mut reloaded = Annotations::load(Box::new(store.clone())).unwrap();
        assert_eq!(reloaded.len(), 2);
        let m = reloaded.get(middle).unwrap();
        assert_eq!((m.note.as_str(), m.has_note()), ("a thought", true));
        assert_eq!(reloaded.get(late).unwrap().color, HighlightColor::Blue);
        let new = reloaded.add(0, at(0, 0), at(0, 1), HighlightColor::Yellow, "n".into()).unwrap().unwrap();
        assert!(new > late && new > middle && new > early);
    }

    #[test]
    fn finds_the_annotation_at_a_position() {
        let mut notes = Annotations::empty(Box::new(MemoryStore::default()));
        let outer =
            notes.add(1, at(2, 0), at(2, 50), HighlightColor::Yellow, String::new()).unwrap().unwrap();
        let inner =
            notes.add(1, at(2, 10), at(2, 20), HighlightColor::Green, String::new()).unwrap().unwrap();
        let id_at = |chapter, position| notes.at(chapter, position).map(|a| a.id);
        assert_eq!(id_at(1, at(2, 5)), Some(outer));
        assert_eq!(id_at(1, at(2, 10)), Some(inner));
        assert_eq!(id_at(1, at(2, 20)), Some(outer), "end is exclusive");
        assert_eq!(id_at(1, at(2, 50)), None);
        assert_eq!(id_at(0, at(2, 5)), None, "other chapter");
    }

    #[test]
    fn colours_cycle_and_have_names() {
        let mut color = HighlightColor::default();
        for expected in ["yellow", "green", "blue", "pink", "yellow"] {
            assert_eq!(color.name(), expected);
            assert_eq!(HighlightColor::from_name(expected), Some(color));
            color = color.next();
        }
        assert_eq!(HighlightColor::from_name("mauve"), None);
    }
}
