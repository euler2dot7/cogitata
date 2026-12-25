# Assessment of the architecture

- Project: cogitata, commit `1b58cb8`, date 2026-12-24
- Scope: build files, crate structure, public interfaces, and the code inside the crates. The
  module dependencies of all 18 crates were measured. The code was read in the parts where the
  numbers or the known defects pointed: `pdf`, `djvu`, `epub`, `fb2`, `layout`, `engine`, `app`.
- Method: the skill `model-first-development`. The models below were made **after** the code. They
  describe the code as it is.

## Summary

The project is well structured, between the crates and inside most of them. Dependencies go in one
direction, and the format crates are built from small modules with one task each. There are three
weak places. Damaged files can stop the program: four crafted files did this, and two of these
defects were not known. The window's `Reader` does control and presentation together, and it also
holds rules for PDF and DjVu pages that belong in the engine. The requirements are not written.
First step: put limits on nested and circular data in files.

**Corrected after this assessment (2026-12-24):** No. 5 (`5d97474`; the rules that differ between the
formats stay in `pdf` and `djvu`), No. 7 (`d822123`), and the nested and circular data of No. 1
(`0fc9952`). The rest of No. 1: U36 (`e0d830f`), U33 (`4420a3a`), U27 (`609ece8`). The text below describes the code before
these corrections.

| Question | Answer |
|---|---|
| Are the crates separated in layers? | Yes. 18 crates, 41 dependencies, 0 in the wrong direction |
| Does the domain know a technology? | `model` has no dependencies. `annotations` reads the clock |
| Are the modules inside the crates separated? | Mostly. 156 modules, 3 small circles of two modules each |
| Does control depend on presentation? | Between crates, no. Inside `crates/app`, yes: `reader.rs` |
| Do outside parts realise interfaces of the inside? | Yes, with one exception: the clipboard |
| Does the project follow the full method? | No. Requirements, use cases and traceability are missing |

## Diagrams

Grey: presentation. Yellow: control. Blue: domain and services. Green: interface. Orange: adapter,
platform. Pink: the part that builds the system. A dotted arrow means "depends on".

### 1. Which layers does cogitata have?

```mermaid
---
title: "Package: layers of cogitata"
---
flowchart TB
    subgraph app["Application"]
        direction LR
        P["Presentation<br/>window (app), terminal (tui)"]
        C["Control<br/>engine: Session"]
        L["Services<br/>layout, annotations"]
        D["Domain<br/>model: Chapter, Locator, BookSource"]
        P -.-> C
        C -.-> L
        L -.-> D
    end
    subgraph ada["Adaptation"]
        direction LR
        F["Book formats<br/>epub, fb2, pdf, djvu"]
        G["Fonts and pictures<br/>fonts, bundled-fonts, render, hyphen"]
        S["System<br/>Store, Disk, SystemClipboard, Terminal"]
    end
    subgraph pla["Platform"]
        O["winit, softbuffer, rustix, fontconfig, files"]
    end
    app -.-> ada
    ada -.-> pla
    classDef pres fill:#e2e2e2,stroke:#555,color:#111
    classDef ctrl fill:#fff3a8,stroke:#8a7a00,color:#111
    classDef dom fill:#cfe8fa,stroke:#2b6a99,color:#111
    classDef plat fill:#fbdcb8,stroke:#a3631a,color:#111
    classDef band fill:#fafafa,stroke:#888,color:#111
    class P pres
    class C ctrl
    class L,D dom
    class F,G,S,O plat
    class app,ada,pla band
```

The arrow between the bands is a simplification. The book formats are not used by the control:
they realise `BookSource`, which is in the domain. `engine` cannot reach a format crate, and no
format crate can reach another one, the engine or a front end.

### 2. Which crate depends on which?

