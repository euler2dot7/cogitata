# cogitata: the manual

A fast, small reader for EPUB, FB2, PDF and DjVu books on Linux, written from scratch in Rust.
This is the full description of the program for Linux: what it does, its keys, how it is built
and how it is made. The Android app has its own, [android/README.md](../android/README.md).

PDF (`crates/pdf`) and DjVu (`crates/djvu`) pages are drawn by this project's own code.

* Opens a book and shows the first page in about 20 ms; turns a page in about 1 ms.
* Uses 10-30 MB of memory, whatever the size of the book.
* One 6 MB binary, text typeface included. No web engine, no GPU, no network access at all.
* Tables of EPUB and FB2 books as grids, in the window and in the terminal: the columns
  share the width of the page, text wraps in its cell, a page ends between two rows. A
  wide table is set in a smaller size; a row of many lines goes on on the next page.
* Table of contents, internal links and footnotes with "back", font scaling that keeps
  your place, light / sepia / dark themes, highlights and notes, hyphenation
  (Russian, Ukrainian, Belarusian, Bulgarian, Italian, Spanish, Portuguese, Romanian, Latin,
  English, German, French).
* Remembers the font size, the theme and where you stopped in every book.
* Speaks ten languages, that of the system or the one asked for with `--language ru`:
  English, German, Spanish, French, Indonesian, Italian, Portuguese (Brazil), Russian,
  Turkish and Chinese (simplified). English where the system's is another.
* On Android too: the same core as an app of 1.8 MB for phones and tablets
  ([android/README.md](../android/README.md)).
