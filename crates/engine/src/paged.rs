//! Reading a book of fixed pages: the page view, and the text that
//! lies on the pages - found, selected, highlighted, followed.
//!
//! The pages are pictures; what makes them text again is the book's
//! account of where each piece of text is ([`PageRun`]). A position in
//! a page's text is the number of a character in reading order, and
//! everything here - a search hit, a highlight - is a range of those
//! on one page ([`Stretch`]); a selection may run on from page to page,
//! and is then a stretch on each.

use std::io;
use std::rc::Rc;

use crate::session::BESIDE_A_WORD;
use crate::{words_around, Session, Stretch};
use cogitata_annotations::{AnnotationId, Annotations, HighlightColor};
use cogitata_locale::say;
use cogitata_model::{Locator, PageAim, PageRun, PageSource};
use cogitata_render::{Canvas, Color, Theme};

use crate::pageview::{Frame, PageView};

/// The text of one page, with where each character is.
#[derive(Debug, Default)]
pub struct PageText {
    runs: Vec<PageRun>,
    /// All the text, pieces joined by a space or (between lines) a
    /// line break.
    chars: Vec<char>,
    /// The same, for comparing: lower case, any white space a space.
    folded: Vec<char>,
    /// Where in `chars` each run starts.
    starts: Vec<usize>,
}

impl PageText {
    pub fn new(runs: Vec<PageRun>) -> Self {
        let mut text = Self { runs, ..Self::default() };
        for (index, run) in text.runs.iter().enumerate() {
            if let Some(previous) = index.checked_sub(1).map(|index| &text.runs[index]) {
                let same_line = (previous.y - run.y).abs() < previous.height * 0.5;
                text.chars.push(if same_line { ' ' } else { '\n' });
            }
            text.starts.push(text.chars.len());
            text.chars.extend(run.text.chars());
        }
        let fold = |ch: &char| if ch.is_whitespace() { ' ' } else { ch.to_lowercase().next().unwrap_or(*ch) };
        text.folded = text.chars.iter().map(fold).collect();
        text
    }

    fn run_len(&self, run: usize) -> usize {
        self.starts.get(run + 1).map_or(self.chars.len(), |next| next - 1) - self.starts[run]
    }

    /// How far from a run's left edge its `k`-th character starts (the
    /// run's width for the place after its last): as the book says, or
    /// taking the characters to be equally wide.
    fn edge(&self, run: usize, k: usize) -> f32 {
        let (piece, length) = (&self.runs[run], self.run_len(run));
        if k >= length {
            return piece.width;
        }
        match piece.offsets.get(k) {
            Some(&offset) if piece.offsets.len() == length => offset,
            _ => piece.width * k as f32 / length as f32,
        }
    }