```mermaid
---
title: "Package: crates and their dependencies"
---
flowchart TB
    app["app<br/>gui.rs, terminal.rs"]
    tui["tui"]
    engine["engine"]
    render["render, jpeg"]
    hyphen["hyphen"]
    layout["layout"]
    ann["annotations"]
    text["epub, fb2<br/>with zip, markup, css"]
    pages["pdf, djvu"]
    fonts["fonts, bundled-fonts"]
    model["model"]
    app -.-> tui
    app -.-> hyphen
    app -.-> text
    app -.-> pages
    tui -.-> engine
    engine -.-> render
    engine -.-> ann
    render -.-> layout
    hyphen -.-> layout
    layout -.-> fonts
    layout -.-> model
    ann -.-> model
    text -.-> model
    pages -.-> model
    classDef pres fill:#e2e2e2,stroke:#555,color:#111
    classDef ctrl fill:#fff3a8,stroke:#8a7a00,color:#111
    classDef dom fill:#cfe8fa,stroke:#2b6a99,color:#111
    classDef plat fill:#fbdcb8,stroke:#a3631a,color:#111
    classDef root fill:#f9cbd3,stroke:#a33b50,color:#111
    class app root
    class tui pres
    class engine ctrl
    class layout,ann,model dom
    class render,hyphen,text,pages,fonts plat
```

Only the shortest path is drawn. For example, `app` also uses `engine` directly. All arrows go down.
`app` is the only crate that knows the formats, because it selects them.

### 3. What is inside the window front end?

```mermaid
---
title: "Package: modules of the window in crates/app"
---
flowchart TB
    gui["gui.rs<br/>builds the system"]
    window["window.rs<br/>window loop, trait Host"]
    reader["reader.rs<br/>Reader: state, commands and painting"]
    command["command.rs<br/>Command, key table"]
    views["Views<br/>topbar, sidebar, menu, appearance,<br/>opener, notes, progress, turner"]
    paged["engine: paged.rs, pageview.rs<br/>fixed pages: place, zoom, search, selection"]
    ports["library.rs, clipboard.rs<br/>traits and their adapters"]
    store["store.rs<br/>state file"]
    winit["winit"]
    gui -.-> window
    gui -.-> store
    window -.-> reader
    window -.-> winit
    reader -. "A" .-> views
    reader -.-> paged
    reader -.-> ports
    views -.-> command
    ports -.-> store
    command -. "B" .-> winit
    classDef pres fill:#e2e2e2,stroke:#555,color:#111
    classDef ctrl fill:#fff3a8,stroke:#8a7a00,color:#111
    classDef iface fill:#b9efb4,stroke:#2d7a27,color:#111
    classDef plat fill:#fbdcb8,stroke:#a3631a,color:#111
    classDef root fill:#f9cbd3,stroke:#a33b50,color:#111
    class gui root
    class window,store,winit plat
    class reader,command,paged ctrl
    class views pres
    class ports iface
```

There are no circular dependencies between the modules. The arrows **A** and **B** are the two places
that differ from the method: control depends on presentation (A) and on the platform (B).

### 4. How do the outside parts connect?

```mermaid
---
title: "Class: interfaces and the parts that realise them"
---
classDiagram
    direction LR
    class Session:::ctrl
    class Annotations:::dom
    class Reader:::ctrl
    class BookSource:::iface {
        <<interface>>
        chapter()
        resource()
    }
    class Hyphenator:::iface {
        <<interface>>
    }
    class AnnotationStore:::iface {
        <<interface>>
    }
    class Library:::iface {
        <<interface>>
        recent()
        folder()
    }
    class EpubBook:::plat
    class Fb2Book:::plat
    class PdfPages:::plat
    class DjvuBook:::plat
    class PatternHyphenator:::plat
    class FileStore:::plat
    class Disk:::plat
    Session ..> BookSource
    Session ..> Hyphenator
    Session *-- Annotations
    Annotations ..> AnnotationStore
    Reader *-- Session
    Reader ..> Library
    BookSource <|.. EpubBook
    BookSource <|.. Fb2Book
    BookSource <|.. PdfPages
    BookSource <|.. DjvuBook
    Hyphenator <|.. PatternHyphenator
    AnnotationStore <|.. FileStore
    Library <|.. Disk
    classDef ctrl fill:#fff3a8,stroke:#8a7a00,color:#111
    classDef dom fill:#cfe8fa,stroke:#2b6a99,color:#111
    classDef iface fill:#b9efb4,stroke:#2d7a27,color:#111
    classDef plat fill:#fbdcb8,stroke:#a3631a,color:#111
```

