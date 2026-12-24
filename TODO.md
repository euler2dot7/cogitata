# Cogitata: features to add

Date: 2026-11-27.

This file lists the features that a book reader needs most and that
cogitata does not have. For each feature it gives the reason, what the
reader shows now, how difficult the work is, and where the work starts.

Other lists:

- `PERFORMANCE.md`, section 6: work on speed and memory.
- `PERFORMANCE.md`, section 8: defects from the code review that are
  not corrected (most need a damaged file or a file made to cause them).
- `README.md`, "Not implemented yet": the short list for users.

The first part is about the formats and the text. The section
"Interface of the window" is about the controls.

## How the list was made

Cogitata was compared with mupdf. Cogitata is 6.3 MB and mupdf is
approximately 54 MB (its library). A part of this difference is that
mupdf reads more kinds of PDF. The comparison gave the list of what is
missing. The order below is by how frequently a person who reads books
finds the problem, and how bad the result is.

Important: the order is a judgement. The files of a real library were
not counted. Before a large task, count the files that need it:

- How many PDF files have `/Encrypt`, `/JBIG2Decode`, `/JPXDecode`.
- Which languages the EPUB and FB2 books have.

The sizes are estimates in lines of code with tests. No prototype was
made.

## Summary

| # | Feature | What the reader shows now | Difficulty | Size |
|---|---|---|---|---|
| 1 | JBIG2 pictures in PDF | **Done 2026-12-01, `8f670c9`** (not: Huffman coding, halftones; none of 34 real files uses them) | Hard | 2 500 to 3 500 lines |
| 2 | Encrypted PDF without a password | **Done 2026-12-01** (also with a password: `--password`; no prompt in the window yet) | Medium | 700 to 1 000 lines |
| 3 | JPEG 2000 pictures in PDF | Blank pages in some scanned books | Very hard | more than 4 000 lines |
| 4 | Hyphenation for English, German, French | **Done 2026-12-01, `02c8d92`** | Small to medium | 200 lines and pattern data |
| 5 | Tables as grids in EPUB and FB2 | **Done 2026-12-01, `ac8a1c4`** (a cell over several rows stays in its first row) | Medium to large | 800 to 1 500 lines |
| 6 | Damaged PDF files open reliably | **Done 2026-12-01, `5eafd6d`** | Small | less than 100 lines |

Items 1 to 3 decide if a book opens. Items 4 and 5 decide how well each
page reads. Item 6 is a defect.

Recommended order of work, the easy gains first: 6, 4, 2, then 1, then
5. Do item 3 only when a real book needs it.

## 1. JBIG2 pictures in PDF

**Why.** A scanned book is the most common kind of PDF book. New scanner
programs and many archives store each page as a JBIG2 picture, because
it is much smaller than the fax encoding. Cogitata reads the fax encoding
(CCITT) but not JBIG2.

**Now.** The picture is not drawn. The page is blank. The full book
cannot be read.

**Difficulty: hard.** JBIG2 is a full format:

- An arithmetic decoder (the "MQ coder") with adaptive contexts.
- Generic regions: a bitmap decoded pixel by pixel with a template of
  neighbour pixels. Four templates, and a mode that skips equal lines.
- Symbol dictionaries: the shapes of the letters of a page, stored one
  time.
- Text regions: a page made from the symbols of a dictionary, each with
  a position.
- Refinement regions and halftone regions.
- A second mode that uses Huffman tables and the fax encoding (MMR) in
  place of the arithmetic decoder.
- In a PDF, the data comes in two parts: `JBIG2Globals` (shared
  dictionaries) and the stream of the page.

**How to make it smaller.** Scanned books use generic regions, symbol
dictionaries and text regions. A first version can omit halftone and
refinement regions and show nothing for them. The MMR mode can use the
existing decoder `crates/pdf/src/render/ccitt.rs`.

**Where.**

