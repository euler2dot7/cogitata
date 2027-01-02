# Cogitata: performance work and status

Language: ASD-STE100 Simplified Technical English.
Date of the last measurement: 2027-01-02 (section 3.5).

This file records the performance work on cogitata. It gives the
measurements, the changes, the comparison with other readers, and the
work that remains. Use it to continue the work later.

## 1. Status of the repository

- Branch: `master`. All the code changes are committed.
- These commits contain the performance work:

| Commit | Change |
|---|---|
| `0558a39` | First commit of the project. |
| `5d9c423` | Item 1. Measure the trim margins of the visible page only. |
| `a0dde41` | Item 3. Decode the DjVu background only to the necessary scale. |
| `67ab659` | Item 2. Make PDF scans and photographs smaller while the reader reads them. |
| `9d216ee` | Item 4. Keep only the pages near the view in memory. |
| `ccd05da` | Item 6. Keep FB2 chapters packed. Release the file bytes early. |
| `2d150c3` | Item 5. Cache the PDF glyphs. |
| `b5733e9` | Item 7. Read FB2 in a stream (section 4.7). |
| `37db106` | PDF scans: a page in half the time (section 4.10). |
| `463ed32` | JPEG: a decoder of the project for small pictures (section 4.10). |
| `a391243` | PDF: a memory budget for the fonts (section 4.10). |

- A code review of all the crates followed (2026-11-26). Section 4.9
  gives the corrections and their commits. Section 8 gives the review
  findings that are not corrected.
- Clippy gives no warnings for the three builds (both front ends, the
  window only, the terminal only).

## 2. How to measure

### 2.1 Conditions

- All measurements use a virtual X display (Xvfb), 1000 x 800 pixels.
- Each program opens a file. Then the script sends 30 "Page Down" keys.
- "Memory" is the PSS of the full process tree.
- "CPU" is the user time plus the system time of the full process tree.
- "Page on screen" is the time until the window image stops changing.
  This method adds approximately 50 to 100 ms.
- "First frame" is the time until cogitata paints its first frame. Cogitata
  writes this time when you set `COGITATA_TRACE=1`. This method is more
  accurate. Other programs do not have it.

### 2.2 Important cautions

- **Repeated launches on Xvfb are slower.** On one Xvfb server, the first
  launch shows the first frame in 50 to 90 ms. The second and the third
  launch show it in 130 to 160 ms. The state file does not cause this.
  An empty home directory gives the same result. Thus the real first
  frame of cogitata on a text PDF is approximately 65 to 80 ms.
- **llpp uses OpenGL.** On Xvfb, OpenGL is software emulation. Thus the
  CPU and memory values of llpp in this file are too high.
- **KOReader keeps a layout cache.** The warm-up run fills this cache.
  Thus KOReader is slower than shown when it opens a book for the first
  time.
- **Do not stop test processes by name.** A reader of the user can be
  open at the same time. Stop only the process IDs that the script
  started. `kill` of an `strace` that traces the reader does not stop
  the reader, and `wait` does not return.
- **KOReader shows a temporary window first.** Its real window has the
  title "<file> - KOReader". The script must use that window.
- **`perf` does not work on this machine** without root
  (`perf_event_paranoid` is 2). Use `valgrind --tool=callgrind` for CPU
  profiles and `valgrind --tool=massif` for memory profiles.
- **Use `cargo --color never`** when you filter the output of cargo with
  `grep`. If you do not, `grep` does not find the warnings and the errors.
- **Do not use `pkill -f <text>`** if the text is also in the command line
  of your own shell. This stops your own shell.

### 2.3 Sample files

| Name | File | Notes |
|---|---|---|
| epub | `sample.epub` | 9 MB |
| fb2 | `sample.fb2.zip` | 14 MB of XML. For mupdf and llpp, unzip it first. |
| pdf-text | `text.pdf` | 62 pages, vector text |
| pdf-big | `big.pdf` | 638 pages, 61 MB, CCITT fax scans, a JPEG cover |
| pdf-scan | `scan.pdf` | 282 pages, scans with a text layer |
| djvu | `sample.djvu` | colour cover, bitonal pages |

### 2.4 Scripts

The scripts were temporary files. Appendix A gives the two main scripts.
Since 2027-01-02 the comparison with mupdf is a script of the repository:
`bench/compare.sh` (section 3.5). Its first lines tell you how to use it.

- `one.sh LABEL FILE CMD...` measures one launch of one program.
- `trace.sh BINARY FILE` measures the first frame of cogitata 3 times.
- A loop calls `one.sh` for each program and each file: one warm-up run,
  then two measured runs.
- `pdfreg.sh OLD_DRAW NEW_DRAW LIST` draws pages 1, 2 and 5 of each PDF
  in a list with two builds of the example `draw` and reports the pages
  that are different, with the PSNR. Use it after each change to the
  PDF renderer. Build the old example from a worktree
  (`git worktree add /path/old <commit>`, a different `--target-dir`).

Run the scripts in a virtual display:

```
xvfb-run -a -s "-screen 0 1000x800x24" ./trace.sh target/release/cogitata FILE
```