Each interface is in the part that uses it, or below it. This is the rule "contracts are in control"
of the method. Other interfaces with the same form are `FontMetrics`, `GlyphSource`, `FontLocator`,
`PageSource`, `PageRenderer`, `JpegDecoder`, `Console` and `Host`.

### 5. How is the largest crate, `pdf`, built inside?

```mermaid
---
title: "Package: modules inside crates/pdf"
---
flowchart TB
    pages["pages.rs<br/>PdfPages, trait PageRenderer"]
    native["render/mod.rs, page.rs<br/>Native: draws a page"]
    book["book.rs<br/>PdfBook: pages, bookmarks, chapters"]
    parts["render/<br/>raster, picture, face, jbig2, ccitt,<br/>truetype, cff, type1"]
    content["content.rs, text.rs<br/>text of a page to paragraphs"]
    fonts["font.rs, cmap.rs, glyphs.rs<br/>meaning of character codes"]
    file["file.rs, object.rs, filter.rs<br/>objects of the file"]
    security["security.rs, crypt.rs<br/>encrypted files"]
    pages -.-> book
    native -. realises .-> pages
    native -.-> book
    native -.-> parts
    book -.-> content
    content -.-> fonts
    parts -.-> fonts
    fonts -.-> file
    file -. "C" .-> security
    security -. "C" .-> file
    classDef dom fill:#cfe8fa,stroke:#2b6a99,color:#111
    classDef iface fill:#b9efb4,stroke:#2d7a27,color:#111
    classDef plat fill:#fbdcb8,stroke:#a3631a,color:#111
    class pages iface
    class book,content dom
    class native,parts,fonts,file,security plat
```

The text view and the page view share the lower part, and neither knows the other. Arrow **C** is
the only circle in this crate: a file needs its key, and the key is read from the file.

## Inside the crates

| Crate | Structure | Remark |
|---|---|---|
| `model` | Good | Only data and two interfaces. No module circle |
| `epub` | Good | A pipeline: container, package, contents, style, flow. `Resolver` keeps `flow.rs` free of files |
| `fb2` | Good | Bytes, encoding, scan, build. Each step has its own module, and the file is never held whole |
| `djvu` | Good | One module for each coding (`zp`, `bzz`, `jb2`, `iw44`), then `document`, `render`, `book` |
| `pdf` | Good, large | 35 modules. `build_chapter` in `text.rs` is one function of 226 lines with many rules |
| `jpeg`, `zip`, `markup`, `css`, `hyphen`, `fonts`, `render` | Good | Small modules, no circles |
| `layout` | Good, one long function | `Paginator::table` has 202 lines. `table.rs` and `paginate.rs` need each other: they are one type in two files |
| `engine` | Good, one large type | `Session` has 73 public functions in clear groups. `note.rs` and `session.rs` need each other only for `whole_words` |
| `annotations` | Good | The data and its storage are separated by `AnnotationStore` |
| `tui` | Good | Input, screen, panel and reader are separate. `reader.rs` has 980 lines |
| `app` | Weak in `reader.rs` | See No. 2, 3 and 4 below |

Of 1822 functions, 67 have more than 60 lines and 24 more than 100. Most of the long ones are one
`match` with a case for each operator of a format. These are easy to read, and dividing them would
not help. The exceptions are `build_chapter`, `Paginator::table`, `Reader::paint_page` and
`Reader::run_command`: they mix several tasks.

## What is good