- New module (or new crate, like `cogitata-jpeg`): the decoder gives rows
  of 1-bit pixels, the same form as `ccitt::decode`.
- `crates/pdf/src/render/picture.rs`: `Reader::unfilter` already knows
  the name `JBIG2Decode`. Add the branch in `Reader::read_at` next to
  `CCITTFaxDecode`. The result goes to `small_scan` and `samples`
  without change.
- `crates/pdf/src/image.rs` (the text view): it refuses the format now.

**How to test.** The specification has test sequences. Compare pages
with `pdftoppm` (Poppler) on real scanned books. `jbig2enc` can make
test files.

**Note.** The crate `djvu` has a decoder with a similar name (JB2). It
is a different format with a different arithmetic decoder (ZP). The
ideas are the same, the code cannot be shared.

## 2. Encrypted PDF without a password

**Why.** Many publishers protect a PDF only against printing or
copying. Such a file is encrypted, but its password is empty. Each
other viewer opens it directly. Cogitata refuses all encrypted files.

**Now.** `crates/pdf/src/file.rs` returns the error "the PDF is
encrypted" when the trailer has `/Encrypt`.

**Difficulty: medium.** The project does not use libraries for this,
thus the algorithms are written by hand. All are published and have
test vectors:

- RC4 (some lines).
- AES decryption in CBC mode, 128 and 256 bits (decryption only).
- MD5, and SHA-256 for the new revisions (revision 6 also needs SHA-384
  and SHA-512).
- The key: calculated from the `/Encrypt` dictionary (`/O`, `/U`, `/P`,
  the file ID) and the empty password. Then a check that the key is
  correct.

The part that needs care is where to decrypt:

- Each string and each stream is decrypted with a key made from the
  file key and the number of its object.
- Objects in object streams are not decrypted a second time.
- `/EncryptMetadata`, the `/Identity` filter, and crypt filters by name
  (`/StmF`, `/StrF`) change the rules.
- The cross-reference stream is never encrypted.

**Scope of the first version.** Only the empty user password. If the
key check fails, give the error of today. A password prompt can come
later: it needs a text entry in the window and in the terminal reader.

**Where.** `crates/pdf/src/file.rs` (`File::load`, the reading of
objects and streams). A new module for the ciphers and hashes, with no
knowledge of PDF.

**How to test.** `qpdf --encrypt "" owner 256 -- in.pdf out.pdf` makes
test files for each revision. The decrypted file must draw the same
pages as the original (`pdfreg.sh`, see `PERFORMANCE.md` section 2.4).

## 3. JPEG 2000 pictures in PDF

**Why.** Some scanned books, mostly from libraries and from the Internet
Archive, store pages as JPEG 2000 (`JPXDecode`).

**Now.** The picture is not drawn. The page is blank.

**Difficulty: very hard.** It is the most complex picture format of
PDF:

- Tiles, components, resolution levels, precincts, code blocks.
- Two wavelet transforms (5/3 with whole numbers, 9/7 with fractions).
- The block decoder (EBCOT): bit planes, three passes for each plane,
  with the same arithmetic decoder as JBIG2.
- Packet headers with tag trees, five progression orders, layers.
- Colour transforms, and in PDF also palettes and a soft mask in the
  file.

**Before the work.** Count the files that need it. If the number is
small, do not do it. Do item 1 first: the arithmetic decoder is common
to the two formats.

**Where.** The same places as item 1. The decoder gives pixels of 1 or
3 channels, like the JPEG decoders.

**How to test.** `opj_compress` (OpenJPEG) makes test files with each
option. Compare with `opj_decompress` and with Poppler.

## 4. Hyphenation for English, German and French

**Why.** Without hyphenation, justified text has wide spaces between
words. This is on each page of each EPUB and FB2 book in these
languages.

**Now.** `crates/hyphen` has rules by syllables for Russian, Ukrainian,
Belarusian, Bulgarian, Italian, Spanish, Portuguese, Romanian and
Latin. `SyllableHyphenator::for_language` returns `None` for other
languages, and their text is not hyphenated. The comment in the crate
says that a second implementation of the trait can be added.