    /// The character at a point of the page (in points): the one under
    /// it, or the nearest on the line the point is in. `None` away from
    /// any text.
    pub fn char_at(&self, x: f32, y: f32) -> Option<usize> {
        let on_line = |run: &&PageRun| y >= run.y && y < run.y + run.height;
        let distance = |run: &PageRun| (run.x - x).max(x - (run.x + run.width)).max(0.0);
        let (index, run) = self
            .runs
            .iter()
            .enumerate()
            .filter(|(_, run)| on_line(run))
            .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))?;
        // Not for a click far out in the margin.
        if distance(run) > run.height * 3.0 {
            return None;
        }
        // The gap between characters that the point is nearest to.
        let length = self.run_len(index);
        let along = x - run.x;
        let before = (0..length).find(|&k| along < (self.edge(index, k) + self.edge(index, k + 1)) / 2.0);
        Some(self.starts[index] + before.unwrap_or(length))
    }

    /// The rectangles (x, y, width, height in points) that characters
    /// `from..to` cover, one per piece of text.
    pub fn boxes(&self, from: usize, to: usize) -> Vec<[f32; 4]> {
        let mut boxes = Vec::new();
        for (index, run) in self.runs.iter().enumerate() {
            let (start, length) = (self.starts[index], self.run_len(index));
            let (first, last) = (from.max(start), to.min(start + length));
            if first >= last || length == 0 {
                continue;
            }
            let (from, to) = (self.edge(index, first - start), self.edge(index, last - start));
            boxes.push([run.x + from, run.y, to - from, run.height]);
        }
        boxes
    }

    /// How many characters the page's text has.
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    /// A page without text: a picture, or a scan no machine has read.
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// The character nearest to a point of the page, for a selection
    /// drawn out to there: the one under it or beside it on its line,
    /// as [`PageText::char_at`] has it; from between lines or beyond
    /// the text, the end of the line above the point (the start of the
    /// one below, if there is none above). `None` for a page without
    /// text.
    pub fn nearest(&self, x: f32, y: f32) -> Option<usize> {
        if let Some(at) = self.char_at(x, y) {
            return Some(at);
        }
        // The nearest line: of the runs, the one whose height the point
        // is nearest to.
        let away = |run: &PageRun| (run.y - y).max(y - (run.y + run.height)).max(0.0);
        let (index, run) = self.runs.iter().enumerate().min_by(|a, b| away(a.1).total_cmp(&away(b.1)))?;
        let same_line = |other: &PageRun| (other.y - run.y).abs() < run.height * 0.5;
        if y >= run.y + run.height {
            // Below it: all of that line is before the point.
            let last = self.runs.iter().rposition(same_line).unwrap_or(index);
            Some(self.starts[last] + self.run_len(last))
        } else if y < run.y {
            let first = self.runs.iter().position(same_line).unwrap_or(index);
            Some(self.starts[first])
        } else {
            // On the line, but far out in the margin: its nearer end.
            let before = x < run.x;
            let edge = if before {
                self.runs.iter().position(same_line)
            } else {
                self.runs.iter().rposition(same_line)
            };
            let edge = edge.unwrap_or(index);
            Some(self.starts[edge] + if before { 0 } else { self.run_len(edge) })
        }
    }

    pub fn slice(&self, from: usize, to: usize) -> String {
        let text: String = self.chars.get(from..to.min(self.chars.len())).unwrap_or(&[]).iter().collect();
        // Lines of a page are joined as they would be read.
        text.replace("-\n", "").replace('\n', " ")
    }

    /// Characters `from..to` with some of the text around them, as a
    /// list of places shows them.
    pub fn around(&self, from: usize, to: usize) -> String {
        // (More than is shown; not the whole page for every place.)
        let near = 200;
        words_around(
            &self.slice(from.saturating_sub(near), from),
            &self.slice(from, to),
            &self.slice(to, to + near),
        )
    }

    /// Where `needle` (folded: see [`fold`]) occurs.
    pub fn find(&self, needle: &[char]) -> Vec<(usize, usize)> {
        if needle.is_empty() || needle.len() > self.folded.len() {
            return Vec::new();
        }
        let starts = 0..=self.folded.len() - needle.len();
        starts
            .filter(|&at| self.folded[at..at + needle.len()] == *needle)
            .map(|at| (at, at + needle.len()))
            .collect()
    }

    /// The whole word around a character.
    pub fn word_at(&self, at: usize) -> (usize, usize) {
        let inside = |index: usize| self.chars.get(index).is_some_and(|ch| ch.is_alphanumeric());
        let (mut from, mut to) = (at.min(self.chars.len()), at.min(self.chars.len()));
        while from > 0 && inside(from - 1) {
            from -= 1;
        }
        while inside(to) {
            to += 1;
        }
        if from == to {
            // Beside a word the nearer one is meant, as in a book of text.
            let beside = (1..=BESIDE_A_WORD).find_map(|far| match from.checked_sub(far + 1) {
                Some(last) if inside(last) => Some(last),
                _ => inside(from + far).then_some(from + far),
            });
            return beside.map_or((from, to), |letter| self.word_at(letter));
        }
        (from, to)
    }
}

/// Text as it is compared in a search: lower case, white space alike.
pub fn fold(text: &str) -> Vec<char> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    words.join(" ").chars().collect()
}

/// A search in progress.
#[derive(Debug)]
struct Search {
    /// What is looked for, as typed and folded.
    query: String,
    needle: Vec<char>,
    /// The page the hits in hand are on, and which of them is current.
    page: usize,
    hits: Vec<(usize, usize)>,
    current: usize,
}

/// How many pages' text is kept at hand.
const TEXTS_KEPT: usize = 8;
/// Searching looks through at most this many pages at a go, so that a
/// long book without the word does not seem to hang for ever.
const SEARCH_PAGES: usize = 3000;

/// A place in the text of the pages: a page, and a character of it.
type Place = (usize, usize);

pub struct Paged {
    pub view: PageView,
    texts: Vec<(usize, Rc<PageText>)>,
    /// The selection: where the drag began and where it is, each a page
    /// and a character of its text.
    selection: Option<(Place, Place)>,
    /// The word the selection began with ([`Paged::select_word`]): it
    /// stays whole however the selection is drawn out from it.
    held: Option<(Place, Place)>,
    search: Option<Search>,
    /// Where the session was when the pages last went to it, or it to
    /// them: the two are at one place while it is still there.
    synced: Option<Locator>,
}

/// What a quiet moment was used for ([`Paged::work_ahead`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ahead {
    /// There was nothing to do.
    Nothing,
    /// Something was done, and more may be left.
    Worked,
    /// The pages are to be trimmed otherwise than they are shown: they
    /// are worth painting again.
    Retrimmed,
}

impl std::fmt::Debug for Paged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Paged")
            .field("view", &self.view)
            .field("search", &self.search)
            .finish_non_exhaustive()
    }
}