### 2.5 Tools for one page

- `cargo run --release -p cogitata-pdf --example draw -- FILE PAGE WIDTH OUT.ppm`
  draws one PDF page and gives the time.
- `cargo run --release -p cogitata-djvu --example probe -- FILE PAGE WIDTH OUT.ppm`
  draws one DjVu page and gives the time.
- `cargo run --release -p cogitata-fb2 --example dump -- FILE` opens an FB2
  book and gives the time.
- To compare with an old version, make a worktree:
  `git worktree add /path/old <commit>`. Build the example there with a
  different `--target-dir`. Then compare the images with
  `magick compare -metric PSNR old.ppm new.ppm null:`.
  PSNR 120 means that the images are identical.

## 3. Results

### 3.1 Cogitata before and after the work

| File | First frame | CPU to start | Memory after 30 pages | CPU for 30 pages |
|---|---|---|---|---|
| pdf-text | 155 -> 138 ms | 90 -> 65 ms | 58 -> 31 MB | 0.72 -> 0.38 s |
| pdf-big | 300 -> 150 ms | 375 -> 180 ms | 68 -> 36 MB | 1.22 -> 1.05 s |
| pdf-scan | 144 -> 137 ms | 135 -> 105 ms | 71 -> 26 MB | 1.27 -> 1.16 s |
| djvu | 620 -> 283 ms | 640 -> 280 ms | 64 -> 30 MB | 0.66 -> 0.63 s |
| epub | 117 -> 112 ms | 0 -> 0 ms | 6 -> 8 MB | 0.12 -> 0.12 s |
| fb2 | 155 -> 139 ms | 90 -> 100 ms | 50 -> 36 MB | 0.19 -> 0.14 s |

The first-frame values are medians of 3 runs on one Xvfb server. See
section 2.2: these values include the slower repeated launches.

The fb2 row was measured again on 2026-11-26, after item 7 (section
4.7). On the same day, with the same method, the commit before item 7
(`2d150c3`) and item 7 gave these values (medians of 3 runs, one Xvfb
server, the novel as a ZIP file):