| Point | Evidence |
|---|---|
| The domain has no technology | `model` has no dependencies, internal or external |
| The control does not know formats or front ends | `cargo metadata`: `engine` reaches only `annotations`, `fonts`, `jpeg`, `layout`, `model`, `render` |
| The design was tested by a second user interface | `tui` uses `Session` and `layout` without a copy of them |
| Interfaces are small and divided by need | `FontMetrics` to measure and `GlyphSource` to draw (`crates/fonts/src/lib.rs`) |
| Almost no code can stop the program directly | Outside tests there are 5 `expect` calls and no `unwrap` or `panic!`. Each `expect` has a reason that is true |
| Limits exist in most readers | For example `MAX_RESOLVE`, `MAX_WINDOW` and `MAX_OUTLINE_ENTRIES` in `pdf`, `MAX_SHAPES` in `djvu` |
| Reasons are written in the code | Most modules begin with a text that says what they do and why |
| Parts can be tested alone | 405 tests, some in each crate. Test replacements are in the test modules |

## What can be better

| No. | Difference | Evidence | Problem that it causes here | Importance |
|---|---|---|---|---|
| 1 | Nested or circular data in a file has no full limit | See the table "Crafted files" below | The program stops or does not end | High |
| 2 | `Reader` is control and presentation in one type | `reader.rs`: 3056 lines without tests, 50 fields, 124 functions; it runs 51 commands and also paints | Each new screen changes this one type | Medium |
| 3 | What is open over the page is not one state | Separate optional fields: `drawer`, `editor`, `help`, `opener`, `entry`, `menu`, `look`, `note_page`. The order of the checks in `run_command` decides | Two can be open together by mistake. Only agreement prevents it | Medium |
| 4 | The rules of fixed pages are in the front end | `Reader` asks 64 times if the book has fixed pages. `PAGE_TEXT` (`reader.rs:53`), the rule for how a highlight on a PDF page is saved, is only there. `follow_session` and `lead_session` keep two positions equal | Another front end (Android, for example) must copy this, or it cannot read the saved highlights | Medium |
| 5 | `pdf` and `djvu` have the same code for books of pages | In both: `NOMINAL_SCALE`, `DEFAULT_WIDTH`, `image_size`, `resource`, `page_at`, `locator`, `target`, `page_contents` | A change must be made two times. `model/src/paged.rs` already holds a part of it | Medium |
| 6 | The same rules are in both front ends | "Go to page or 40%", the page label and the title of the section are in `app/src/reader.rs` and `tui/src/reader.rs` | A change must be made two times | Medium |
| 7 | Search looks at one piece of text at a time | `find_in` (`session.rs:1462`) compares each `TextRun` alone. Tested: "a bold word" was not found when only "bold" was in bold type | Words with different looks, such as "a **bold** word", are not found as one phrase | Medium |
| 8 | No written requirements, use cases or number targets | Search for "requirement", "use case", "glossary" in the three documents: not found | Nobody can say if a slower start is an error | Medium |
| 9 | Two programs read the drawing commands of a PDF page | `content.rs` (text) and `render/page.rs` (drawing) both handle 20 of the same commands, with the same arithmetic for positions | A correction in one can be forgotten in the other. Then selected text is not where it is drawn | Low |
| 10 | `PageRenderer` promises more than its user accepts | Its text permits PPM, PNG or JPEG. `PdfPages::draw_page` accepts only PPM, and then copies all pixels | None now, because `Native` gives PPM. The copy is unnecessary work for each page | Low |
| 11 | One ID has two meanings | `U9` is "go to a place" in `TODO.md` and "PDFDocEncoding" in `PERFORMANCE.md` | Wrong references | Low |
| 12 | Small breaks of the layer rule | `command.rs:4` uses `winit`; `reader.rs:347` creates `SystemClipboard`; `collection.rs:100` reads the clock; `engine` depends on `render` | A new test can use the real clipboard by mistake. The others cause no problem now | Low |

The build prevents circular dependencies between crates. It does not prevent a new dependency in the
wrong direction if it makes no circle, for example from `engine` to `epub`. Today only agreement
prevents this.