impl Paged {
    pub fn new(view: PageView) -> Self {
        Self { view, texts: Vec::new(), selection: None, held: None, search: None, synced: None }
    }

    /// The pages go to where the session has gone (by the contents, a
    /// bookmark, "back"). Nothing moves if the session has not.
    pub fn follow(&mut self, session: &Session) {
        let now = session.locator();
        if self.synced == Some(now) {
            return;
        }
        self.synced = Some(now);
        if let Some(source) = session.book().pages() {
            self.view.go_to_page(source.page_at(&now));
        }
    }

    /// The session goes to where the pages have been moved, so that
    /// bookmarks, the contents and the saved place know of it.
    pub fn lead(&mut self, session: &mut Session) {
        let Some(page) = session.book().pages().map(|source| source.locator(self.view.current_page())) else {
            return;
        };
        if self.synced != Some(page) {
            session.restore(page);
            self.synced = Some(session.locator());
        }
    }

    /// Use a quiet moment for the pages: first finish deciding how they
    /// are trimmed (a page drawn ahead before that might have to be
    /// drawn again), then draw the page that will be wanted next.
    pub fn work_ahead(&mut self, source: &dyn PageSource, theme: &Theme) -> Ahead {
        if self.view.measuring() {
            return if self.view.measure_more(source) { Ahead::Retrimmed } else { Ahead::Worked };
        }
        if self.view.draw_ahead(source, theme) {
            Ahead::Worked
        } else {
            Ahead::Nothing
        }
    }

    /// The text of a page, read from the book once and kept for a while.
    pub fn text(&mut self, source: &dyn PageSource, page: usize) -> Rc<PageText> {
        if let Some(at) = self.texts.iter().position(|(kept, _)| *kept == page) {
            let kept = self.texts.remove(at);
            self.texts.push(kept);
        } else {
            if self.texts.len() >= TEXTS_KEPT {
                self.texts.remove(0);
            }
            self.texts.push((page, Rc::new(PageText::new(source.page_text(page)))));
        }
        Rc::clone(&self.texts[self.texts.len() - 1].1)
    }

    /// The page and character under a point of the screen.
    pub fn char_at(&mut self, source: &dyn PageSource, x: f32, y: f32) -> Option<(usize, usize)> {
        let frame = self.view.frame_at(x, y)?;
        let (px, py) = frame.to_page(x, y);
        Some((frame.page, self.text(source, frame.page).char_at(px, py)?))
    }

    // ----- Selection -------------------------------------------------------

    /// Start selecting at a point; `false` if there is no text there
    /// (the drag then moves the page instead).
    pub fn begin_selection(&mut self, source: &dyn PageSource, x: f32, y: f32) -> bool {
        self.held = None;
        self.selection = self.char_at(source, x, y).map(|place| (place, place));
        self.selection.is_some()
    }

    /// Take the selection by one of its ends, to draw it out anew from
    /// the other: its start stays where it is (`start`), or its end. (A
    /// hand takes a handle, which hangs beside the text: which end is
    /// meant is not asked of the text under the finger.) `false` if
    /// nothing is selected.
    pub fn draw_from(&mut self, start: bool) -> bool {
        let Some((anchor, head)) = self.selection.filter(|(anchor, head)| anchor != head) else {
            return false;
        };
        let (first, last) = (anchor.min(head), anchor.max(head));
        self.held = None;
        self.selection = Some(if start { (first, last) } else { (last, first) });
        true
    }

    /// Carry the selection on to a point: to the text nearest to it on
    /// the page under it, or, between and beside pages, on the page in
    /// view that is nearest. The selection runs on from the page it
    /// began on through every page between.
    pub fn extend_selection(&mut self, source: &dyn PageSource, x: f32, y: f32) -> bool {
        let Some((anchor, head)) = self.selection else {
            return false;
        };
        let away = |frame: &Frame| {
            let across = (frame.x - x).max(x - (frame.x + frame.width)).max(0.0);
            let down = (frame.y - y).max(y - (frame.y + frame.height)).max(0.0);
            across + down
        };
        let frames = self.view.visible();
        let Some(frame) = frames.iter().min_by(|a, b| away(a).total_cmp(&away(b))) else {
            return false;
        };
        // Outside the page counts as its nearest edge.
        let (px, py) = frame.to_page(
            x.clamp(frame.x, frame.x + frame.width - 1.0),
            y.clamp(frame.y, frame.y + frame.height - 1.0),
        );
        // (A page without text is passed over whole.)
        let at = (frame.page, self.text(source, frame.page).nearest(px, py).unwrap_or(0));
        // A word it began with stays whole: drawn out to before it, the
        // selection runs from its end; else from its start, and at least
        // to its end.
        let now = match self.held {
            Some((from, to)) if at < from => (to, at),
            Some((from, to)) => (from, at.max(to)),
            None => (anchor, at),
        };
        self.selection = Some(now);
        now != (anchor, head)
    }