| Value | Before item 7 | After item 7 |
|---|---|---|
| First frame (cogitata's own trace) | 150 ms | 139 ms |
| Page on screen | 274 ms | 183 ms |
| CPU to start | 135 ms | 100 ms |
| Memory after open | 38 MB | 16 MB |
| Memory after 30 pages | 51 MB | 36 MB |
| CPU for 30 pages | 0.15 s | 0.15 s |

EPUB and FB2 did not become slower in the window. The difference of 2 MB
for EPUB is in the range of the measurement noise.

### 3.2 Cogitata now and mupdf

The PDF rows were measured again on 2026-11-27, cogitata (`a391243`) and
mupdf in turn, 3 runs each, medians. Each launch had a new Xvfb server,
thus the delay of repeated launches (section 2.2) is not in these rows.
The script for one launch is `one.sh` (Appendix A).

| File | Program | Window | Page on screen | CPU to start | Memory after open | Memory after 30 pages | CPU for 30 pages |
|---|---|---|---|---|---|---|---|
| pdf-text | cogitata | **110 ms** | 166 ms | 0.04 s | 19 MB | 30 MB | **0.38 s** |
| | mupdf | 133 ms | **164 ms** | **0.03 s** | **18 MB** | **26 MB** | 0.39 s |
| pdf-big | cogitata | **117 ms** | 200 ms | 0.10 s | 21 MB | **32 MB** | **0.75 s** |
| | mupdf | 134 ms | **158 ms** | **0.03 s** | **16 MB** | 47 MB | 1.05 s |
| pdf-scan | cogitata | **111 ms** | 164 ms | 0.05 s | 21 MB | **26 MB** | **0.81 s** |
| | mupdf | 132 ms | **155 ms** | **0.02 s** | **13 MB** | 44 MB | 1.11 s |

The rows for EPUB, FB2 and DjVu are older. The cogitata values are from
2026-11-26 and 2026-11-27, with repeated launches on one Xvfb server.
The mupdf values are from the first comparison. The work did not change
mupdf.

| File | Program | Page on screen | CPU to start | Memory after open | Memory after 30 pages | CPU for 30 pages |
|---|---|---|---|---|---|---|
| epub | cogitata | **152 ms** | **0** | **7 MB** | **8 MB** | **0.12 s** |
| | mupdf | 200 ms | 0.06 s | 16 MB | 16 MB | 0.13 s |
| fb2 | cogitata | **192 ms** | **0.11 s** | **17 MB** | **38 MB** | **0.19 s** |
| | mupdf | window after 1.21 s | 1.11 s | 64 MB | 71 MB | 0.36 s |
| djvu | cogitata | 407 ms | 0.30 s | 18 MB | 30 MB | 0.63 s |
| | mupdf | cannot read DjVu | | | | |

The first comparison gave 87 to 96 ms for "Page on screen" of mupdf with
a PDF. The measurement of 2026-11-27 gives 155 to 164 ms with the same
script. The cause of the difference is not known. Use the new values.

Summary:

- Cogitata is better for EPUB and FB2 in all values.
- Cogitata reads DjVu. Mupdf cannot.
- PDF, page on screen: almost equal for a text PDF and a scanned PDF
  (2 to 9 ms). For the large PDF with a JPEG cover, mupdf is
  approximately 40 ms faster.
- PDF, window: the window of cogitata comes approximately 20 ms earlier.
- PDF, CPU for 30 pages: cogitata uses approximately 30 % less for the two
  PDF files with scans, and the same for the text PDF.
- PDF, CPU to start: mupdf uses less (0.01 s less for text, 0.03 to
  0.07 s less for scans).
- PDF, memory: mupdf uses 1 to 8 MB less directly after the open. After
  30 pages, cogitata uses 15 to 18 MB less for scans, and mupdf 4 MB less
  for text.

### 3.3 First comparison with llpp and KOReader (before the work)

Values are averages of 2 runs. See section 2.2 for the cautions about
llpp and KOReader.

| File | Program | Page on screen | Memory after open | Memory after 30 pages | CPU for 30 pages |
|---|---|---|---|---|---|
| epub | llpp | 293 ms | 129 MB | 274 MB | 6.1 s |
| | KOReader | 412 ms | 118 MB | 119 MB | 0.92 s |
| fb2 | llpp | not measured | 167 MB | 310 MB | 5.1 s |
| | KOReader | 418 ms | 122 MB | 132 MB | 0.91 s |
| pdf-text | llpp | 215 ms | 139 MB | 288 MB | 7.4 s |
| | KOReader | 458 ms | 133 MB | 207 MB | 1.2 s |
| pdf-big | llpp | 255 ms | 194 MB | 514 MB | 7.0 s |
| | KOReader | 514 ms | 130 MB | 230 MB | 1.9 s |
| pdf-scan | llpp | 236 ms | 134 MB | 534 MB | 6.9 s |
| | KOReader | 495 ms | 131 MB | 236 MB | 2.0 s |
| djvu | KOReader | 673 ms | 143 MB | 208 MB | 2.2 s |

### 3.4 Terminal reader (EPUB and FB2 only)

Build: `cargo build --release -p cogitata --no-default-features --features tui`.
The binary is 0.9 MB. It depends only on `rustix` and `miniz_oxide`.

| File | First page | Memory after open | Memory after 30 pages | One page turn |
|---|---|---|---|---|
| epub | 6 to 12 ms | 3.3 MB | 3.6 MB | 1 ms |
| fb2 (before item 6) | approximately 200 ms | 48 MB | 25 MB | 1 ms |
| fb2 (after item 6) | approximately 90 ms | 39 MB | 25 MB | 1 ms |
| fb2 (after item 7) | approximately 32 ms | 8.3 MB | 8.4 MB | 1 ms |

### 3.5 Cogitata 0.1.4 and mupdf 1.28.7 (2027-01-02)

`bench/compare.sh` made this table. Run it again to make the table again:

```
mkdir -p bench/samples        # put the sample books there (the folder is not in git)
bench/compare.sh              # or: bench/compare.sh BOOK...
```

- The script builds cogitata, then launches each program with each book:
  one warm-up launch, then 3 measured launches in turn. The table gives
  the medians.
- Each launch has a new Xvfb server and an empty home directory.
- The script cannot stop in a wait. Each wait has a limit, and a launch
  that is longer than 60 s (`LIMIT`) is stopped. The script stops only
  the process IDs that it started.
- If the first page is blank, the picture is one flat colour. Then "Page
  on screen" is the time when the script first saw that picture, after
  the program did no work for 1.5 s. The first page of mupdf for the EPUB
  and the FB2 samples is blank.

The samples are those of section 2.3, with two differences: the EPUB is
a different book (14 MB), and the text PDF is possibly a different file
(62 pages, 0.9 MB). The script gives the FB2 to mupdf unzipped.

| File | Program | Window | Page on screen | CPU to start | Memory after open | Memory after 30 pages | CPU for 30 pages |
|---|---|---|---|---|---|---|---|
| djvu | cogitata | 195 ms | 451 ms | 0.47 s | 24 MB | 35 MB | 0.69 s |
|  | mupdf | cannot open | | | | | |
| epub | cogitata | 98 ms | 147 ms | 0.22 s | 18 MB | 18 MB | 0.07 s |
|  | mupdf | 650 ms | 668 ms | 0.55 s | 78 MB | 82 MB | 0.10 s |
| fb2 | cogitata | 102 ms | 179 ms | 0.20 s | 18 MB | 39 MB | 0.14 s |
|  | mupdf | 1233 ms | 1253 ms | 1.14 s | 64 MB | 68 MB | 0.23 s |
| pdf-big | cogitata | 102 ms | 195 ms | 0.11 s | 23 MB | 30 MB | 0.37 s |
|  | mupdf | 125 ms | 144 ms | 0.03 s | 16 MB | 46 MB | 0.63 s |
| pdf-scan | cogitata | 101 ms | 155 ms | 0.05 s | 23 MB | 28 MB | 0.44 s |
|  | mupdf | 116 ms | 134 ms | 0.02 s | 14 MB | 41 MB | 0.71 s |
| pdf-text | cogitata | 99 ms | 150 ms | 0.04 s | 22 MB | 32 MB | 0.30 s |
|  | mupdf | 117 ms | 141 ms | 0.02 s | 18 MB | 25 MB | 0.20 s |

Results:

- PDF, window: cogitata shows its window 15 to 23 ms before mupdf.
- PDF, page on screen: mupdf is 9 ms faster for the text PDF, 21 ms for
  the scans with a text layer and 51 ms for the large PDF with a JPEG
  cover.
- PDF, 30 pages: for the scans, cogitata uses approximately 40% less
  CPU and 13 to 16 MB less memory. For the text PDF, mupdf uses 0.10 s
  less CPU and 7 MB less memory.
- PDF, start: mupdf uses less CPU (0.02 to 0.08 s less) and 4 to 9 MB
  less memory.
- EPUB: cogitata shows the page in 147 ms and uses 18 MB. Mupdf shows
  it in 668 ms and uses 78 MB.
- FB2: cogitata shows the page in 179 ms and uses 18 MB. Mupdf shows it
  in 1253 ms and uses 64 MB.
- Mupdf cannot read DjVu.
- The windows do not have the same size: cogitata opens 820 x 1040
  pixels, mupdf 794 x 720. Thus cogitata paints more pixels for each
  page.

## 4. Completed changes

### 4.1 Item 1: trim margins of the visible page only

- Problem: with trim on, the reader drew up to 6 pages before it showed
  the first page. It used these pages to find the margins.
- Change: the reader measures only the visible page before the first
  frame. It measures the other pages when it has no other work. It
  applies the new margins when the next page comes into view. Thus the
  visible page does not move.
- Files: `crates/engine/src/pageview.rs` (then in `crates/app`), `crates/app/src/reader.rs`,
  `crates/app/src/window.rs`.

### 4.2 Item 3: DjVu background to the necessary scale

- Problem: the reader decoded the IW44 background at full resolution.
  Then it made it smaller. The finest wavelet steps are most of the work.
- Change: the reader stops the wavelet reconstruction at the scale that
  the page needs (a power of 2, as DjVuLibre does).
- Result: a colour cover at 800 pixels: 480 -> 245 ms. At full size the
  image is identical.
- Files: `crates/djvu/src/iw44.rs`, `crates/djvu/src/document.rs`,
  `crates/djvu/src/book.rs`.

### 4.3 Item 2: PDF scans and photographs

- Correction of the first analysis: the large PDF does not contain JPEG
  scans. It contains CCITT fax scans. Only the cover is a JPEG.
- Change for bitonal scans: the reader counts the black and white pixels
  directly from the bits. It does not unpack the page to one byte for
  each pixel (13 MB for one page). It uses prefix sums and a table of bit
  counts. The table is necessary because the x86-64 base target has no
  POPCNT instruction. The result is identical pixel for pixel.
- Change for photographs: the reader decodes a JPEG at 1/2, 1/4 or 1/8 of
  its size if the page shows it smaller. It uses the crate `jpeg-decoder`
  for grey and RGB JPEGs. CMYK JPEGs and full-size JPEGs use `zune-jpeg`
  as before.
- Change for averaging: the reader adds full rows at a time.
- Result: one scanned page at 600 pixels: 24 -> 17 ms. The JPEG cover:
  80 -> 34 ms.
- Files: `crates/pdf/src/render/picture.rs`, `crates/pdf/src/render/page.rs`,
  `crates/render/src/bitmap.rs`, `crates/app/src/pdf.rs`.

### 4.4 Item 4: pages near the view

- Problem: the reader kept up to 12 drawn pages or 160 MB.
- Change: the reader keeps the pages in view, and the pages of one row
  before and one row after. The limit is 48 MB. It removes a page that it
  drew in other colours or at another size.
- Result: memory after 30 pages decreased by approximately 50 %.
- File: `crates/engine/src/pageview.rs` (then in `crates/app`).

### 4.5 Item 6: FB2 memory

- Change: UTF-8 bytes become text without a copy. The reader releases the
  bytes, then the XML tree, as early as possible. It packs each chapter
  into a compact byte form (`cogitata_model::pack`) and unpacks a chapter
  when it is necessary.
- Result: the heap peak while the reader opens the 14 MB novel decreased
  from 52 MB to 37 MB. The first page in the terminal reader comes after
  90 ms (before: 200 ms).
- Not solved: the memory after reading stays at approximately 25 MB. The
  memory allocator keeps this memory after the peak. Compression of the
  packed chapters did not decrease it and made the open 25 ms slower.
  Thus the code does not use compression.
- Files: `crates/model/src/pack.rs`, `crates/fb2/src/book.rs`,
  `crates/fb2/src/encoding.rs`.

### 4.6 Item 5: PDF glyph cache

- Problem: the reader converted the outline of each glyph to pixels each
  time. This was approximately 89 % of the time of a text page.
- Change: a cache keeps the coverage of each glyph for each size, shape
  and position in a pixel (to 1/4 pixel). The cache stays from page to
  page. The limit is 8 MB. Outlined text, clip text, very large glyphs
  and turned glyphs use the old path method.
- Result: CPU for 30 pages of a text PDF: 0.74 -> 0.38 s. This is equal
  to mupdf.
- Files: `crates/pdf/src/render/glyphs.rs`, `crates/pdf/src/render/page.rs`,
  `crates/pdf/src/render/raster.rs`, `crates/pdf/src/render/mod.rs`.

### 4.7 Item 7: FB2 read in a stream

- Problem: the reader loaded the full file, made a full XML tree, and
  kept all the pictures as base64 text in memory.
- Change: the reader reads the XML in a stream of 64 KB portions and
  stops where the pictures start. It does not hold the full file.
  The layers are:
  - `source.rs`: trait `Source`, bytes of the XML from an offset. The
    adapters are `Plain` (a file or memory) and `cogitata_zip::EntryStream`
    (a ZIP entry that is inflated while it is read).
  - `encoding.rs`: `Transcoder`, bytes to text in a stream.
  - `scan.rs`: `Scanner`, cuts the text into pieces (the description,
    each top-level section, the content between sections).
  - `build.rs`: `Builder`, makes chapters from one piece at a time.
  - `binaries.rs`: `Binaries`, finds the pictures on the first request
    and reads one picture from the file each time.
  - `book.rs`: `Fb2Book`, connects the layers.
- New in the zip crate: `EntryStream` reads a part of an entry from an
  offset. It keeps a checkpoint of the inflate state for each 1 MB of
  data (approximately 45 KB for each checkpoint). Thus a later read
  starts from the nearest checkpoint, not from the start.
- Links by id get their chapter when the book gives the chapter
  (`Fb2Book::chapter`), because the target can be later in the file.
- Base64 decoding uses a table and writes 3 bytes at a time.
- Result for the 14 MB novel with 30 pictures (ZIP file):

| Value | Before | After |
|---|---|---|
| Time to open the book (backend only) | 90 ms | 26 ms |
| Memory after open (backend only, RSS) | 25 MB | 7.6 MB |
| Peak memory during open (backend only) | 39 MB | 7.9 MB |
| Terminal reader: first page | 90 ms | 32 ms |
| Terminal reader: memory | 39 MB, then 25 MB | 8.3 MB |
| Window: memory after open | 38 MB | 16 MB |
| Window: memory after 30 pages | 51 MB | 37 MB |
| Read all 30 pictures (8.4 MB) | 68 ms | 85 ms |

- The window keeps decoded pictures of the book in a cache (engine,
  limit 48 MB). That is the memory after 30 pages. It is not memory of
  the FB2 backend.
- Regression check: the example `digest` gives a fingerprint of all
  chapters, weights, contents, metadata and pictures of a book. For 117
  FB2 files on this machine, the old backend and the new backend give
  the same fingerprint.
  `cargo run --release -p cogitata-fb2 --example digest -- FILE`
- The scanner uses the same rules as the XML parser to find a tag
  (comments, CDATA, processing instructions, declarations, a `<` that
  is not a tag, the full name of an end tag). The review found
  differences. They are corrected in the same commit.
- The stream of a ZIP entry keeps a maximum of 64 checkpoints
  (approximately 3 MB). After an error, it starts again from a
  checkpoint.
- Limits:
  - A `<section>` in a different element of a body (for example
    `<cite>`) becomes a section of the body.
  - A `<description>` after the text gives the title, the authors and
    the language. It does not give a cover page.
  - The reader does not do a CRC check of a ZIP entry that it reads in
    parts.
  - A body that is one very large top-level section is one piece. The
    memory for that piece is the size of the section.
  - UTF-16 files are read fully into memory (they are rare).
  - The reader keeps the file open while the book is open.

### 4.8 Image changes

The images are not identical to the old images in these cases. The
difference is not visible. Enlarged crops were compared.

- The DjVu background when the page is shown smaller than the scan.
- PDF photographs and covers when the page shows them smaller.
- PDF text, because the glyph position is rounded to 1/4 pixel
  (PSNR 33 to 40 dB).

At full size, the images are the same as before.

### 4.9 Corrections after the code review (2026-11-26)

Each correction has a test, unless the table says "no test".

| Commit | Correction |
|---|---|
| `45c414b` | Markup: `<?` without a name is text. One FB2 book had lost 390 KB of text after a `<?»`. No EPUB of 313 has this sequence. |
| `b5733e9` | FB2 stream (item 7), with the corrections of the review. |
| `f172acc` | DjVu: item 3 decoded the pictures too coarsely (2 to 4 times). Quality against DjVuLibre: 26 dB before, 32 to 34 dB now. The affected pages take 108 ms -> 181 ms. Other pages are the same. |
| `b322a19` | PDF: the widths of a Type 3 font use the units of the font. TeX bitmap fonts had all letters of a word in one place. |
| `738303b` | Window: no continuous repaint below the help (820 ms -> 10 ms CPU in 2 s). The help gets the pointer and the wheel. The wheel uses the drawn width of the panel. |
| `e8ae344` | Fixed pages: no page side is longer than 16 000 pixels. A page that cannot be drawn is not tried again (2000 ms -> 0 ms CPU in 2 s idle). The memory limit uses the largest page of a row. |
| `4a42253` | FB2: the files of macOS in an archive (`__MACOSX`, `._name`) are not the book. The selection is the same each time. |
| `a835b42` | Window: `+` and `-` use the typed character (Italian, German and Spanish keyboards). Test of the bindings only. |
| `40ec463` | Two open readers keep the positions of the two books. |
| `0b04c28` | DjVu: the shared dictionary can be in any included part (books changed with `djvused`). No test in the crate. Checked on a book of 400 pages. |
| `1264216` | PDF glyph cache: a glyph larger than 1024 pixels is not cached (a damaged font asked for 618 GB). Transparent and blended text does not use the cache. |
| `296266d` | Trim: with `--page`, the reader measures the page that it shows. No test. Checked with `--render`. |
| `b001080` | DjVu: a colour page (IW44) is decoded 3 times faster: a bit set of the non-zero coefficients, lifting in an array of the necessary size and by rows, the three components on three threads. Cover of 3092 x 4800 at width 1200: 540 ms -> 150 ms; start of the reader on that book 0.54 s -> 0.17 s. Same bytes on 14 pages and sizes of 2 books. |

Checks for regressions, old code against new code:

- FB2: 160 files give the same chapters, contents, metadata and pictures.
- PDF: 441 pages of 220 files are identical. One page (Type 3 font) is
  different and is now correct.
- DjVu: 174 pages of 59 files are identical after `f172acc`.
- Window, the six sample files, old and new in turn on one Xvfb server:
  no difference larger than the noise, except FB2 memory (38 -> 17 MB
  after open, 51 -> 38 MB after 30 pages).

### 4.10 Work of 2026-11-27: profiles, scans, JPEG, fonts

The list of section 6 had six tasks. Each task started with a
measurement. The measurements showed that the estimates for three tasks
were wrong. The work went to the places that the profiles showed.

Tasks that were examined and not changed:

| Task | Estimate before | Measurement | Result |
|---|---|---|---|
| 1. Read the PDF page tree lazily | Start of a large PDF 2 to 3 times faster | The open of the PDF with 638 pages takes 5 ms (9 ms the first time). The bookmarks take less than 1 ms. | No change. The time to start is not in the open. |
| 2. Load the interface font in parallel | 5 to 10 ms | The read of the font takes 0.2 ms. | No change. |
| 3. Do not load the X11 input method | 10 ms | Xlib uses approximately 5 ms of CPU to read the file `Compose`. winit 0.30 always opens an input method. `XMODIFIERS=@im=none` does not prevent the read. `XCOMPOSEFILE` prevents it, but then dead keys do not work. | No change is possible without a change to winit. |

Where the time to start goes (profile with `perf`, pdf-text, the first
350 ms): 22 % is the drawing of pictures on the page, 25 % is the JPEG
decoder, 10 % is the read of `Compose`. The reader draws the first page
two times: one time small, to measure the margins for the trim, and one
time for the frame. Each picture of the page is decoded two times.

Changes:

- **Scans (`37db106`).** A scanned page took 37 ms at a width of 1000
  pixels: 40 % to make the scan smaller, 28 % to put it on the page,
  12 % to decode the fax data.
  - `count_bits` adds the rows of a block 8 pixels at a time (table
    `SPREAD`) and adds the columns one time for each block.
  - `Picture::draw` writes an opaque picture without a clip shape row by
    row (`solid_row`).
  - `ccitt::write_row` sets the ends of a run with masks.
  - Result: 37 -> 18.5 ms (width 1000), 20.5 -> 10.3 ms (width 700).
    The pages are identical bit for bit.
- **JPEG (`463ed32`).** New crate `cogitata-jpeg`: baseline JPEG decoded
  directly to 1/2, 1/4 or 1/8 of the size, on one thread. Modules:
  `frame` (headers to data), `bits` and `huffman`, `block` (coefficients
  to pixels), `scan` (blocks to planes), `colour` (planes to pixels).
  - Measured on 1528 files (946 baseline, 582 progressive), time by the
    clock: 1/4 is 17 % faster, 1/8 is 25 % faster, 1/2 is 7 % slower for
    pictures of 1 megapixel and more.
  - Thus `cogitata_render::decode_jpeg_at_least` gives baseline files to
    `cogitata-jpeg`, but not large pictures at 1/2. Those, and progressive
    files, go to `jpeg-decoder` as before. Nothing became slower.
  - The colour of the new decoder is more accurate (it decodes each
    component to the resolution of the picture).
  - 79 of 441 test pages changed. The largest difference is PSNR 37 dB.
- **Fonts (`a391243`).** The fonts of a PDF were kept without a limit
  (review finding U18). They are now in a store with a budget
  (`crates/pdf/src/recent.rs`, 16 MB for font files, 4 MB for tables).
  A file with 1000 pages and 1000 fonts: 70 -> 33 MB.
  - The glyph cache was examined: a limit of 8, 4 or 2 MB gives the same
    memory for a text PDF. It stays at 8 MB.

Results in the window (start of the day -> end of the day, medians of 3
runs, old and new in turn on one Xvfb server):

| File | Page on screen | CPU to start | CPU for 30 pages |
|---|---|---|---|
| pdf-text | 189 -> 175 ms | 70 -> 40 ms | 0.35 -> 0.36 s |
| pdf-big | 214 -> 207 ms | 170 -> 107 ms | 1.06 -> 0.65 s |
| pdf-scan | 176 -> 170 ms | 110 -> 53 ms | 1.15 -> 0.77 s |

EPUB, FB2 and DjVu did not change (same values in the same test).

## 5. Analysis of the remaining differences

### 5.1 Start-up timeline (pdf-text, from strace)

| Time | Event |
|---|---|
| 0 to 2 ms | The process starts. |
| 2 to 17 ms | The reader opens the PDF and the fonts. |
| 19 to 32 ms | The reader connects to X. libX11 loads the input method tables. The file `Compose` takes approximately 10 ms. |
| 37 to 65 ms | The reader prepares the window and paints the first frame. It reads the interface font `NotoSans` from disk at 62 ms. The read takes 0.2 ms (measured 2026-11-27). |

### 5.2 Other findings

- `jpeg-decoder` starts 3 threads for each JPEG larger than 128 x 128
  pixels. No setting stops this. The crate selects the worker inside.
- Text PDF page (1000 pixels, one page, cold cache): 9 ms.
  Before the glyph cache: 13 ms.
- Scanned page: the sampling of the reduced picture to the screen is
  approximately 22 % of the time. The CCITT decoder is approximately 15 %.

## 6. Work that remains

Section 4.10 gives the result of the first list of this section (tasks 1
to 6). This is the new list. Values in the column "Possible gain" are
estimates. Measure each change before and after.

| # | Task | Problem now | Possible gain | Size of work |
|---|---|---|---|---|
| 1 | **Done 2026-12-24.** The margins of the books read last are in the state file (`trimmed`, with the size and the date of the file). From the second opening the first page is drawn one time, and the pages near it are checked as they are drawn. | The first opening of a book, a place more than 60 pages from where the margins were measured, and a book opened on a page without margins (a cover) still need the measurement. | Best of 17, old and new alternately on a busy computer: scans 46.5 -> 41.3 ms and 42.4 -> 35.1 ms, text PDF 34.8 -> 31.0 ms, DjVu 33.4 -> 31.8 ms. CPU from the start to rest: 100 -> 50, 120 -> 60, 60 -> 40, 90 -> 60 ms (steps of 10 ms). | - |
| 2 | Read progressive JPEG files in `cogitata-jpeg` (coefficients in several scans). | 38 % of the sample files are progressive. They go to `jpeg-decoder`. | Then task 3 is possible. | Medium, approximately 250 lines. The refinement scans are the difficult part. |
| 3 | Make `cogitata-jpeg` as fast as `jpeg-decoder` for large pictures at 1/2: decode the codes on one thread and make the pixels on a second thread (two stages). Then remove `jpeg-decoder`. | At 1/2, one thread is 7 % slower (on a large cover, 43 ms against 34 ms). `jpeg-decoder` starts 3 threads for each picture. | One dependency less. No threads for small pictures. | Medium. |
| 4 | Make the fax decoder (`ccitt::decode`) faster: a table for the modes, a faster search in the line above. | It is now approximately 25 % of a scanned page (5 ms of 18.5 ms). | 10 to 15 % on scanned pages. | Small to medium. |
| 5 | Decrease the memory that stays after a large picture: decode the fax data and the JPEG in bands, not as one full picture. | After a 15 megapixel cover, the process keeps approximately 20 MB that the allocator does not give back. | 5 to 15 MB after such a page. | Medium. |

Recommended order: 4, then 2 and 3, then 5.

Rules for each task:

1. Measure before the change. Make a profile first (`perf record -e
   cpu-clock:u`, a build with `CARGO_PROFILE_RELEASE_STRIP=false
   CARGO_PROFILE_RELEASE_DEBUG=1`). Three estimates of the first list
   were wrong.
2. Make the change. Do not break the architecture (ports and adapters,
   one task for each module).
3. Add tests.
4. Run all the tests and clippy for the three builds. Set
   `CARGO_TERM_COLOR=never` when you count warnings with `grep`.
5. Measure after the change. Compare with the old build on the same
   pages (`pdfreg.sh` in section 2.4 compares the drawn pages).
6. Make one commit for each task. Put the measured values in the commit
   message.

## 7. Other open items

- The AppImage in `packaging/build/` is old. It does not contain the
  terminal reader and the performance work. Build it again with
  `packaging/build-appimage.sh`.
- The Flatpak manifest `packaging/it.golovchenko.Cogitata.yml` is not tested.
  `flatpak-builder` is not installed.

## 8. Review findings that are not corrected

The review (2026-11-26) confirmed these problems. They are not
corrected. Most of them need a damaged file or a file made to cause
them. The numbers (U9 and so on) are the numbers of the review.
(Corrected since: U12, damaged cross-reference tables, in 5eafd6d; U18,
fonts that were never released, in a391243; U6, U7, U8, U25 and U26,
nested and circular data, in 0fc9952; U9, titles in PDFDocEncoding, and
U10, wide fax pictures, on 2026-12-24; U27, U33 and U36 after it. U27
stopped only builds that check for overflow, not the release build.)

Window:

- U34: with 20 000 entries in the contents, each key in the pinned
  panel takes approximately 0.4 s.
- U39: a font installed in an existing font directory does not make
  the font cache invalid.
- U40: each copy to the clipboard leaves one `xclip` process until the
  program exits.
- U41: after a panel closes, a click without pointer movement can go to
  an old position on the progress line.

PDF:

- U11: nested clip paths use approximately 3.7 MB for each level.
- U14 (part): two glyphs that touch show a thin grey line between them.
- U17: with a CJK locale, a font collection gives the wrong face. Each
  substituted font copies a table of 15 MB.

FB2 and ZIP:

- A read error in the text of a damaged archive stops the open. The
  chapters before the damage are not shown.
- A picture that cannot be decoded is read again at each repaint.

## Appendix A. Measurement scripts

### A.1 `one.sh`

```bash
#!/bin/bash
# one.sh LABEL FILE CMD... : full process tree. Window, first content
# (the window image stops changing), CPU and memory (PSS) when settled,
# CPU and PSS after 30 page turns, CPU in 3 s idle.
# Output: LABEL|window ms|content ms|start CPU ms|MB|30-page CPU ms|MB|idle CPU ms
label="$1"; file="$2"; shift 2; hz=$(getconf CLK_TCK)
tree() { local p=$1; echo $p; for c in $(pgrep -P $p 2>/dev/null); do tree $c; done; }
cpu() { local t=0; for p in $(tree $pid); do v=$(awk '{print $14+$15}' /proc/$p/stat 2>/dev/null); t=$((t+${v:-0})); done; echo $t; }
mem() { local t=0; for p in $(tree $pid); do v=$(awk '/^Pss:/{print $2}' /proc/$p/smaps_rollup 2>/dev/null); t=$((t+${v:-0})); done; echo $t; }
ms() { echo $(( ($(date +%s%N)-t0)/1000000 )); }
before=" $(xdotool search --onlyvisible --name '' 2>/dev/null | tr '\n' ' ') "
t0=$(date +%s%N)
"$@" "$file" >/dev/null 2>&1 & pid=$!
win=""
while [ -z "$win" ]; do
  # KOReader shows a temporary window first: wait for its real window.
  cands=$(case "$label" in *koreader*) xdotool search --onlyvisible --name ' - KOReader' 2>/dev/null;; *) xdotool search --onlyvisible --name '' 2>/dev/null;; esac)
  for w in $cands; do
    case "$before" in *" $w "*) ;; *) win=$w; break;; esac
  done
  [ $(ms) -gt 10000 ] && { echo "$label|no window"; kill $pid; exit; }
  sleep 0.005
done
# First content: not one flat colour, and the same image 3 times.
t_win=$(ms); prev=""; same=0; t_c=""
while [ $(ms) -lt 10000 ]; do
  img=$(xwd -id $win -silent 2>/dev/null | magick xwd:- -resize 200x200 -format "%[fx:standard_deviation>0.01] %#" info: 2>/dev/null)
  t=$(ms); h=${img#* }
  if [ "${img%% *}" = 1 ] && [ "$h" = "$prev" ]; then same=$((same+1)); [ $same -ge 2 ] && break
  else same=0; t_c=$t; fi
  prev=$h
done
sleep 1; c0=$(cpu); m0=$(mem)
xdotool windowactivate --sync $win 2>/dev/null; xdotool windowfocus $win; sleep 0.3
for i in $(seq 30); do xdotool key --window $win Next; sleep 0.15; done; sleep 1.5
c1=$(cpu); m1=$(mem); sleep 3; c2=$(cpu)
echo "$label|$t_win|$t_c|$((c0*1000/hz))|$((m0/1024))|$(( (c1-c0)*1000/hz ))|$((m1/1024))|$(( (c2-c1)*1000/hz ))"
for p in $(tree $pid | tac); do kill $p 2>/dev/null; done; sleep 0.5
```

### A.2 `trace.sh`

```bash
#!/bin/bash
# trace.sh BINARY FILE : ms from the start to the first painted frame
# (cogitata's own trace), 3 runs.
export HOME=$PWD/home
for r in 1 2 3; do
  T=$(mktemp); t0=$(date +%s%N)
  COGITATA_TRACE=1 "$1" "$2" 2>$T >/dev/null & pid=$!
  until grep -aq "^frame" $T; do sleep 0.002; done
  echo -n "$(( ($(date +%s%N)-t0)/1000000 )) "
  sleep 1.5; kill $pid; wait $pid 2>/dev/null; rm -f $T
done; echo
```

Use a separate `HOME` for the measurements. Then the measurements do not
change your own reading positions and settings.
