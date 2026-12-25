use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::rc::Rc;

use cogitata_css::Stylesheet;
use cogitata_markup::{parse_bytes, Syntax};
use cogitata_model::{BookError, BookSource, Chapter, LinkTarget, Metadata, Result, Target, TocEntry};

use crate::container::{Container, DirContainer, ZipContainer};
use crate::flow::{build_chapter, Resolver};
use crate::path::{is_external, resolve};
use crate::{package, toc};

/// An opened EPUB book.
///
/// Generic over its [`Container`], so the same code reads `.epub` files,
/// unpacked directories and in-memory archives.
pub struct EpubBook<C> {
    container: C,
    metadata: Metadata,
    toc: Vec<TocEntry>,
    /// Container paths of the content documents, in reading order.
    spine: Vec<String>,
    chapter_by_path: HashMap<String, usize>,
    /// Parsed external style sheets, shared by the chapters that link them.
    stylesheets: RefCell<HashMap<String, Rc<Stylesheet>>>,
}

impl<C> std::fmt::Debug for EpubBook<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EpubBook")
            .field("metadata", &self.metadata)
            .field("chapters", &self.spine.len())
            .finish()
    }
}

impl EpubBook<ZipContainer<BufReader<File>>> {
    /// Open a `.epub` file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_container(ZipContainer::open(path.as_ref())?)
    }
}

impl EpubBook<DirContainer> {
    /// Open an unpacked EPUB directory.
    pub fn open_dir(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_container(DirContainer::new(path.as_ref()))
    }
}

impl<C: Container> EpubBook<C> {
    pub fn from_container(container: C) -> Result<Self> {
        let mut package = package::load(&container)?;
        // Tolerate packages that list files the archive does not contain.
        package.spine.retain(|path| container.size(path).is_some());
        if package.spine.is_empty() {
            return Err(BookError::Format("none of the listed chapters exist".into()));
        }
        let chapter_by_path: HashMap<String, usize> =
            package.spine.iter().enumerate().map(|(index, path)| (path.clone(), index)).collect();

        // Prefer the EPUB 3 navigation document, fall back to the NCX, and
        // finally to a plain list of chapters.
        let read_toc = |path: &Option<String>, parse: fn(&[u8], toc::ResolveTarget<'_>) -> Vec<TocEntry>| {
            let path = path.as_deref()?;
            let bytes = container.read(path).ok()?;
            let entries = parse(&bytes, &|href| internal_target(&chapter_by_path, path, href));
            (!entries.is_empty()).then_some(entries)
        };
        let toc = read_toc(&package.nav, toc::parse_nav)
            .or_else(|| read_toc(&package.ncx, toc::parse_ncx))
            .unwrap_or_else(|| {
                (0..package.spine.len())
                    .map(|chapter| TocEntry {
                        // The reader names it: a section, by its number.
                        title: String::new(),
                        target: Target { chapter, anchor: None },
                        children: Vec::new(),
                    })
                    .collect()
            });

        Ok(Self {
            container,
            metadata: package.metadata,
            toc,
            spine: package.spine,
            chapter_by_path,
            stylesheets: RefCell::new(HashMap::new()),
        })
    }

    fn stylesheet(&self, path: &str) -> Rc<Stylesheet> {
        if let Some(sheet) = self.stylesheets.borrow().get(path) {
            return Rc::clone(sheet);
        }
        // A missing or broken style sheet must not make a chapter unreadable.
        let source = self.container.read(path).unwrap_or_default();
        let sheet = Rc::new(Stylesheet::parse(&String::from_utf8_lossy(&source)));
        self.stylesheets.borrow_mut().insert(path.to_owned(), Rc::clone(&sheet));
        sheet
    }
}

fn internal_target(chapters: &HashMap<String, usize>, base: &str, href: &str) -> Option<Target> {
    if is_external(href) {
        return None;
    }
    let reference = resolve(base, href);
    chapters.get(&reference.path).map(|&chapter| Target { chapter, anchor: reference.fragment })
}

/// Resolves the references of one chapter against the book's structure.
struct ChapterResolver<'a> {
    chapters: &'a HashMap<String, usize>,
    base: &'a str,
}

impl Resolver for ChapterResolver<'_> {
    fn link(&self, href: &str) -> Option<LinkTarget> {
        if is_external(href) {
            return Some(LinkTarget::External(href.to_owned()));
        }
        internal_target(self.chapters, self.base, href).map(LinkTarget::Internal)
    }

    fn image(&self, src: &str) -> Option<String> {
        (!is_external(src)).then(|| resolve(self.base, src).path)
    }
}

impl<C: Container> BookSource for EpubBook<C> {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.toc
    }

    fn chapter_count(&self) -> usize {
        self.spine.len()
    }

    fn chapter(&self, index: usize) -> Result<Chapter> {
        let path = self.spine.get(index).ok_or_else(|| BookError::NotFound(format!("chapter {index}")))?;
        let document = parse_bytes(&self.container.read(path)?, Syntax::Html);
        let root = document.root();

        // Style sheets in document order: linked files and <style> blocks.
        let mut sheets = Vec::new();
        if let Some(head) = root.find("head") {
            for node in head.descendants() {
                match node.local_name() {
                    "link"
                        if node
                            .attr("rel")
                            .is_some_and(|rel| rel.to_ascii_lowercase().contains("stylesheet")) =>
                    {
                        if let Some(href) = node.attr("href").filter(|href| !is_external(href)) {
                            sheets.push(self.stylesheet(&resolve(path, href).path));
                        }
                    }
                    "style" => sheets.push(Rc::new(Stylesheet::parse(&node.text()))),
                    _ => {}
                }
            }
        }
        let resolver = ChapterResolver { chapters: &self.chapter_by_path, base: path };
        Ok(build_chapter(root, &sheets, &resolver))
    }

    fn chapter_weight(&self, index: usize) -> u64 {
        self.spine.get(index).and_then(|path| self.container.size(path)).unwrap_or(1).max(1)
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        self.container.read(path)
    }
}