    /// Select the word at a point (a double click).
    pub fn select_word(&mut self, source: &dyn PageSource, x: f32, y: f32) -> bool {
        let Some((page, at)) = self.char_at(source, x, y) else {
            return false;
        };
        let (from, to) = self.text(source, page).word_at(at);
        self.selection = (to > from).then_some(((page, from), (page, to)));
        self.held = self.selection;
        self.selection.is_some()
    }

    pub fn clear_selection(&mut self) -> bool {
        self.held = None;
        self.selection.take().is_some()
    }

    /// Where the selection begins and ends on the screen, for handles to
    /// stand there: the points at the foot of its first letter and after
    /// its last. An end that is not in view is `None`; so is the whole
    /// if nothing is selected.
    pub fn selection_ends(&mut self, source: &dyn PageSource) -> Option<[Option<(f32, f32)>; 2]> {
        let stretches = self.stretches(source);
        let (first, last) = (*stretches.first()?, *stretches.last()?);
        let frames = self.view.visible();
        let mut end = |stretch: Stretch, start: bool| {
            let frame = frames.iter().find(|frame| frame.page == stretch.page)?;
            let boxes = self.text(source, stretch.page).boxes(stretch.from, stretch.to);
            let rect = if start { boxes.first()? } else { boxes.last()? };
            let across = if start { rect[0] } else { rect[0] + rect[2] };
            let x = frame.origin.0 + across * frame.scale;
            let y = frame.origin.1 + (rect[1] + rect[3]) * frame.scale;
            // (The foot of a line at the very edge of what is shown is in view.)
            let shown =
                x >= frame.x && x <= frame.x + frame.width && y > frame.y && y <= frame.y + frame.height;
            shown.then_some((x, y))
        };
        Some([end(first, true), end(last, false)])
    }

    /// Turn the selection into highlights, and select nothing. A
    /// highlight is of one page: a selection that runs over several
    /// makes one on each, and the first is told. `None`: nothing was
    /// selected.
    pub fn highlight_selection(
        &mut self,
        session: &mut Session,
        color: HighlightColor,
    ) -> io::Result<Option<AnnotationId>> {
        let parts: Vec<(Stretch, String)> = match session.book().pages() {
            Some(source) => {
                let stretches = self.stretches(source);
                let quote = |stretch: &Stretch| {
                    (*stretch, self.text(source, stretch.page).slice(stretch.from, stretch.to))
                };
                stretches.iter().map(quote).collect()
            }
            None => Vec::new(),
        };
        self.clear_selection();
        let mut first = None;
        for (stretch, quote) in parts {
            let made = session.highlight_stretch(stretch, color, quote)?;
            first = first.or(made);
        }
        Ok(first)
    }

    /// The highlight at a point of the screen.
    pub fn highlight_at(
        &mut self,
        annotations: &Annotations,
        source: &dyn PageSource,
        x: f32,
        y: f32,
    ) -> Option<AnnotationId> {
        let (page, at) = self.char_at(source, x, y)?;
        let on = |annotation: &cogitata_annotations::Annotation| {
            let stretch = Stretch::of(annotation, source)?;
            (stretch.page == page && (stretch.from..stretch.to).contains(&at)).then_some(annotation.id)
        };
        annotations.iter().find_map(on)
    }

    /// Whether anything is selected.
    pub fn has_selection(&self) -> bool {
        self.selection.is_some_and(|(anchor, head)| anchor != head)
    }

    /// What is selected, page by page in reading order: on the first
    /// page from where the selection starts, on the last up to where it
    /// ends, the pages between whole. Empty if nothing is.
    pub fn stretches(&mut self, source: &dyn PageSource) -> Vec<Stretch> {
        let Some((anchor, head)) = self.selection.filter(|(anchor, head)| anchor != head) else {
            return Vec::new();
        };
        let (start, end) = (anchor.min(head), anchor.max(head));
        let mut stretches = Vec::with_capacity(end.0 - start.0 + 1);
        for page in start.0..=end.0 {
            let from = if page == start.0 { start.1 } else { 0 };
            let to = if page == end.0 { end.1 } else { self.text(source, page).len() };
            if to > from {
                stretches.push(Stretch { page, from, to });
            }
        }
        stretches
    }