### Crafted files

Each file was made for this test and opened with `--render`, with a limit of 8 s and 4 GB.

| File | Result | Cause | Known before? |
|---|---|---|---|
| PDF, the page tree contains itself two times | Does not end | `collect_pages` (`pdf/src/book.rs:434`) limits the depth to 64, but two branches at each level make 2^64 steps | Yes, U6 |
| PDF, a form draws itself 10 times | Does not end | `Painter::run` limits the depth to 12, but not the total number of forms | Yes, U7 |
| EPUB, 20 000 nested `<div>` | Stops: stack overflow | `Builder::children` and `element` (`epub/src/flow.rs`) call each other without a limit. 8 000 levels are still correct | **No** |
| FB2, 200 000 nested `<section>` | Stops: stack overflow | Most likely `Builder::section` (`fb2/src/build.rs:236`), which calls itself without a limit. 20 000 levels are still correct | **No** |
| A file name that is not UTF-8 | Stops | `main.rs:69` uses `std::env::args` | Yes, U36 |

By reading only: `bzz::decode` in `djvu` has no limit on the total size (U26), nested DjVu bookmarks
have no depth limit (U25), and `gui.rs:216` uses the saved `font_px` without the limits that
`Reader` has for the same value (U33).

## Documents that do not agree with the code

| Document | Says | Code |
|---|---|---|
| `README.md`, diagram and crate table | 17 crates. `djvu` is missing | `crates/djvu` exists and is used |
| `README.md:205` | `engine` depends on "all of the above except epub" | It depends on `annotations`, `fonts`, `layout`, `model`, `render` |
| `README.md:409` | Formats other than EPUB, FB2 and PDF are not implemented | DjVu is implemented |
| `README.md:300` | A click on the page number in the bar, and buttons for fit and trim | The bar has four buttons: panel, appearance, bookmark, menu |
| `README.md`, design rules | "Never fail on bad input" | See No. 1 |

## Recommendations

| No. | Action | Solves | Work | When |
|---|---|---|---|---|
| 1 | Give each reader of nested data a depth limit **and** a total limit. Remember the visited nodes in the PDF page tree. Keep each crafted file as a test | 1 | Medium | Done |
| 2 | Accept file names that are not UTF-8, and limit `font_px` when it is read | 1 | Small | Done |
| 3 | Move the shared code for books of pages from `pdf` and `djvu` to `model/src/paged.rs` | 5 | Small | Done |
| 4 | Move the shared rules (typed page, section title, `PAGE_TEXT`) to `engine` | 4, 6 | Small | Done |
| 5 | Search over a whole paragraph, not one piece of text | 7 | Small | Done |
| 6 | Correct the five statements in the README | Documents | Small | Done |
| 7 | Add a test that reads `cargo metadata` and checks the direction of the dependencies (`crates/app/tests/layers.rs` reads the manifests) | Layer rule | Small | Done |
| 8 | Write one page of requirements: the main use cases, and limits for start time and memory | 8, 11 | Small. You must give the numbers | Now |
| 9 | Make one type for "what is open over the page", then divide `Reader` into control and painting | 2, 3 | Large | When a new screen is added |
| 10 | Move the control of fixed pages to `engine` | 4 | Large | Done in part: the page view, the text on pages and how the session follows are `engine::PageView` and `engine::Paged`, used by the window and by Android. `Reader` still asks many times whether the book has fixed pages |

No work is recommended now for No. 9, 10 and 12. Correct them when you change that code.

## Not checked

- Every line. The font readers (`cff`, `type1`, `truetype`), `jbig2`, `iw44`, `jpeg`, `css` and most
  of `tui` were measured, but not read.
- If the decoders give correct pictures. This is an assessment of structure.
- The other defects in `PERFORMANCE.md` section 8. Only those named above were checked.
- Test coverage. Only the number of tests was counted.
- If the models came before the code: the history starts with the finished program (`0558a39`).