**Difficulty: small to medium.** These languages cannot use syllable
rules. They need the method with patterns (Liang, used by TeX):

- The algorithm is approximately 100 lines: find all patterns in the
  word, take the largest number at each position, break at the odd
  numbers.
- The data is the work: the pattern tables of TeX (English
  approximately 5 000 patterns, German approximately 14 000, French
  approximately 1 000), 30 to 100 KB for each language in the binary.
- Check the licence of each table.
- Keep the terminal-only build small: make the tables a Cargo feature,
  or load them only for the language of the book.

**Where.** `crates/hyphen`: a new type that implements
`cogitata_layout::Hyphenator`. `crates/app/src/gui.rs` and
`terminal.rs` choose the hyphenator from the language of the book.

**How to test.** The TeX project publishes lists of words with correct
breaks for each language.

## 5. Tables as grids in EPUB and FB2

**Why.** Non-fiction books and textbooks have many tables. A table
whose cells are one below the other is difficult to read.

**Now.** `crates/fb2/src/build.rs` makes one line for each row.
`crates/epub/src/style.rs` treats `table` as a block. The model has no
table.

**Difficulty: medium to large.** The work is in each layer:

- `model`: a new kind of block (rows of cells; a cell holds paragraphs).
  `Locator` positions must stay valid, because bookmarks and highlights
  use them.
- `epub` and `fb2`: make the new block.
- `layout`: column widths (from the widest cell, then made narrower to
  the page), text that wraps in a cell, rows that break at the end of a
  page.
- `render`: the lines of the grid.
- Selection, search and hit testing in a cell.
- `tui`: the same in character cells.
- More work: cells that span rows or columns, tables in tables, a table
  that is too wide (scroll, or cells one below the other as now).

**Reference.** The editor scriba (`../scriba`) got tables on
2026-11-26: shared column widths, wide columns that share the space,
text that wraps in a cell. Its design can be used. Scriba has one line
of text for each row and no pages, thus pagination is new work here.

**How to test.** The tests of `layout` use a font with a fixed width,
without font files. Add tests for the widths and for a page break in a
table.

## 6. Damaged PDF files open reliably

**Why.** A download that is a little damaged is common. The file can
be read, but cogitata sometimes does not read it.

**Before the correction** (review findings U12a and U12b):

- A cross-reference offset that is wrong by some bytes gives "the PDF
  has no pages". The same file opens when the table is rebuilt.
- A file with one wrong table entry opens with 39 pages in some runs
  and 40 in others. The check looks at 16 entries in the order of a
  hash map, and that order is different in each run.
- A rare damage gives "no document catalog": the rebuild does not clear
  one table (`packed`).

**Difficulty: small.**

- `crates/pdf/src/file.rs`: rebuild the table when a section cannot be
  read. Look at the entries in a fixed order. Clear `packed` in
  `rebuild`, and check the object number in `packed()`.
- The review made test files for each case.

## Interface of the window

Date: 2026-11-27. The keys, the options and the saved settings were
compared with what desktop book readers usually have. The order is a
judgement of how frequently a reader needs the feature.