* Reads EPUB and FB2 in a terminal as well ([In a terminal](#in-a-terminal)): the same
  place, bookmarks and notes as in the window, in 3 MB of memory. Built with the window,
  or alone as a 0.9 MB program.

## Build and run

```
cargo build --release
target/release/cogitata book.epub
```

The program has two front ends, a window and a terminal reader, and is built with both,
or with either alone:

```
cargo build --release                                                  # both (6.0 MB)
cargo build --release -p cogitata --no-default-features --features gui   # the window only (5.9 MB)
cargo build --release -p cogitata --no-default-features --features tui   # the terminal only (0.9 MB)
```

`cogitata` without a book opens the one read last. Another book is opened from inside the
window with O: a screen lists the books read before (the latest first, with where each
file is and how long ago it was read) and, under "Browse folders", the folders of the
disk with the books in them. Up and Down move, Enter (or a click) opens, Backspace goes
up a folder, Esc returns to the book. A file dropped on the window is opened too (where
the window system passes drops on: under X11). The new book is shown as the last one
was: the same text size, colours and pages, the side panel beside it if it was there.
The place in the book left behind is kept first.

`cogitata --help` lists all options, keys and files. The essentials:

| Key | Action |
|---|---|
| Space, PgDn, Right / Shift+Space, PgUp, Left | next / previous page |
| Down, Up (or J, K), mouse wheel | scroll by lines: one per key press and per wheel notch. With two pages in view the left one begins with the line scrolled to and the text runs on over the right one. At the end of a chapter its last lines scroll out of view like any others, and then the next chapter begins on the empty page; a selection stays where it is |
| T | sidebar: table of contents (Enter opens, Esc closes) |
| Right, Left (in the contents) | open the selected part, or close it; a click on the small arrow before a title does the same. Contents of more than 40 entries begin with their parts closed, except the one being read |
| Shift+B | sidebar: bookmarks |
| A | sidebar: highlights and notes |
| / or Ctrl+F | search; Enter or N next, P previous, Esc done |
| L | sidebar: all the places a search finds, each with the words around it and its page (up to 1000); Enter or a click goes there, and N goes on from it. The list is made in quiet moments, while it is in view |
| Tab | open the sidebar / next tab; Del removes the selected bookmark or highlight |
| O | open another book: those read before, or one from a folder |
| B | bookmark the page, or remove its bookmark |
| Backspace; Shift+Backspace | back from a followed link or a jump; forward again. The "back" and "forward" buttons of a mouse do the same |
| V | appearance: colours, text size, font (serif or sans), line spacing, margins, text width, pages. The panel stays open, so the effect of each choice is seen on the page; the arrow keys work in it. The button "Aa" of the bar opens it too |
| F10 | menu: search, go to page, open a book, full screen, keys |
| G number Enter | go to a page by its number; in a book of text also `40%`: so far into the book |
| `[` `]` or P N | previous / next chapter |
| `+` `-` `0` | font larger / smaller / default |
| D | pages: automatic (two side by side when the window is wide enough), always one, always two |
| C | colours: next theme (light, sepia, dark) |
| H | highlight the selected text; on a highlight: next colour |
| M | write a note on the selection or on a highlight |
| Del | remove the highlight in focus |
| E | export the highlights, notes and bookmarks to a Markdown file beside the book |
| F or F11 | full screen |
| ? or F1 | show all keys |
| Q | quit |

Mouse: the right button brings a menu for what is under the pointer - a selection (copy, highlight, note, search for it), a highlight (colour, note, copy, remove), a link (follow, copy its address) - and for the page (bookmark, back, forward, contents, search, go to); move to the top edge for the bar (sidebar, appearance, bookmark, menu); click links; move to the left or right edge for a see-through band with an arrow, and click it to turn the page; drag over text
to select it - held at the top or bottom edge of the window, the text moves on and the
selection with it, to the end of the chapter. What is selected can be pasted elsewhere
with the middle mouse button, and Ctrl+C copies it (through `xclip`, `xsel` or, under
Wayland, `wl-copy`). Click a highlight to see its note.

Footnotes: put the pointer on a reference (the note's number or mark) and the note comes up
in a box beside it; the wheel moves a long one. Click the reference and the note has a page
of its own, with the place in the text kept: "Back" at its top, Esc, or a click beside the
note returns; Enter goes to where the note stands in the book. A reference inside a note
can be clicked too, in the box or on the page: its note takes the page, and "Back" returns
through the notes one by one. There its number is a link back to where you were (in any format,
whether or not the book has back-links), and Backspace returns too. Text of a note is
selected in its box and on its page as on any page: drag over it or click a word twice,
then Ctrl+C or the middle button. Click a word twice to select it.

Draw a page to an image without opening a window:

```
cogitata book.epub --chapter 3 --page 2 --theme dark --render page.png
```

Files written: `~/.local/state/cogitata/state` (preferences and positions),
`~/.local/share/cogitata/annotations/*.tsv` (highlights and notes, plain text, one file per
book) and `~/.cache/cogitata/fonts.tsv` (font lookup cache; safe to delete).

Written only when asked (E): `<book> - notes.md` beside the book, or in
`~/.local/share/cogitata/exports/` where nothing can be written there. The highlights are under
the titles of their chapters, each with its page and its note, then the bookmarks. A file
that is already there with other contents is left as it is, and the new one gets a number.
Page numbers of EPUB and FB2 books are those of the window as it is ("50 of 631").

## In a terminal

```
cogitata --tui book.epub        # or -t; .epub, .fb2, .fb2.zip, .fbz
```

With both front ends built in, the terminal is also what opens where there is no display
(over SSH, on a console); `--gui` asks for the window even so. A program built with
`--features tui` alone needs no option and has no window. PDF and DjVu are pictures of
pages and stay in the window.

What you get is the book set as a book, not text poured into the terminal: justified
lines with hyphenation by the book's language, first-line indents, headings in bold, a
centred column of at most 72 letters, two pages side by side from 99 columns on, and
whole pages to turn rather than an endless scroll.

| Key | Action |
|---|---|
| Space, PgDn, Right / PgUp, Left | next / previous page |
| Down, Up (or J, K), wheel | scroll by lines |
| Home, End; `[` `]` or P N; G | start / end of the book; previous / next chapter; go to a page by its number, or `40%` |
| Tab, Shift+Tab, Enter | next / previous link on the page; follow it. Backspace comes back |
| `/` or Ctrl+F | search; Enter or N next, P previous, Esc done |
| T, Shift+B, A | side panel: contents, bookmarks, highlights (Tab next tab, Enter go, Del remove) |
| B | bookmark the page |
| H, M | highlight what is selected or was found (again: another colour); write a note on it |
| E | export the highlights, notes and bookmarks to a Markdown file beside the book |
| Ctrl+C | copy the selection (through the terminal, so it works over SSH where the terminal allows it) |
| D, W, `+` `-` `0` | pages: automatic, one, two; text across the terminal; column wider, narrower, usual |
| C | colours: the terminal's own (default), light, sepia, dark |
| `?` or F1, Q | all keys; quit |

The keys answer the same with the keyboard set to Russian (a terminal sends letters, not
keys, so Й is taken for Q). The mouse follows links, selects by dragging, turns pages at
the left and right thirds, scrolls, and goes where the progress line is clicked;
`--no-mouse` leaves it to the terminal. The bottom line shows the chapter, the page within
it and the share of the book read; above it, in terminals of 20 rows or more, is a
progress line with a tick where each part begins. The side panel stands beside the page
when the terminal is 98 columns or wider, and lies over it otherwise.

The place in the book, the bookmarks, the highlights and the notes are the same files as
the window's: stop in one, go on in the other. Only the look (colours, pages, column) is
kept apart.

Measured on an ordinary desktop (program built for the terminal alone):

| | EPUB, 9 MB | FB2, a long novel (14 MB, 30 pictures) |
|---|---|---|
| First page on screen | 6-12 ms | about 32 ms |
| Memory | 3.3 MB | 8 MB |
| Turning a page | 1 ms | 1 ms |
| Processor while nothing happens | none | none |

A FictionBook is one XML file, but it is not held whole: it is read in a stream, piece
by piece, up to where its pictures begin, and a picture is read from the file when it
is shown (which the terminal never does). (The rare book in UTF-16 is the exception: it is
turned into UTF-8 in memory and kept there.) The program waits for input without waking up in terminals
that report a change of their size themselves (the "in-band resize" mode of kitty, foot,
Ghostty and others); in the rest it looks at the size four times a second.

Not there in a terminal: pictures (a line saying `[image]` stands for each), sizes of
type (headings are bold instead), selecting without a mouse other than through search,
and Windows.

## Architecture

A Cargo workspace of small crates. Each has one job, hides its internals, and talks to the
others through a few traits, so any part can be replaced or reused on its own.

```
          cogitata (app): window, keys, panels        cogitata-tui: cells, keys, panels
          feature "gui"                               feature "tui"
                              \                       /
                        cogitata-engine          the reading session (no UI, no format)
          ____________________|_____________________________
         |              |              |                    |
   cogitata-render cogitata-layout cogitata-annotations cogitata-fonts
   pixels          lines, pages    highlights, notes    metrics, glyphs
         \______________|______________|____________________/
                              |
                        cogitata-model           book content, positions, BookSource

   cogitata-locale                                  (what is said to the reader, in every language;
                                                     used by the front ends, the engine and annotations)

   cogitata-epub  ->  cogitata-zip, cogitata-markup, cogitata-css      (a BookSource for EPUB)
   cogitata-fb2   ->  cogitata-zip, cogitata-markup                    (a BookSource for FB2)
   cogitata-pdf   ->  (inflate only)                                   (a BookSource for PDF)
   cogitata-djvu  ->  nothing                                          (a BookSource for DjVu)
   cogitata-hyphen                                                     (a Hyphenator)
```

| Crate | Responsibility | Depends on |
|---|---|---|
| `model` | Format-independent content (`Chapter`, `Paragraph`, `Inline`), reading positions (`Locator`) and the `BookSource` trait | nothing |
| `locale` | Every text of the interface in every language, the names of keys, the forms for numbers; which language the system speaks | `miniz_oxide` |
| `zip` | Read-only ZIP archives: entries whole, or in parts from any offset (`EntryStream`, with checkpoints in the deflate stream) | `miniz_oxide` (inflate) |
| `markup` | Tolerant XML / XHTML parser into an arena tree | nothing |
| `css` | CSS subset: parser, selectors, cascade | nothing |
| `epub` | `BookSource` for EPUB 2 and 3: package, contents, XHTML + CSS to model | model, zip, markup, css |
| `fonts` | `FontMetrics` and `GlyphSource` traits; system fonts with caches and fallback | `ab_glyph` |
| `layout` | Line breaking, justification, pagination, hit testing | model, fonts (traits only) |
| `hyphen` | Hyphenation: syllable rules, and the patterns of TeX for English, German and French | layout (trait only) |
| `jpeg` | Baseline JPEG photographs decoded straight to a half, a quarter or an eighth of their size: headers, bits and codes, blocks, the scan, colour | nothing |
| `render` | Painting pages, text and images into a pixel buffer | model, fonts, layout, jpeg, `image` |
| `annotations` | Highlights and notes: data, collection, storage | model, locale |
| `bundled-fonts` | The typeface inside the program (Noto Serif: Latin, Greek, Cyrillic) as a `FontLocator` | fonts |
| `fb2` | `BookSource` for FictionBook 2 (`.fb2`, `.fb2.zip`, `.fbz`), read in a stream: byte source, transcoding, cutting into pieces, sections to chapters, pictures on demand | model, zip, markup |
| `pdf` | `BookSource` for PDF: objects, cross-reference tables, fonts, page content, reading order, pictures | model, `miniz_oxide` |
| `djvu` | `BookSource` for DjVu: the container, one module for each coding (`zp`, `jb2`, `iw44`, `bzz`), page drawing, text, bookmarks | model |
| `engine` | `Session`: navigation, history, zoom, selection, painting; it can also scroll the text as one strip instead of turning pages (the Android app does), and has the line of progress. With the feature `fixed-pages`: `PageView` and `Paged`, how a book of fixed pages (PDF, DjVu) is arranged, fitted, trimmed and searched, for the window and the Android app | model, locale, fonts, layout, render, annotations |
| `tui` | The terminal front end: cell metrics, a book made for cells, a screen of cells and its escape sequences, input decoding, panel, status, the reader, the terminal itself | engine, `rustix` (terminal mode, waiting for input) |
| `app` | The program: both composition roots (`gui.rs`, `terminal.rs`), command line, persistence; the window, its input and panels | engine, epub, fb2, hyphen, annotations; with `gui`: pdf, djvu, render, fonts, bundled-fonts, `winit`, `softbuffer`; with `tui`: tui |

### Extension points

| To add | Implement | Example in the tree |
|---|---|---|
| Another book format (MOBI, plain text...) | `cogitata_model::BookSource` | `cogitata_epub::EpubBook`, `cogitata_fb2::Fb2Book` |
| Another place books come from | `cogitata_epub::Container` | `ZipContainer`, `DirContainer` |
| Another font source or text engine | `cogitata_fonts::FontLocator`, or `FontMetrics` + `GlyphSource` | `Fontconfig`, `CachedLocator`, `FontSet` |
| Hyphenation for another language | `cogitata_layout::Hyphenator` | `cogitata_hyphen::SyllableHyphenator`, `PatternHyphenator` |
| Another place to keep notes (sync, database) | `cogitata_annotations::AnnotationStore` | `FileStore`, `MemoryStore` |
| Another place to export notes to | `cogitata_annotations::Exporter` | `NotesFile` in `crates/app/src/export.rs` |
| Another user interface (GTK, Qt) | drive `cogitata_engine::Session`; one that does not paint pixels reads `Session::pages_in_view` | `crates/app/src/reader.rs`, `crates/tui/src/reader.rs` |
| Another kind of terminal (a recording, a test, Windows) | `cogitata_tui::Console` | `cogitata_tui::Terminal` |
| Another language of the interface | a file in `crates/locale/texts` | `ru.txt`; see [Languages](#languages) |
| Other key bindings | produce `Command` values | `crates/app/src/command.rs` |

### Languages

The texts are in `crates/locale/texts`, a plain file for each language; `en.txt` has the
notes for translators. To add a language, copy it, translate it and name it by its code
(`pl.txt`): the file is found by itself.

* **Checked when built.** A text that is missing, unknown, too long for its place, or has
  another placeholder or number of forms for `{count}` than it should stops the build, with
  the file and the name of the text. So a translation cannot be half done, and a test
  finds a text that nothing says any more.
* **Numbers, not names, at run time.** The build makes a constant or a function of each
  text (`say::SEARCH`, `say::places_found(query, count)`); looking one up is one step into
  a table.
* **Small.** English lies in the program as it is; the other nine are compressed, about
  3 KB each, and only the one spoken is unpacked, once, in a fraction of a millisecond.
  A front end built alone has only its own texts.

* **Formats say what a thing is, the engine what it is called.** A contents entry that a
  format makes up (the pages of a PDF without bookmarks, notes without a heading) has no
  title, and `BookSource::chapter_kind` says what it leads to; a book that cannot be read
  is a `BookError`. `cogitata_engine` puts both into words, so no format knows a language.

The help of the command line (`--help`) and what it says of a wrong option are in English,
and so are the technical details of a damaged book. Why a book cannot be opened is said in
the language spoken, on the command line as in the window.

### Design rules followed

* **Dependencies point inwards.** `model` is the centre and depends on nothing. Formats
  produce it, layout consumes it; neither knows the other exists.
* **Depend on traits, not on implementations.** Layout takes `&dyn FontMetrics`, not a font
  library, so its tests run with a ten-line fake font and need no font files.
* **Narrow interfaces.** Measuring text (`FontMetrics`) and drawing it (`GlyphSource`) are
  separate traits because layout needs only the first.
* **One reason to change per module.** `flow.rs` only turns a styled tree into paragraphs;
  `paragraph.rs` only breaks lines; `paginate.rs` only stacks them into pages.
* **Composition root.** Concrete types are chosen in one place per front end:
  `crates/app/src/gui.rs` and `crates/app/src/terminal.rs`.
* **A front end is an adapter, not a fork.** The terminal reader reuses layout and the
  session unchanged: it hands them a font that measures in cells (`CellMetrics`) and a
  decorator that makes a book's measures whole (`Plain`), and draws the laid-out pages
  as characters. Because `Plain` changes only styling, positions mean the same in both
  front ends.
* **What is optional is a feature.** Font files, picture decoding and each front end are
  Cargo features, so a build carries only what it uses: the terminal-only program
  depends on `rustix` and `miniz_oxide` (and the three small crates those two need) and
  nothing else.
* **Positions are content, not pages.** A `Locator` is (chapter, block, inline, byte), so
  the reading position, links and highlights survive any change of font or window size.
* **Lazy and bounded.** Only the current chapter is in memory; text is never copied into
  the layout (items point back into the chapter); caches have fixed limits.
* **Never fail on bad input.** The parsers recover from malformed markup and CSS; a broken
  chapter shows a notice instead of stopping the reader.
* **No `unsafe`.** Forbidden workspace-wide by a lint.

## Performance

Measured on an ordinary desktop with `cargo run --release -p cogitata-engine --example timings -- book.epub`:

| | |
|---|---|
| Open a book and draw the first page | under 20 ms (about 60 ms the very first time, while the font cache is built) |
| Load and lay out the largest chapter found (196 pages, 300 000 characters) | 20 ms |
| Re-layout after a font size change, same chapter | 10 ms |
| Paint one page | under 1 ms |
| Parse every chapter of an 800 000-character book | 22 ms |
| Peak memory | 10-28 MB |

How: one pass over each chapter; a flat content model; text measured through flat per-font
tables rather than hash maps; glyph bitmaps cached by (face, glyph, size, sub-pixel offset);
CPU painting straight into the window's buffer; fontconfig answers cached on disk.

## Tests

```
cargo test --workspace
cargo clippy --workspace --all-targets
```

The EPUB backend was additionally run over 403 real books (every chapter parsed) with no
failures. `cargo run -p cogitata-epub --example dump -- book.epub` shows what the backend
makes of a book.

## PDF

A PDF opens as its pages, the way a PDF viewer shows them, drawn by this project's own
renderer (`crates/pdf/src/render`, about 5 000 lines, no PDF library and nothing to
install). The pages take the whole window - no margins of the reader's own - and pairs of
pages sit side by side, almost touching.

| Key | |
|---|---|
| `W` | Fit the whole page (moves page by page) or its width (scrolls) |
| `X` | Trim: leave out the empty margins on all four sides, so that the text - not the sheet - is what fills the window. Works with either fit and with zoom; in pairs the two blocks of text come together |
| `+` `-`, Ctrl+wheel | Zoom; `0` returns to the whole page |
| `D`, `Shift+D` | One page, two, or automatic; pairs from page 1, or after a cover that stands alone (as in the printed book) |
| `C` | Colours: light, sepia paper, or night (paper dark, ink light, colours keeping their hue) |
| `G` digits Enter | Go to a page; Backspace afterwards returns |
| `/` or Ctrl+F | Search the book; Enter or `N` next, `P` previous, `L` all places as a list, Esc done |
| drag over text | Select it (double click: a word); Ctrl+C copies, `H` highlights, `M` adds a note. Selected text is also what the middle mouse button pastes. Held at the top or bottom edge of the window, the pages move on and the selection runs over as many of them as you like (highlighted, it is a highlight on each page) |
| drag beside text | Move the page |
| click | Follow a link inside the page (contents pages, references) |
| `Home` `End` | First or last page |

The top bar (pointer to the top edge) shows the page number; its button "Aa" (or `V`) opens
the panel with the fit, trimming and the other choices. After a page turn the page number shows in the
corner for a moment; otherwise nothing covers the page. The next page is drawn ahead in
idle moments, so turning to it takes no time. Contents, bookmarks, highlights and the
remembered position work as for other books; `--zoom`, `--trim` and `--pages` set the
view from the command line.

What the renderer draws: text in the file's own fonts (TrueType, CFF / Type 1C, Type 1,
Type 3), with stand-ins chosen by kind (serif, sans, monospace) for fonts a file does not
carry; paths, strokes, clipping, opacity; pictures - raw, JPEG (including four-ink ones),
and the two encodings scanned books use, fax (CCITT Group 3 and 4) and JBIG2 (all but its
Huffman-coded and halftone parts, which no book here has); and the highlights, underlines
and stamps added on top of a page. Not yet: shadings and patterns (left empty), soft
masks, dashed lines (drawn solid), JPEG 2000 pictures. Search and selection
need text in the file: a scan that was never read by a machine has none.

Fonts a file names but does not carry (Helvetica, Times, Courier, Arial...) are asked of
the system by name: where look-alikes with the same letter widths are installed (Nimbus,
Liberation, TeX Gyre) the text sits exactly as in any viewer; otherwise the nearest kind of
font is fitted to the widths the file expects.

Checked against Poppler on two pages each of 90 PDFs taken at random: half of the pages
differ by less than 2% of full contrast (mostly the edges of letters), the worst by 11%
(a transparent overlay). Measured on this machine:

| | scanned book (fax-coded, 282 pages) | text and photographs |
|---|---|---|
| Drawing a page at 900 pixels wide | about 45 ms | 15-35 ms |
| Start to a drawn page | about 85 ms | about 35 ms |
| Memory while reading | 50-60 MB (drawn pages are kept for scrolling back) | the same |

`cogitata --text book.pdf` shows the text instead, laid out again like an e-book (see below).

## DjVu

DjVu books open the same way as PDFs - as their pages, in the same page view, with all of
its keys (fit, trim, zoom, pairs, night colours, go to page, search, select, highlight,
the progress line). The decoder is this project's own (`crates/djvu`, about 2 700 lines,
no library): written from the published description of the format and checked page by
page against DjVuLibre's `ddjvu`.

A DjVu page is layers, each compressed in its own way, and each has its decoder here:

| Layer | What it is | Module |
|---|---|---|
| Mask | The print, black-and-white at the scan's resolution; letter shapes stored once and placed many times, with dictionaries shared between pages | `jb2.rs` |
| Background, ink colour | Pictures at lower resolution, stored as wavelets | `iw44.rs` |
| Text, bookmarks | What a machine read off the page, word by word with its place; the table of contents | `text.rs`, `bzz.rs` |

All of it rests on one arithmetic coder (`zp.rs`). Measured on 28 books (about 10 000
pages): the mask of every page compared is identical to `ddjvu`'s, pixel for pixel, and
so are the colour layers. A page of a 600-dpi book takes 30-50 ms, a full-colour cover
about 0.4 s; memory while reading is about 60 MB.

Not read: books kept as one file per page ("indirect"), pages stored turned, and
annotations made in other programs.

### The text view

A PDF describes pages, not text: every word has a place on a sheet and nothing says which
words make a paragraph. Drawing pages faithfully (fonts, vector graphics, colour) is a very
large program; for reading books there is another way, taken here: **the text is taken out
of the pages and laid out again** like any other book. Font size, line width, two pages,
themes, bookmarks and highlights all work, the backend is about 4 000 lines with no new
dependency, and a 60 MB book costs about 20 MB of memory because the file is read from disk
only where needed.

What it does:

* Reads classic and compressed cross-reference tables and object streams, and repairs
  files whose tables are wrong (it scans for the objects instead).
* Decodes text through `ToUnicode` tables, named encodings and glyph names (Latin, Greek,
  Cyrillic).
* Puts text back in reading order: lines, two columns, paragraphs, headings; rejoins words
  hyphenated at line ends; drops running heads and page numbers; keeps footnote marks
  raised.
* Makes the table of contents from the PDF's bookmarks, and chapters from their first two
  levels (or every 20 pages if there are none). Every page can be landed on.
* Shows pictures (JPEG as it is, other images repacked as PNG). A scan that has a text
  layer is read as text, without the scan.
* Guesses the language from the text, so that hyphenation works.

What it does not do, by design or yet:

* The look of the pages is not reproduced: this is not a page viewer.
* Scanned books without a text layer have no text; their pages are shown as pictures if
  they are JPEG or raw images, not if they are JBIG2, fax-coded or JPEG 2000.
* Mathematics and tables come out as plain text in reading order.
* Encrypted PDFs open: those locked only against printing or copying (most of them)
  directly, those with a password to open them with `--password`. RC4 and AES, 40 to
  256 bits; other security handlers (certificates, DRM) are refused.
* Links inside the PDF are not followed.
* A hyphen at the end of a line is taken for a break in the word, so a real hyphen there
  is lost ("по-видимому" set as "по-" / "видимому" becomes "повидимому").

Measured over 400 PDFs taken at random from a home directory (16 851 pages): 382 open and
read; the other 18 are 8 encrypted files and 10 that are not PDFs at all. 0.12% of the
characters cannot be decoded (fonts with no usable mapping), and 76 files are scans without
text. Opening takes under 1 ms for most files and 7 ms at the 95th percentile; reading a
chapter costs about 0.4 ms per page.

`cargo run --release -p cogitata-pdf --example survey -- file.pdf ...` prints these figures
per file, `-- --text file.pdf 3` a chapter as the reader will show it, and
`-- --pieces file.pdf 12` the raw pieces of a page for finding out why it reads badly.

## Not implemented yet

Cells of a table that go down over several rows (the cell is in its first row only),
fixed-layout books, embedded book fonts, right-to-left and vertical text,
MathML, DRM-protected books, and formats other than EPUB, FB2, PDF and DjVu.

## Licence

cogitata is free software under the GNU General Public License, version 3 or (at your option)
any later version; see [LICENSE](../LICENSE). The bundled typeface, Noto Serif, is under the SIL
Open Font License; see [OFL.txt](../crates/bundled-fonts/fonts/OFL.txt). The Android app carries
no typeface. The crates of others that are built into the program, their licences and the notices
those ask for are in [THIRD-PARTY.md](../THIRD-PARTY.md) (Linux) and
[android/THIRD-PARTY.md](../android/THIRD-PARTY.md) (Android); all of them allow the whole to be
given on under this licence.