    /// The selected text, the pages' parts joined as they are read.
    pub fn selected_text(&mut self, source: &dyn PageSource) -> Option<String> {
        let stretches = self.stretches(source);
        let parts: Vec<String> = stretches
            .iter()
            .map(|stretch| self.text(source, stretch.page).slice(stretch.from, stretch.to))
            .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    // ----- Links -----------------------------------------------------------

    /// Where a click at a point of the screen leads, if it is on a link.
    pub fn link_at(&self, source: &dyn PageSource, x: f32, y: f32) -> Option<PageAim> {
        let frame = self.view.frame_at(x, y)?;
        let (px, py) = frame.to_page(x, y);
        let inside = |link: &cogitata_model::PageLink| {
            px >= link.x && px < link.x + link.width && py >= link.y && py < link.y + link.height
        };
        source.page_links(frame.page).into_iter().find(inside).map(|link| link.aim)
    }

    // ----- Search ----------------------------------------------------------

    pub fn searching(&self) -> bool {
        self.search.is_some()
    }

    /// The words being looked for.
    pub fn query(&self) -> Option<&str> {
        self.search.as_ref().map(|search| search.query.as_str())
    }

    /// The place found that is shown: its page, and which of those on it.
    pub fn current_hit(&self) -> Option<(usize, usize)> {
        self.search.as_ref().map(|search| (search.page, search.current))
    }

    /// Show one of the places on a page where the words looked for stand.
    pub fn go_to_hit(&mut self, source: &dyn PageSource, page: usize, nth: usize) -> String {
        let Some(needle) = self.search.as_ref().map(|search| search.needle.clone()) else {
            return String::new();
        };
        let hits = self.text(source, page).find(&needle);
        if let Some(search) = self.search.as_mut().filter(|_| nth < hits.len()) {
            (search.page, search.hits, search.current) = (page, hits, nth);
        }
        self.show_hit(source)
    }

    pub fn end_search(&mut self) {
        self.search = None;
    }

    /// Look for `query` from the page in view onwards (round the end of
    /// the book to its start) and show the first place found. Returns
    /// what to tell the reader.
    pub fn search(&mut self, source: &dyn PageSource, query: &str) -> String {
        let needle = fold(query);
        if needle.is_empty() {
            self.search = None;
            return say::NOTHING_TO_LOOK_FOR.into();
        }
        let page = self.view.current_page();
        self.search =
            Some(Search { query: query.trim().to_owned(), needle, page, hits: Vec::new(), current: 0 });
        self.seek(source, page, true, true)
    }

    /// Go to the next place found (or the one before).
    pub fn search_next(&mut self, source: &dyn PageSource, forward: bool) -> String {
        let Some(search) = &mut self.search else {
            return String::new();
        };
        let within = if forward { search.current + 1 < search.hits.len() } else { search.current > 0 };
        if within {
            search.current = if forward { search.current + 1 } else { search.current - 1 };
            return self.show_hit(source);
        }
        let count = self.view.page_count();
        let from = if forward { (search.page + 1) % count } else { (search.page + count - 1) % count };
        self.seek(source, from, forward, false)
    }

    /// Find the nearest page with a hit, starting with `from`.
    fn seek(&mut self, source: &dyn PageSource, from: usize, forward: bool, fresh: bool) -> String {
        let count = self.view.page_count();
        let Some(needle) = self.search.as_ref().map(|search| search.needle.clone()) else {
            return String::new();
        };
        for step in 0..count.min(SEARCH_PAGES) {
            let page = if forward { (from + step) % count } else { (from + count - step % count) % count };
            // Pages passed by are not worth keeping: read, not stored.
            let hits = PageText::new(source.page_text(page)).find(&needle);
            if hits.is_empty() {
                continue;
            }
            if let Some(search) = &mut self.search {
                search.current = if forward { 0 } else { hits.len() - 1 };
                (search.page, search.hits) = (page, hits);
            }
            return self.show_hit(source);
        }
        let query = self.search.as_ref().map(|search| search.query.clone()).unwrap_or_default();
        if fresh {
            self.search = None;
        }
        match source.page_text(self.view.current_page()).is_empty() && fresh {
            true => say::not_found_scan(query),
            false => say::not_found(query),
        }
    }

    /// Bring the current hit into view and say where it is.
    fn show_hit(&mut self, source: &dyn PageSource) -> String {
        let Some(search) = &self.search else {
            return String::new();
        };
        let (page, hit, count, current) =
            (search.page, search.hits[search.current], search.hits.len(), search.current);
        let query = search.query.clone();
        let spot = self.text(source, page).boxes(hit.0, hit.1).first().map_or(0.0, |rect| rect[1]);
        self.view.show_spot(page, spot);
        say::keys_found_on_page(query, current + 1, count, page + 1)
    }

    /// The highlights on the pages in view: which each is, the stretch
    /// of a page's text it covers, and its colour in a theme.
    pub fn highlights(
        &self,
        annotations: &Annotations,
        source: &dyn PageSource,
        theme: &Theme,
    ) -> Vec<(AnnotationId, Stretch, Color)> {
        let (first, last) = self.view.pages_in_view();
        let on_page = |annotation: &cogitata_annotations::Annotation| {
            let stretch = Stretch::of(annotation, source)?;
            let color = theme.highlights[annotation.color.index()];
            (first..=last).contains(&stretch.page).then_some((annotation.id, stretch, color))
        };
        annotations.iter().filter_map(on_page).collect()
    }

    // ----- Painting --------------------------------------------------------

    /// Lay over the drawn pages what marks their text: highlights (each
    /// a stretch and its colour), the hits of a search, the selection.
    pub fn paint_marks(
        &mut self,
        canvas: &mut Canvas<'_>,
        source: &dyn PageSource,
        theme: &Theme,
        highlights: &[(Stretch, Color)],
    ) {
        let frames = self.view.visible();
        let selected = self.stretches(source);
        let mut mark = |paged: &mut Paged, frame: &Frame, from: usize, to: usize, color: Color, alpha: u8| {
            for rect in paged.text(source, frame.page).boxes(from, to) {
                if let Some((x, y, width, height)) = frame.to_screen(rect) {
                    canvas.tint_rect(x, y, width, height, color, alpha);
                }
            }
        };
        for frame in &frames {
            for (stretch, color) in highlights.iter().filter(|(stretch, _)| stretch.page == frame.page) {
                mark(self, frame, stretch.from, stretch.to, *color, 120);
            }
            let hits = self.search.as_ref().filter(|search| search.page == frame.page);
            if let Some((hits, current)) = hits.map(|search| (search.hits.clone(), search.current)) {
                for (index, hit) in hits.into_iter().enumerate() {
                    // The current hit stands out from the others.
                    let (color, alpha) =
                        if index == current { (theme.link, 110) } else { (theme.selection, 150) };
                    mark(self, frame, hit.0, hit.1, color, alpha);
                }
            }
            for stretch in selected.iter().filter(|stretch| stretch.page == frame.page) {
                mark(self, frame, stretch.from, stretch.to, theme.link, 70);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::PageMode;
    use cogitata_model::{Locator, PageLink};

    use super::*;
    use crate::pageview::{Arrangement, Zoom};

    /// Three pages of 400 x 600 points. Each has two lines; the second
    /// page's first word is a link to page 3.
    struct Book;

    fn run(x: f32, y: f32, text: &str) -> PageRun {
        PageRun {
            x,
            y,
            width: text.chars().count() as f32 * 10.0,
            height: 20.0,
            text: text.to_owned(),
            offsets: Vec::new(),
        }
    }

    impl PageSource for Book {
        fn page_count(&self) -> usize {
            3
        }
        fn page_size(&self, _: usize) -> Option<(f32, f32)> {
            Some((400.0, 600.0))
        }
        fn draw_page(&self, _: usize, width: u32, height: u32) -> Option<Vec<u8>> {
            Some(vec![255; (width * height * 3) as usize])
        }
        fn page_text(&self, page: usize) -> Vec<PageRun> {
            match page {
                0 => vec![
                    run(50.0, 100.0, "The quick"),
                    run(150.0, 100.0, "brown fox"),
                    run(50.0, 130.0, "jumps high"),
                ],
                1 => vec![run(50.0, 100.0, "Chapter two"), run(50.0, 130.0, "A Fox again, and a fox-")],
                _ => Vec::new(),
            }
        }
        fn page_links(&self, page: usize) -> Vec<PageLink> {
            match page {
                1 => vec![PageLink { x: 50.0, y: 100.0, width: 70.0, height: 20.0, aim: PageAim::Page(2) }],
                _ => Vec::new(),
            }
        }
        fn locator(&self, page: usize) -> Locator {
            Locator::chapter_start(page)
        }
        fn page_at(&self, locator: &Locator) -> usize {
            locator.chapter
        }
    }

    /// A view of 400 x 600 at one pixel to the point.
    fn paged() -> Paged {
        let arrangement = Arrangement { zoom: Zoom::FitPage, mode: PageMode::One, trim: false, cover: false };
        Paged::new(PageView::new(&Book, arrangement, (400, 600), 1.0))
    }

    #[test]
    fn text_has_places() {
        let text = PageText::new(Book.page_text(0));
        assert_eq!(text.slice(0, 99), "The quick brown fox jumps high");
        // Under a point; beside a line; nowhere near.
        assert_eq!(
            (text.char_at(72.0, 110.0), text.char_at(20.0, 110.0), text.char_at(72.0, 300.0)),
            (Some(2), Some(0), None)
        );
        assert_eq!(text.char_at(390.0, 135.0), None, "far out in the margin");
        // "quick brown": the end of one piece and the start of the next.
        assert_eq!(text.boxes(4, 15), [[90.0, 100.0, 50.0, 20.0], [150.0, 100.0, 50.0, 20.0]]);
        assert_eq!((text.word_at(5), text.slice(4, 9)), ((4, 9), "quick".to_owned()));
        // "A Fox again, and": on the comma's far side "and" is nearer; nothing far from any word.
        let gaps = PageText::new(vec![run(0.0, 0.0, "again, and   -----   on")]);
        assert_eq!((gaps.word_at(6), gaps.word_at(5), gaps.word_at(15)), ((0, 5), (0, 5), (15, 15)));
        assert_eq!(text.find(&fold("FOX  jumps")), [(16, 25)], "across a line, whatever the case");
        let hyphened = PageText::new(vec![run(0.0, 0.0, "philo-"), run(0.0, 30.0, "sophy")]);
        assert_eq!(hyphened.slice(0, 99), "philosophy");
        // Where the book says how wide letters are, that is gone by:
        // "il" is narrow, "m" wide.
        let narrow = PageRun { offsets: vec![0.0, 3.0, 6.0], ..run(0.0, 0.0, "ilm") };
        let text = PageText::new(vec![narrow]);
        assert_eq!(text.boxes(2, 3), [[6.0, 0.0, 24.0, 20.0]]);
        let at = |x: f32| text.char_at(x, 5.0);
        assert_eq!((at(4.0), at(5.0), at(20.0)), (Some(1), Some(2), Some(3)));
    }

    #[test]
    fn selects_by_dragging_and_by_word() {
        let mut paged = paged();
        assert!(!paged.begin_selection(&Book, 300.0, 400.0), "no text there");
        assert!(paged.begin_selection(&Book, 92.0, 110.0));
        assert!(paged.stretches(&Book).is_empty(), "nothing until the pointer moves");
        assert!(paged.extend_selection(&Book, 201.0, 110.0));
        assert_eq!(paged.selected_text(&Book).as_deref(), Some("quick brown"));
        // Dragged back before where it began: the same, the other way.
        paged.extend_selection(&Book, 50.0, 110.0);
        assert_eq!(paged.stretches(&Book), [Stretch { page: 0, from: 0, to: 4 }]);
        assert!(paged.select_word(&Book, 160.0, 110.0));
        assert_eq!(paged.selected_text(&Book).as_deref(), Some("brown"));
        assert!(paged.clear_selection() && !paged.clear_selection());
    }

    #[test]
    fn a_held_word_stays_whole_and_a_selection_is_taken_by_its_ends() {
        let mut paged = paged();
        assert_eq!(paged.selection_ends(&Book), None);
        assert!(!paged.draw_from(true), "nothing is selected");
        // A word is held; the finger is lifted where it was: the word.
        assert!(paged.select_word(&Book, 160.0, 110.0));
        assert!(!paged.extend_selection(&Book, 152.0, 110.0));
        assert_eq!(paged.selected_text(&Book).as_deref(), Some("brown"));
        // Drawn out on, it begins where the word does; drawn out to
        // before it, it ends where the word ends.
        assert!(paged.extend_selection(&Book, 72.0, 140.0));
        assert_eq!(paged.selected_text(&Book).as_deref(), Some("brown fox ju"));
        paged.extend_selection(&Book, 50.0, 110.0);
        assert_eq!(paged.selected_text(&Book).as_deref(), Some("The quick brown"));
        // Where handles stand: at the foot of the first letter, and after the last.
        assert_eq!(paged.selection_ends(&Book), Some([Some((50.0, 120.0)), Some((200.0, 120.0))]));
        // Taken by its end, the start staying: now any letter can be the last.
        assert!(paged.draw_from(true));
        paged.extend_selection(&Book, 82.0, 110.0);
        assert_eq!(paged.stretches(&Book), [Stretch { page: 0, from: 0, to: 3 }]);
        // Taken by its start, the end staying; and drawn out past the end.
        assert!(paged.draw_from(false));
        paged.extend_selection(&Book, 201.0, 110.0);
        assert_eq!(paged.stretches(&Book), [Stretch { page: 0, from: 3, to: 15 }]);
        // An end on a page that is not in view has no place on the screen.
        paged.view.go_to_page(1);
        assert_eq!(paged.selection_ends(&Book), Some([None, None]));
    }

    #[test]
    fn a_highlight_is_found_under_a_point() {
        use cogitata_annotations::{HighlightColor, MemoryStore};
        let mut paged = paged();
        let mut marks = Annotations::empty(Box::new(MemoryStore::default()));
        // "quick brown", across two pieces of the first page's first line.
        let (chapter, start, end) = Stretch { page: 0, from: 4, to: 15 }.range(&Book);
        let made = marks.add(chapter, start, end, HighlightColor::ALL[0], "quick brown".into()).unwrap();
        assert_eq!(paged.highlight_at(&marks, &Book, 95.0, 110.0), made);
        assert_eq!(paged.highlight_at(&marks, &Book, 160.0, 110.0), made);
        assert_eq!(paged.highlight_at(&marks, &Book, 60.0, 110.0), None, "\u{201c}The\u{201d} is not marked");
        assert_eq!(paged.highlight_at(&marks, &Book, 95.0, 140.0), None, "nor the next line");
        paged.view.go_to_page(1);
        assert_eq!(paged.highlight_at(&marks, &Book, 95.0, 110.0), None, "nor the next page");
    }

    #[test]
    fn a_selection_goes_on_from_page_to_page() {
        // Pages as wide as the view, one below the other: 600 pixels of
        // page, then 6 of gap. Page 2 begins at 606.
        let arrangement =
            Arrangement { zoom: Zoom::FitWidth, mode: PageMode::One, trim: false, cover: false };
        let mut paged = Paged::new(PageView::new(&Book, arrangement, (400, 600), 1.0));
        // From "brown" on the first page...
        assert!(paged.begin_selection(&Book, 152.0, 110.0));
        paged.extend_selection(&Book, 100.0, 140.0);
        assert_eq!(paged.selected_text(&Book).as_deref(), Some("brown fox jumps"));
        // ...the view moves down while the pointer is held at its edge,
        // and the pointer comes to lie on the second page.
        assert!(paged.view.scroll_by(0.0, 500.0));
        assert!(paged.extend_selection(&Book, 110.0, 606.0 + 110.0 - 500.0));
        assert_eq!(
            paged.stretches(&Book),
            [Stretch { page: 0, from: 10, to: 30 }, Stretch { page: 1, from: 0, to: 6 }],
            "the rest of the first page, and the second up to the pointer"
        );
        assert_eq!(paged.selected_text(&Book).as_deref(), Some("brown fox jumps high Chapte"));
        // Below the last line of a page, in the gap or beyond: to the
        // end of that page's text.
        paged.extend_selection(&Book, 110.0, 606.0 + 400.0 - 500.0);
        assert_eq!(paged.stretches(&Book)[1], Stretch { page: 1, from: 0, to: 35 });
        // Back above where it began: the same the other way round.
        paged.view.scroll_by(0.0, -500.0);
        paged.extend_selection(&Book, 52.0, 110.0);
        assert_eq!(paged.stretches(&Book), [Stretch { page: 0, from: 0, to: 10 }]);
        // Over a page without text (the third): nothing of it, and the
        // pages before it whole.
        assert!(paged.begin_selection(&Book, 52.0, 110.0));
        paged.view.scroll_by(0.0, 1300.0);
        paged.extend_selection(&Book, 200.0, 300.0);
        assert_eq!(paged.selected_text(&Book).unwrap().split_whitespace().count(), 6 + 8);
    }

    #[test]
    fn searches_through_the_book_and_round_its_end() {
        let mut paged = paged();
        let found = paged.search(&Book, "fox");
        assert!(found.contains("1 of 1 on page 1"), "{found}");
        // On: the next page has two; then round to the start again.
        let found = paged.search_next(&Book, true);
        assert!(found.contains("1 of 2 on page 2") && paged.view.current_page() == 1, "{found}");
        assert!(paged.search_next(&Book, true).contains("2 of 2 on page 2"));
        assert!(paged.search_next(&Book, true).contains("1 of 1 on page 1"));
        // And back, to the last one of the page before.
        assert!(paged.search_next(&Book, false).contains("2 of 2 on page 2"));
        assert!(paged.searching());
        // Not there: the search ends.
        assert_eq!(paged.search(&Book, "zebra"), "\u{201c}zebra\u{201d} not found");
        assert!(!paged.searching());
        // A page without text says why nothing can be found on it.
        paged.view.go_to_page(2);
        assert!(paged.search(&Book, "zebra").contains("a scan?"));
    }

    #[test]
    fn links_and_marks() {
        let mut paged = paged();
        paged.view.go_to_page(1);
        assert_eq!(paged.link_at(&Book, 60.0, 110.0), Some(PageAim::Page(2)));
        assert_eq!(paged.link_at(&Book, 200.0, 110.0), None);
        // A highlight tints the page where its text is.
        let mut pixels = vec![0x00ff_ffffu32; 400 * 600];
        let mut canvas = Canvas::new(&mut pixels, 400, 600).unwrap();
        let yellow = Color(255, 255, 0);
        paged.paint_marks(
            &mut canvas,
            &Book,
            &Theme::LIGHT,
            &[(Stretch { page: 1, from: 0, to: 7 }, yellow)],
        );
        assert_ne!(pixels[110 * 400 + 60], 0x00ff_ffff, "over \u{201c}Chapter\u{201d}");
        assert_eq!(pixels[110 * 400 + 150], 0x00ff_ffff, "not over \u{201c}two\u{201d}");
    }
}
