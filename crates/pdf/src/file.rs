//! The structure of a PDF file: where its objects are.
//!
//! A PDF is read from the end: the last lines point at a table of
//! contents (the cross-reference table) that says at which byte each
//! numbered object starts. Newer files keep that table, and most small
//! objects, inside compressed streams. Nothing is read until it is asked
//! for, so opening a large book costs the table and little else.
//!
//! Real files are often slightly broken (a table that points a few bytes
//! off, a missing end). When the table cannot be followed, the file is
//! scanned once for everything that looks like an object instead.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use cogitata_model::{BookError, Result};

use crate::filter;
use crate::object::{Dict, Lexer, Object, ObjectId, Token};
use crate::security::{Locked, Security};
use crate::source::Source;

/// Where an object is.
#[derive(Debug, Clone, Copy)]
enum Entry {
    /// At this byte of the file.
    At(usize),
    /// The `index`th object inside the object stream `stream`.
    In { stream: ObjectId, index: usize },
}

/// A decoded object stream: several objects packed together.
struct Packed {
    data: Vec<u8>,
    /// Where each object starts in `data`.
    offsets: Vec<usize>,
}

/// References are followed at most this deep (a guard against loops).
const MAX_RESOLVE: u32 = 24;
/// An object is first looked for in this many bytes from where it
/// starts; if it turns out to be longer, in more.
const OBJECT_WINDOW: usize = 4096;
/// No object or table is longer than this.
const MAX_WINDOW: usize = 64 << 20;
/// Cached objects beyond this many are dropped and read again if needed.
const CACHE_LIMIT: usize = 20_000;

pub(crate) struct File {
    source: Source,
    entries: HashMap<ObjectId, Entry>,
    pub trailer: Rc<Dict>,
    cache: RefCell<HashMap<ObjectId, Object>>,
    packed: RefCell<HashMap<ObjectId, Rc<Packed>>>,
    /// Where each object was found by going through the whole file:
    /// made the first time the table turns out to be wrong about one.
    scanned: RefCell<Option<HashMap<ObjectId, usize>>>,
    depth: Cell<u32>,
    /// The password the file is opened with; empty for most.
    password: Vec<u8>,
    /// The key of an encrypted file, once it is unlocked.
    security: Option<Security>,
    /// Why an encrypted file is not unlocked.
    locked: Option<Locked>,
    /// The object that is the `/Encrypt` dictionary: its strings are
    /// not encrypted.
    plain: Option<ObjectId>,
    /// Of an encrypted file: which object each stream is, by where its
    /// data starts. The key of a stream is made from that number.
    owners: RefCell<HashMap<usize, (ObjectId, u16)>>,
}

impl std::fmt::Debug for File {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("File")
            .field("bytes", &self.source.len())
            .field("objects", &self.entries.len())
            .finish()
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|window| window == needle)
}

impl File {
    /// A PDF held in memory.
    /// A file in memory that needs a password to be opened.
    #[cfg(test)]
    pub fn load_with(data: Vec<u8>, password: &[u8]) -> Result<Self> {
        Self::new(Source::Memory(data), password)
    }

    pub fn load(data: Vec<u8>) -> Result<Self> {
        Self::new(Source::Memory(data), b"")
    }

    /// A PDF on disk; only what is needed of it is read. `password`
    /// opens a file that is locked with one; most are not, and it is
    /// empty.
    pub fn open(path: &std::path::Path, password: &[u8]) -> Result<Self> {
        Self::new(Source::open(path)?, password)
    }

    fn new(source: Source, password: &[u8]) -> Result<Self> {
        if find(&source.read(0, 1024), b"%PDF-").is_none() {
            return Err(BookError::Format("not a PDF file".into()));
        }
        let mut file = Self {
            source,
            entries: HashMap::new(),
            trailer: Rc::default(),
            cache: RefCell::default(),
            packed: RefCell::default(),
            scanned: RefCell::default(),
            depth: Cell::new(0),
            password: password.to_vec(),
            security: None,
            locked: None,
            plain: None,
            owners: RefCell::default(),
        };
        let read = file.read_tables();
        if read {
            file.unlock();
        }
        if !read || file.root().is_none() || !file.tables_look_right() {
            file.rebuild();
        }
        match file.locked {
            Some(Locked::Password) if file.password.is_empty() => {
                return Err(BookError::Unsupported(
                    "the PDF needs a password: give it with --password".into(),
                ));
            }
            Some(Locked::Password) => {
                return Err(BookError::Unsupported("the password does not open the PDF".into()));
            }
            Some(Locked::Unknown) => {
                return Err(BookError::Unsupported("the PDF is encrypted in a way that is not read".into()));
            }
            None => {}
        }
        if file.root().is_none() {
            return Err(BookError::Format("the PDF has no document catalog".into()));
        }
        Ok(file)
    }