| # | Feature | What the reader does now | Size |
|---|---|---|---|
| U1 | **Done.** Open a book from the reader: `O` lists the recent books and the folders; a file dropped on the window opens; `cogitata` without a file opens the last book | Left: a prompt for the password of a locked PDF; dropped files under Wayland (winit does not pass them on) | - |
| U2 | **Mostly done** (`1b58cb8`): the panel of `V` sets line spacing, margins, text width and typeface | Left: the choice of justified or ragged text | Small |
| U3 | Double-click selects a word in EPUB and FB2: **done**. Left: look up the word with an external command | There is no lookup | Medium |
| U4 | **Done.** A menu on the right mouse button: for a selection, a highlight, a link, and the page | Left: the colours of a highlight as choices; a menu on a picture (U10) and on the side panel | - |
| U5 | **Done.** Footnotes shown in place: in a box under the pointer, and on a page of their own on a click | Left: the same in the terminal reader | - |
| U6 | Window size and position kept between runs | The window always opens at 820 x 1040 | Small |
| U7 | Search results as a list in the side panel, with the words around each | Search goes to the next or previous result only | Medium |
| U8 | Export of highlights and notes to a text or Markdown file | They are stored for each book, but not in a form to read | Small |
| U9 | **Done.** `G` goes to a page by its number (or `40%`), counted through the whole book of text; Shift+Backspace is "forward" after "back" | Left: "forward" in the terminal reader | - |
| U10 | A picture shown larger (click to zoom and move) | A picture has the width of the page at most | Medium |
| U11 | Time that remains in the chapter and the book | Only the share that is read | Small |

Also done: the parts of the contents open and close (an arrow before
the title, or the Right and Left keys). Left: the same in the terminal
reader.

Recommended next: U6, U8, U11.

**U1. Where.** The saved positions (`Store`) already list each book
that was read: the list of recent books comes from them. The list can
be a tab of the side panel, and the screen shown when the reader starts
without a file. An "open file" dialog has no library in this project:
start `zenity` or `kdialog` as the clipboard starts `wl-copy`
(`crates/app/src/clipboard.rs`), or write a simple file list.

**U4. The menu on the right button.** It makes the actions easy to
find, and it is the only way to act on the thing below the pointer
without a key. The contents depend on what is below the pointer:

- On a selection: copy, highlight (with the colours), add a note, look
  up (U3), search for this text.
- On a highlight: change the colour, edit the note, remove, copy.
- On a link: open, copy the address.
- On a picture: show larger (U10), copy.
- On the page: bookmark, back, contents, search, the view menu.

Rules: each item calls a `Command` that exists, thus the menu has no
logic of its own. The right button must not clear the selection. The
menu shows the key of each item, thus it also teaches the keys. Reuse
the drawing and the pointer handling of the menu of `V`. Tests: the
reader test harness (`crates/app/src/reader.rs`) can press the right
button on a selection and check the items and the result of each.

Lower priority for the interface:

| Feature | Note |
|---|---|
| Continuous scroll in books of text | Some readers prefer it to pages |
| Rotation of PDF pages | For scans that are sideways |
| Selection with the keyboard | |
| More than one book at a time | Tabs, or a new window from the reader |
| A settings screen | Scriba has one that can be the model |
| Text to speech, sync between devices, a library with covers | Large. More than a small reader needs |

## Lower priority

These matter for some books, or for documents that are not books.

| Feature | Who needs it | Difficulty |
|---|---|---|
| Shadings and patterns in PDF (now left empty) | Slides, posters, charts, magazines | Medium: some hundred lines for each kind |
| Soft masks in PDF | Pages with transparency effects | Medium |
| Dashed lines in PDF (now solid) | Diagrams, tables | Small |
| Titles and bookmarks in PDFDocEncoding (review finding U9) | Old pdfLaTeX files show wrong dashes and quotation marks | Small: one table |
| A password prompt for PDF | Files with a real password | Small after item 2 |
| Fonts of the book in EPUB | Books that depend on a special typeface | Medium |
| Right-to-left and vertical text | Arabic, Hebrew, some Japanese books | Large: layout and selection |
| MathML | Mathematics books in EPUB | Large |
| Fixed-layout EPUB | Comics, picture books | Medium to large |
| Progressive JPEG in `cogitata-jpeg` | Removes the dependency `jpeg-decoder` (see `PERFORMANCE.md` section 6) | Medium |

## Not planned

A book reader does not need these: PDF forms and JavaScript, digital
signatures, editing of PDF annotations, layers, OCR, books with DRM.
Mupdf has most of them. They are a large part of its size.