    /// If the file is encrypted, work out its key from the password.
    /// From then on the strings and streams of its objects are
    /// decrypted as they are read.
    fn unlock(&mut self) {
        (self.security, self.locked) = (None, None);
        let (encrypt, own_object) = match self.trailer.get("Encrypt") {
            None | Some(Object::Null) => return,
            Some(Object::Ref(id)) => (self.get(*id), Some(*id)),
            Some(other) => (other.clone(), None),
        };
        // The file's identifier is part of the key (old revisions).
        let id = match self.value(&self.trailer, "ID") {
            Object::Array(parts) => match parts.first().map(|part| self.resolve(part)) {
                Some(Object::String(bytes)) => bytes.to_vec(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let security = match encrypt.as_dict() {
            Some(encrypt) => Security::new(self, encrypt, &id, &self.password),
            None => Err(Locked::Unknown),
        };
        match security {
            Ok(security) => self.security = Some(security),
            Err(locked) => self.locked = Some(locked),
        }
        // What was read so far was read as it lies in the file.
        self.cache.borrow_mut().clear();
        self.packed.borrow_mut().clear();
        self.plain = own_object;
    }

    /// An object of an encrypted file as it reads: its strings
    /// decrypted, in whatever arrays and dictionaries they are.
    fn unlocked(security: &Security, id: ObjectId, generation: u16, object: &Object) -> Object {
        let unlocked = |object: &Object| Self::unlocked(security, id, generation, object);
        let dict = |dict: &Dict| {
            Rc::new(Dict(dict.0.iter().map(|(key, value)| (Rc::clone(key), unlocked(value))).collect()))
        };
        match object {
            Object::String(bytes) => Object::String(security.string(id, generation, bytes).into()),
            Object::Array(items) => Object::Array(items.iter().map(unlocked).collect()),
            Object::Dict(entries) => Object::Dict(dict(entries)),
            Object::Stream(entries, start) => Object::Stream(dict(entries), *start),
            other => other.clone(),
        }
    }

    /// Read something that starts at `offset` and whose length is not
    /// known beforehand: `parse` is given more and more of the file
    /// until it succeeds or there is no more to give. It returns `None`
    /// when it ran out of bytes.
    fn windowed<T>(&self, offset: usize, mut parse: impl FnMut(&[u8], bool) -> Option<T>) -> Option<T> {
        let mut size = OBJECT_WINDOW;
        loop {
            let window = self.source.read(offset, size);
            let whole = offset + window.len() >= self.source.len() || size >= MAX_WINDOW;
            if let Some(found) = parse(&window, whole) {
                return Some(found);
            }
            if whole {
                return None;
            }
            size *= 8;
        }
    }

    /// The document catalog: the root of everything.
    pub fn root(&self) -> Option<Rc<Dict>> {
        self.dict(self.trailer.get("Root")?)
    }

    /// Follow the cross-reference tables from the end of the file back.
    /// Returns whether they could be read.
    fn read_tables(&mut self) -> bool {
        let length = self.source.len();
        let tail_start = length.saturating_sub(2048);
        let tail = self.source.read(tail_start, 2048).into_owned();
        let Some(at) = rfind(&tail, b"startxref") else {
            return false;
        };
        let mut lexer = Lexer::new(&tail, at + b"startxref".len());
        let mut next = lexer.object().and_then(|o| o.as_int()).and_then(|o| usize::try_from(o).ok());
        let mut seen = Vec::new();
        let mut first = true;
        while let Some(offset) = next.filter(|offset| *offset < length && !seen.contains(offset)) {
            seen.push(offset);
            // A section that cannot be read leaves the table with holes
            // (the pages of the book may all be in an older section):
            // the caller makes the table anew from the file itself.
            let Some(trailer) = self.read_table(offset) else {
                return false;
            };
            // The newest table is read first and wins.
            if first {
                self.trailer = Rc::clone(&trailer);
                first = false;
            }
            // A classic table may point at a stream with more entries.
            let hybrid =
                trailer.get("XRefStm").and_then(Object::as_int).and_then(|o| usize::try_from(o).ok());
            if let Some(offset) = hybrid.filter(|offset| *offset < length) {
                self.read_table(offset);
            }
            next = trailer.get("Prev").and_then(Object::as_int).and_then(|o| usize::try_from(o).ok());
        }
        !first
    }

    /// Whether the table points at the objects it says it does. Some
    /// writers number its entries wrongly (off by one is common); every
    /// object would then be another one. A sample is enough to tell:
    /// sixteen objects spread over the whole table, the same ones each
    /// time the file is opened. (A single wrong entry that the sample
    /// misses is put right when the object is asked for: see `get`.)
    fn tables_look_right(&self) -> bool {
        let root = match self.trailer.get("Root") {
            Some(Object::Ref(id)) => Some(*id),
            _ => None,
        };
        let mut ids: Vec<ObjectId> = self.entries.keys().copied().collect();
        ids.sort_unstable();
        let apart = ids.len().div_ceil(16).max(1);
        let sample = ids.into_iter().step_by(apart).chain(root);
        for id in sample {
            if let Some(&Entry::At(offset)) = self.entries.get(&id) {
                if self.object_at(offset).is_none_or(|(found, _)| found != id) {
                    return false;
                }
            }
        }
        true
    }

    /// One cross-reference section, table or stream; returns its trailer.
    fn read_table(&mut self, offset: usize) -> Option<Rc<Dict>> {
        let classic = Lexer::new(&self.source.read(offset, 16), 0).keyword(b"xref");
        if classic {
            // The table's length is not known before its end is found.
            let mut found: Vec<(ObjectId, usize)> = Vec::new();
            let trailer = self.windowed(offset, |window, whole| {
                found.clear();
                let mut lexer = Lexer::new(window, 0);
                lexer.keyword(b"xref");
                // Running out of window is told apart from a broken
                // table by whether there was more of the file to see.
                let complete = |value: Option<Object>| if whole { Some(value) } else { value.map(Some) };
                loop {
                    if lexer.keyword(b"trailer") {
                        let dict = lexer.object().and_then(|object| object.as_dict().cloned());
                        // The dictionary may be cut off by the window too.
                        return if lexer.pos + 2 >= window.len() && !whole { None } else { Some(dict) };
                    }
                    let Some(first) = complete(lexer.object())?
                        .and_then(|o| o.as_int())
                        .and_then(|n| ObjectId::try_from(n).ok())
                    else {
                        return Some(None);
                    };
                    let Some(count) = complete(lexer.object())?.and_then(|o| o.as_int()) else {
                        return Some(None);
                    };
                    for index in 0..count.clamp(0, 10_000_000) as u32 {
                        let Some(position) = complete(lexer.object())?.and_then(|o| o.as_int()) else {
                            return Some(None);
                        };
                        complete(lexer.object())?;
                        let in_use = match lexer.token() {
                            Some(token) => token == Token::Keyword(b"n"),
                            None if whole => return Some(None),
                            None => return None,
                        };
                        if let (true, Ok(position)) = (in_use, usize::try_from(position)) {
                            found.push((first + index, position));
                        }
                    }
                }
            })??;
            for (id, position) in found {
                self.entries.entry(id).or_insert(Entry::At(position));
            }
            return Some(trailer);
        }
        // A cross-reference stream: the table as binary records.
        let (_, object) = self.object_at(offset)?;
        let Object::Stream(dict, start) = &object else {
            return None;
        };
        let data = self.stream_data(dict, *start)?;
        let widths: Vec<usize> =
            dict.get("W")?.as_array()?.iter().map(|w| w.as_int().unwrap_or(0).clamp(0, 8) as usize).collect();
        let [w1, w2, w3] = widths[..] else {
            return None;
        };
        let size = dict.get("Size").and_then(Object::as_int).unwrap_or(0);
        let index: Vec<i64> = match dict.get("Index").and_then(Object::as_array) {
            Some(pairs) => pairs.iter().filter_map(Object::as_int).collect(),
            None => vec![0, size],
        };
        let field = |bytes: &[u8]| bytes.iter().fold(0u64, |value, &byte| (value << 8) | u64::from(byte));
        let mut records = data.chunks_exact(w1 + w2 + w3);
        for pair in index.as_chunks::<2>().0 {
            for number in pair[0]..pair[0].saturating_add(pair[1]) {
                let Some(record) = records.next() else { break };
                let kind = if w1 == 0 { 1 } else { field(&record[..w1]) };
                let (second, third) = (field(&record[w1..w1 + w2]), field(&record[w1 + w2..]));
                let entry = match kind {
                    1 => Entry::At(second as usize),
                    2 => Entry::In { stream: second as ObjectId, index: third as usize },
                    _ => continue,
                };
                if let Ok(number) = ObjectId::try_from(number) {
                    self.entries.entry(number).or_insert(entry);
                }
            }
        }
        Some(Rc::clone(dict))
    }

    /// Go through the whole file and tell `each` of every object in it
    /// ("N G obj"), in the order they lie: its number, where it starts
    /// and what it is. Returns where the last "trailer" is, if any.
    fn scan(&self, mut each: impl FnMut(ObjectId, usize, &Object)) -> Option<usize> {
        let mut last_trailer: Option<usize> = None;
        // The file is gone through in pieces; each is read with a few
        // bytes of the one before, so that nothing is missed at a seam.
        const PIECE: usize = 1 << 20;
        const SEAM: usize = 32;
        let length = self.source.len();
        let mut piece_start = 0;
        while piece_start < length {
            let read_from = piece_start.saturating_sub(SEAM);
            let piece = self.source.read(read_from, PIECE + (piece_start - read_from) + 8).into_owned();
            let skip = piece_start - read_from;
            let mut at = skip;
            while let Some(found) = find(&piece[at.min(piece.len())..], b"obj") {
                let keyword = at + found;
                at = keyword + 3;
                if keyword >= skip + PIECE {
                    break;
                }
                // "trailer" does not contain "obj"; it is looked for apart.
                // Walk back over "N G " to the start of the line.
                let before = &piece[keyword.saturating_sub(24)..keyword];
                let line = before.iter().rposition(|&b| b == b'\n' || b == b'\r').map_or(0, |i| i + 1);
                let start = read_from + keyword - (before.len() - line);
                if let Some((id, object)) = self.object_at(start) {
                    each(id, start, &object);
                }
            }
            if let Some(found) = rfind(&piece, b"trailer") {
                last_trailer = Some(read_from + found);
            }
            piece_start += PIECE;
        }
        last_trailer
    }

    /// An object that is not where the table says: look for it in the
    /// file itself. The file is gone through once, the first time.
    fn found_by_scan(&self, id: ObjectId) -> Option<Object> {
        if self.scanned.borrow().is_none() {
            let mut places = HashMap::new();
            self.scan(|id, start, _| {
                places.insert(id, start);
            });
            *self.scanned.borrow_mut() = Some(places);
        }
        let start = *self.scanned.borrow().as_ref()?.get(&id)?;
        self.object_at(start).map(|(_, object)| object)
    }

    /// The table is unusable: find every "N G obj" in the file. Later
    /// definitions of a number replace earlier ones, as in an update.
    fn rebuild(&mut self) {
        self.entries.clear();
        self.cache.borrow_mut().clear();
        // What was decoded through the old table is not to be trusted.
        self.packed.borrow_mut().clear();
        // The objects are looked at as they lie in the file.
        (self.security, self.locked) = (None, None);
        self.owners.borrow_mut().clear();
        let mut trailer: Option<Rc<Dict>> = None;
        let mut streams = Vec::new();
        let mut entries = HashMap::new();
        let last_trailer = self.scan(|id, start, object| {
            entries.insert(id, Entry::At(start));
            if let Some(dict) = object.as_dict() {
                match dict.get("Type").and_then(Object::as_name) {
                    Some("ObjStm") => streams.push(id),
                    // A cross-reference stream's dictionary is a trailer.
                    Some("XRef") if dict.get("Root").is_some() => trailer = Some(Rc::clone(dict)),
                    Some("Catalog") if trailer.is_none() => {
                        trailer = Some(Rc::new(Dict(vec![("Root".into(), Object::Ref(id))])));
                    }
                    _ => {}
                }
            }
        });
        self.entries = entries;
        // The trailer written last in the file, if it can be read,
        // says more than what the objects let guess.
        if let Some(found) = last_trailer {
            let dict = self.windowed(found + 7, |window, whole| {
                let mut lexer = Lexer::new(window, 0);
                let object = lexer.object();
                (whole || lexer.pos + 2 < window.len()).then_some(object)
            });
            if let Some(dict) = dict.flatten().and_then(|object| object.as_dict().cloned()) {
                if dict.get("Root").is_some() {
                    trailer = Some(dict);
                }
            }
        }
        // An encrypted file is unlocked before its object streams are
        // looked into: they are encrypted too.
        self.trailer = trailer.clone().unwrap_or_default();
        self.unlock();
        // The objects inside object streams are not found by scanning.
        let mut inside = Vec::new();
        for stream in streams {
            if let Some(packed) = self.packed(stream) {
                let ids = self.packed_ids(stream).unwrap_or_default();
                for (index, id) in ids.into_iter().enumerate().take(packed.offsets.len()) {
                    self.entries.entry(id).or_insert(Entry::In { stream, index });
                    inside.push(id);
                }
            }
        }
        // The catalog itself may be one of them.
        if trailer.is_none() {
            let is_catalog = |id: &ObjectId| {
                self.get(*id)
                    .as_dict()
                    .is_some_and(|d| d.get("Type").and_then(Object::as_name) == Some("Catalog"))
            };
            if let Some(id) = inside.into_iter().find(is_catalog) {
                self.trailer = Rc::new(Dict(vec![("Root".into(), Object::Ref(id))]));
            }
        }
    }

    /// Read "N G obj ..." at an offset: the object's number and value.
    fn object_at(&self, offset: usize) -> Option<(ObjectId, Object)> {
        self.windowed(offset, |window, whole| {
            let mut lexer = Lexer::new(window, 0);
            let header = (|| {
                let id = ObjectId::try_from(lexer.object()?.as_int()?).ok()?;
                let generation = lexer.object()?.as_int()?;
                lexer.keyword(b"obj").then_some((id, generation as u16))
            })();
            let Some((id, generation)) = header else {
                // Not an object here at all: more bytes will not help.
                return Some(None);
            };
            let object = lexer.object();
            let is_stream = matches!(object, Some(Object::Dict(_))) && lexer.keyword(b"stream");
            // If the reading came near the end of what was given, the
            // object may have been cut off: ask for more.
            if lexer.pos + 16 >= window.len() && !whole {
                return None;
            }
            let Some(mut object) = object else {
                return Some(None);
            };
            // In an encrypted file the strings are decrypted here, once
            // for all who read the object. The cross-reference stream
            // and the dictionary that describes the encryption are not
            // encrypted.
            let table = object
                .as_dict()
                .is_some_and(|dict| is_stream && dict.get("Type").and_then(Object::as_name) == Some("XRef"));
            let security = self.security.as_ref().filter(|_| !table && self.plain != Some(id));
            if let Some(security) = security {
                object = Self::unlocked(security, id, generation, &object);
            }
            if let (Object::Dict(dict), true) = (&object, is_stream) {
                // The data starts after the end of the "stream" line.
                let mut start = lexer.pos;
                if window.get(start) == Some(&b'\r') {
                    start += 1;
                }
                if window.get(start) == Some(&b'\n') {
                    start += 1;
                }
                if security.is_some() {
                    self.owners.borrow_mut().insert(offset + start, (id, generation));
                }
                return Some(Some((id, Object::Stream(Rc::clone(dict), offset + start))));
            }
            Some(Some((id, object)))
        })
        .flatten()
    }

    /// An object by its number; `Null` if there is none.
    pub fn get(&self, id: ObjectId) -> Object {
        if let Some(object) = self.cache.borrow().get(&id) {
            return object.clone();
        }
        if self.depth.get() >= MAX_RESOLVE {
            return Object::Null;
        }
        self.depth.set(self.depth.get() + 1);
        let object = match self.entries.get(&id) {
            // One entry of a table can be wrong where the others are
            // right: what lies there is then another object, or none.
            // The object is looked for in the file; if it is nowhere,
            // what the table points at is taken as it is.
            Some(&Entry::At(offset)) => match self.object_at(offset) {
                Some((found, object)) if found == id => Some(object),
                other => self.found_by_scan(id).or(other.map(|(_, object)| object)),
            },
            Some(&Entry::In { stream, index }) => self.packed(stream).and_then(|packed| {
                let start = *packed.offsets.get(index)?;
                Lexer::new(&packed.data, start).object()
            }),
            None => None,
        };
        self.depth.set(self.depth.get() - 1);
        let object = object.unwrap_or(Object::Null);
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(id, object.clone());
        object
    }

    /// The object stream `id`, decoded.
    fn packed(&self, id: ObjectId) -> Option<Rc<Packed>> {
        if let Some(packed) = self.packed.borrow().get(&id) {
            return Some(Rc::clone(packed));
        }
        let Some(&Entry::At(offset)) = self.entries.get(&id) else {
            return None;
        };
        // An object stream is only the object of that number: a wrong
        // entry must not pass another stream off as it.
        let (found, Object::Stream(dict, start)) = self.object_at(offset)? else {
            return None;
        };
        if found != id {
            return None;
        }
        let data = self.stream_data(&dict, start)?;
        let count = self.int(dict.get("N")?)?.clamp(0, 1_000_000) as usize;
        let first = usize::try_from(self.int(dict.get("First")?)?).ok()?;
        // The stream begins with pairs: object number, offset after `first`.
        let mut lexer = Lexer::new(&data, 0);
        let mut offsets = Vec::with_capacity(count);
        for _ in 0..count {
            lexer.object()?;
            offsets.push(first + usize::try_from(lexer.object()?.as_int()?).ok()?);
        }
        let packed = Rc::new(Packed { data, offsets });
        let mut all = self.packed.borrow_mut();
        // Decoded streams are large; keep only a few.
        if all.len() >= 8 {
            all.clear();
        }
        all.insert(id, Rc::clone(&packed));
        Some(packed)
    }

    /// The numbers of the objects in an object stream, in order.
    fn packed_ids(&self, id: ObjectId) -> Option<Vec<ObjectId>> {
        let packed = self.packed(id)?;
        let mut lexer = Lexer::new(&packed.data, 0);
        let mut ids = Vec::with_capacity(packed.offsets.len());
        for _ in 0..packed.offsets.len() {
            ids.push(ObjectId::try_from(lexer.object()?.as_int()?).ok()?);
            lexer.object()?;
        }
        Some(ids)
    }

    /// Follow a reference (or a chain of them) to the object itself.
    pub fn resolve(&self, object: &Object) -> Object {
        let mut current = object.clone();
        for _ in 0..8 {
            match current {
                Object::Ref(id) => current = self.get(id),
                other => return other,
            }
        }
        Object::Null
    }

    /// The value of a dictionary entry, with references followed.
    pub fn value(&self, dict: &Dict, key: &str) -> Object {
        dict.get(key).map_or(Object::Null, |object| self.resolve(object))
    }

    pub fn dict(&self, object: &Object) -> Option<Rc<Dict>> {
        self.resolve(object).as_dict().cloned()
    }

    pub fn int(&self, object: &Object) -> Option<i64> {
        self.resolve(object).as_int()
    }

    /// The data of a stream as stored, before any decoding.
    pub fn raw_stream(&self, dict: &Dict, start: usize) -> Vec<u8> {
        let data = self.stored_stream(dict, start);
        let Some(security) = &self.security else {
            return data;
        };
        // A stream may say that it is not encrypted where the others
        // are: a filter "Crypt" with no name, or with the name Identity.
        let crypt = self.filters(dict).iter().position(|name| &**name == "Crypt");
        if let Some(index) = crypt {
            let params = match self.value(dict, "DecodeParms") {
                Object::Dict(own) if index == 0 => Some(own),
                Object::Array(all) => all.get(index).and_then(|own| self.dict(own)),
                _ => None,
            };
            let name = params.map(|params| self.value(&params, "Name"));
            if name.as_ref().and_then(Object::as_name).is_none_or(|name| name == "Identity") {
                return data;
            }
        }
        match self.owners.borrow().get(&start) {
            Some(&(id, generation)) => security.stream(id, generation, data),
            None => data,
        }
    }

    /// The data of a stream as it lies in the file.
    fn stored_stream(&self, dict: &Dict, start: usize) -> Vec<u8> {
        let declared = dict
            .get("Length")
            .and_then(|length| self.int(length))
            .and_then(|length| usize::try_from(length).ok());
        // Trust the declared length only if "endstream" follows it.
        if let Some(length) = declared.filter(|&length| start.saturating_add(length) <= self.source.len()) {
            let mut data = self.source.read(start, length + 16).into_owned();
            let after = data.get(length..).unwrap_or(&[]);
            if after.iter().skip_while(|b| b.is_ascii_whitespace()).take(9).eq(b"endstream") {
                data.truncate(length);
                return data;
            }
        }
        // Otherwise the data runs to the next "endstream".
        let found = self.windowed(start, |window, whole| match find(window, b"endstream") {
            Some(end) => Some(window[..end].to_vec()),
            None if whole => Some(window.to_vec()),
            None => None,
        });
        let mut data = found.unwrap_or_default();
        if data.ends_with(b"\n") {
            data.pop();
        }
        if data.ends_with(b"\r") {
            data.pop();
        }
        data
    }

    /// The names of a stream's filters, outermost first.
    pub fn filters(&self, dict: &Dict) -> Vec<Rc<str>> {
        match self.value(dict, "Filter") {
            Object::Name(name) => vec![name],
            Object::Array(names) => {
                names.iter().filter_map(|name| self.resolve(name).as_name().map(Rc::from)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The decoded data of a stream; `None` if it uses a filter that
    /// cannot be undone here (an image format).
    pub fn stream_data(&self, dict: &Dict, start: usize) -> Option<Vec<u8>> {
        let filters = self.filters(dict);
        let params = self.value(dict, "DecodeParms");
        let mut data = self.raw_stream(dict, start);
        for (index, name) in filters.iter().enumerate() {
            let own = match &params {
                Object::Dict(own) if index == 0 => Some(Rc::clone(own)),
                Object::Array(all) => all.get(index).and_then(|own| self.dict(own)),
                _ => None,
            };
            data = filter::decode(name, &data, own.as_deref())?;
        }
        Some(data)
    }

    /// The decoded data of a stream object (or of the object a reference
    /// leads to).
    pub fn stream(&self, object: &Object) -> Option<Vec<u8>> {
        match self.resolve(object) {
            Object::Stream(dict, start) => self.stream_data(&dict, start),
            _ => None,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Build a PDF from object bodies (numbered from 1), with a classic
    /// cross-reference table. Object 1 must be the catalog.
    pub(crate) fn build(objects: &[&[u8]]) -> Vec<u8> {
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (index, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n", index + 1).as_bytes());
            out.extend(*body);
            out.extend(b"\nendobj\n");
        }
        let table = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
        for offset in offsets {
            out.extend(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend(
            format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1)
                .as_bytes(),
        );
        out
    }

    pub(crate) fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        out.extend(data);
        out.extend(b"\nendstream");
        out
    }

    #[test]
    fn reads_objects_through_the_table() {
        let content = stream("", b"BT ET");
        let file = File::load(build(&[
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Count 0 /Extra 3 0 R >>",
            &content,
        ]))
        .unwrap();
        let root = file.root().unwrap();
        assert_eq!(root.get("Type").and_then(Object::as_name), Some("Catalog"));
        let pages = file.dict(root.get("Pages").unwrap()).unwrap();
        assert_eq!(file.value(&pages, "Count"), Object::Int(0));
        assert_eq!(file.stream(pages.get("Extra").unwrap()).unwrap(), b"BT ET");
        assert_eq!(file.get(99), Object::Null);
    }

    #[test]
    fn repairs_a_file_whose_table_is_wrong() {
        let mut data = build(&[b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Count 7 >>"]);
        // Shift everything: all offsets are now wrong.
        data.splice(9..9, b"% a comment that moves every object\n".iter().copied());
        let file = File::load(data).unwrap();
        let pages = file.dict(file.root().unwrap().get("Pages").unwrap()).unwrap();
        assert_eq!(file.value(&pages, "Count"), Object::Int(7));
        // And one with no table or trailer at all.
        let bare = b"%PDF-1.5\n1 0 obj\n<< /Type /Catalog >>\nendobj\n".to_vec();
        assert!(File::load(bare).unwrap().root().is_some());
    }

    #[test]
    fn reads_compressed_tables_and_object_streams() {
        // Objects 1 and 2 live inside object stream 3; the table is stream 4.
        let (catalog, pages) = ("<< /Type /Catalog /Pages 2 0 R >> ", "<< /Type /Pages /Count 5 >>");
        let header = format!("1 0 2 {} ", catalog.len());
        let first = header.len();
        let packed_text = format!("{header}{catalog}{pages}");
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(packed_text.as_bytes(), 6);
        let mut out = b"%PDF-1.5\n".to_vec();
        let at_3 = out.len();
        out.extend(b"3 0 obj\n");
        out.extend(stream(&format!("/Type /ObjStm /N 2 /First {first} /Filter /FlateDecode"), &packed));
        out.extend(b"\nendobj\n");
        let at_4 = out.len();
        // Records: type (1 byte), field 2 (2 bytes), field 3 (1 byte).
        let mut records = vec![0, 0, 0, 0];
        records.extend([2, 0, 3, 0, 2, 0, 3, 1]);
        records.extend([1, (at_3 >> 8) as u8, at_3 as u8, 0, 1, (at_4 >> 8) as u8, at_4 as u8, 0]);
        out.extend(b"4 0 obj\n");
        out.extend(stream("/Type /XRef /Size 5 /W [1 2 1] /Root 1 0 R", &records));
        out.extend(format!("\nendobj\nstartxref\n{at_4}\n%%EOF\n").as_bytes());

        let file = File::load(out.clone()).unwrap();
        let pages = file.dict(file.root().unwrap().get("Pages").unwrap()).unwrap();
        assert_eq!(file.value(&pages, "Count"), Object::Int(5));
        // The same file with its end cut off is repaired by scanning.
        out.truncate(at_4 + 20);
        let repaired = File::load(out).unwrap();
        let pages = repaired.dict(repaired.root().unwrap().get("Pages").unwrap()).unwrap();
        assert_eq!(repaired.value(&pages, "Count"), Object::Int(5));
    }

    #[test]
    fn repairs_a_table_that_is_numbered_wrongly() {
        // The table claims to start at object 1 but lists object 0 first:
        // every entry is one off.
        let data = build(&[b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Count 3 >>"]);
        let text = String::from_utf8(data).unwrap().replace("xref\n0 3\n", "xref\n1 3\n");
        let file = File::load(text.into_bytes()).unwrap();
        let pages = file.dict(file.root().unwrap().get("Pages").unwrap()).unwrap();
        assert_eq!(file.value(&pages, "Count"), Object::Int(3));
    }

    /// `build`, and then an update: object `changed` again with a new
    /// body, in a second table that points back at the first.
    fn updated(objects: &[&[u8]], changed: usize, body: &str) -> (Vec<u8>, usize) {
        let mut out = build(objects);
        let first_table = String::from_utf8_lossy(&out).rfind("xref\n0 ").unwrap();
        let at = out.len();
        out.extend(format!("{changed} 0 obj\n{body}\nendobj\n").as_bytes());
        let table = out.len();
        out.extend(format!("xref\n{changed} 1\n{at:010} 00000 n \n").as_bytes());
        let size = objects.len() + 1;
        out.extend(
            format!(
                "trailer\n<< /Size {size} /Root 1 0 R /Prev {first_table} >>\nstartxref\n{table}\n%%EOF\n"
            )
            .as_bytes(),
        );
        (out, first_table)
    }

    #[test]
    fn an_older_table_that_cannot_be_read_is_made_anew() {
        let objects: [&[u8]; 2] = [b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Count 4 >>"];
        let (data, first_table) = updated(&objects, 1, "<< /Type /Catalog /Pages 2 0 R /Lang (en) >>");
        let count = |data: Vec<u8>| {
            let file = File::load(data).unwrap();
            let pages = file.dict(file.root()?.get("Pages")?)?;
            Some(file.value(&pages, "Count"))
        };
        assert_eq!(count(data.clone()), Some(Object::Int(4)));
        // The newest table has the catalog and points at the older one
        // some bytes off: the pages are only in the older one.
        let text = String::from_utf8(data).unwrap();
        for wrong in [first_table + 3, first_table - 5, first_table + 11] {
            let damaged = text.replace(&format!("/Prev {first_table}"), &format!("/Prev {wrong}"));
            assert_eq!(count(damaged.into_bytes()), Some(Object::Int(4)), "/Prev {wrong}");
        }
    }

    #[test]
    fn one_wrong_entry_of_a_table_is_put_right() {
        // Forty objects; the entry of one of them points into another.
        let mut bodies = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string()];
        bodies.extend((2..=40).map(|number| format!("<< /Number {number} >>")));
        let bodies: Vec<&[u8]> = bodies.iter().map(|body| body.as_bytes()).collect();
        let good = build(&bodies);
        let text = String::from_utf8(good).unwrap();
        let (at_23, at_24) = (text.find("23 0 obj").unwrap(), text.find("24 0 obj").unwrap());
        for wrong in [at_24, at_23 + 4, 3] {
            let damaged = text.replace(&format!("{at_23:010} 00000 n"), &format!("{wrong:010} 00000 n"));
            assert_ne!(damaged, text);
            // The same each time the file is opened.
            for _ in 0..8 {
                let file = File::load(damaged.clone().into_bytes()).unwrap();
                for number in 2..=40 {
                    let object = file.get(number);
                    assert_eq!(file.value(object.as_dict().unwrap(), "Number"), Object::Int(number.into()));
                }
            }
        }
    }

    #[test]
    fn a_rebuilt_table_does_not_keep_what_the_wrong_one_decoded() {
        let mut file = File::load(build(&[b"<< /Type /Catalog >>"])).unwrap();
        file.packed.borrow_mut().insert(7, Rc::new(Packed { data: b"junk".to_vec(), offsets: vec![0] }));
        file.rebuild();
        assert!(file.packed.borrow().is_empty());
        assert!(file.root().is_some());
        // An object stream is not taken from an entry that points at
        // another object.
        let other = stream("/Type /ObjStm /N 1 /First 4", b"9 0 << /Stolen true >>");
        let mut file = File::load(build(&[b"<< /Type /Catalog >>", &other])).unwrap();
        let at = *file.entries.get(&2).unwrap();
        file.entries.insert(5, at);
        assert!(file.packed(5).is_none());
        assert!(file.packed(2).is_some());
    }

    #[test]
    fn rejects_what_it_cannot_read() {
        assert!(matches!(File::load(b"<html>".to_vec()), Err(BookError::Format(_))));
        assert!(matches!(File::load(b"%PDF-1.4\nnothing here".to_vec()), Err(BookError::Format(_))));
        let encrypted = build(&[b"<< /Type /Catalog >>"]);
        let encrypted =
            String::from_utf8(encrypted).unwrap().replace("/Root 1 0 R", "/Root 1 0 R /Encrypt << /V 1 >>");
        assert!(matches!(File::load(encrypted.into_bytes()), Err(BookError::Unsupported(_))));
        // A stream whose declared length is wrong is cut at "endstream".
        let mut bad = stream("", b"real data");
        let bad_text = String::from_utf8(bad.clone()).unwrap().replace("/Length 9", "/Length 500");
        bad = bad_text.into_bytes();
        let file = File::load(build(&[b"<< /Type /Catalog /S 2 0 R >>", &bad])).unwrap();
        assert_eq!(file.stream(file.root().unwrap().get("S").unwrap()).unwrap(), b"real data");
    }
}
