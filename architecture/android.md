# cogitata for Android: model

This file is the model of the Android app in `android/`: what it must do, how it is divided,
why, and how it is tested. It is short on purpose. The desktop program is described in
`README.md` and `architecture/assessment.md`.

## 1. Requirements

**What was asked for:** an Android app in a folder of its own, as small and as fast as possible,
well designed and useful for reading books, built and tested on emulators of a phone and a
tablet. Earlier: no proprietary libraries; the app is FOSS.

### Functional requirements

| ID | The reader can | Priority |
|---|---|---|
| R1 | open an EPUB, FB2, PDF or DjVu book from the storage of the device, or from another app ("open with") | essential |
| R2 | read it page by page: a tap or a swipe turns the page | essential |
| R3 | continue each book at the place where they stopped | essential |
| R4 | see the books read before, the last one first, and open one of them | essential |
| R5 | go to a part of the book from its contents | essential |
| R6 | see where they are (page, pages in all, the part) and go to another place by a slider | essential |
| R7 | change how the text looks: theme, size, typeface, line spacing, margins | essential |
| R8 | follow a link in the text and come back | important |
| R9 | put a bookmark on a page, see the bookmarks, go to one | important |
| R10 | make a page of a PDF or DjVu larger and move it | important |
| R11 | search for words in the book | important |
| R12 | read on a phone and on a tablet, upright or on its side (two pages on a wide screen) | essential |
| R13 | read the interface in the language of the device, if cogitata has it (ten languages) | important |
| R14 | highlight words in a book of text, in four colours, and write a note on a highlight | important |
| R15 | write the highlights, notes and bookmarks to a file | useful |
| R16 | open a PDF that is locked with a password | useful |
| R17 | know a book in the library by a small picture of its first page | useful |

Not in this version: highlights, selection and links on the pages of a PDF or DjVu; a list of
all places a search found; a password that is remembered.

### Non-functional requirements

The customer gave no numbers. These are **assumptions**, to be confirmed or changed.

| ID | Requirement | Number (assumption) |
|---|---|---|
| N1 | Small | The APK for one processor type is not larger than 5 MB |
| N2 | Fast start | A book is on the screen in 1 s or less after a cold start, on the emulator |
| N3 | Fast pages | A page of text turns in 50 ms or less |
| N4 | Small memory | Not more than 100 MB (PSS) with an EPUB open on a phone screen |
| N5 | Free software | No proprietary library; nothing from Google Play Services |
| N6 | Never fails on bad input | A file that is not a book gives a message, not a crash |
| N7 | Runs on | Android 8.0 (API 26) and later |

### Glossary

| Word | Meaning |
|---|---|
| Book | A file in one of the four formats |
| Library | The list of the books read before |
| Page | What the screen shows of a book at one time |
| Place | A position in the text of a book (`Locator`); it does not depend on the screen |
| Look | Theme, text size, typeface, line spacing and margins |
| Core | The Rust code of cogitata that both the desktop and Android use |
| Shell | The Android code around the core: screens, touch, files |

### Use cases

| ID | Use case | Requirements |
|---|---|---|
| UC1 | Open a book | R1, R3, R4, R16, R17, N6 |
| UC2 | Read | R2, R6, R8, R12 |
| UC3 | Go to a place | R5, R6, R9, R11 |
| UC6 | Mark the text | R14, R15 |
| UC4 | Change the look | R7 |
| UC5 | Enlarge a page | R10 |

**UC1, main scenario.** 1. The reader starts the app. 2. The app shows the library. 3. The reader
taps a book, or "Open a book" and chooses a file. 4. The app shows the page where the reader
stopped, or the first page. *Alternative 3a:* the reader opens a file from another app; the app
starts at step 4. *Alternative 4a:* the file is not a book the core can read; the app says why
and stays in the library.

**UC2, main scenario.** 1. The reader taps the right part of the page, or swipes to the left.
2. The app shows the next page. *Alternatives:* the left part or a swipe to the right shows the
page before; a tap in the middle shows the bars (title, contents, bookmark, look, slider); a tap
on a link goes where it leads, and "back" returns.

## 2. Logical architecture

```mermaid
flowchart TB
    subgraph shell["Shell (presentation)"]
        direction LR
        library["Library screen"]
        reading["Reading screen"]
    end
    subgraph control["Control"]
        direction LR
        desk["Book desk<br/>one open book, one worker"]
        shelf["Shelf<br/>books read, places, look"]
    end
    bridge["Bridge<br/>commands in, pictures and facts out"]
    subgraph core["Core (unchanged)"]
        direction LR
        session["Reading session"]
        formats["Formats"]
        words["Texts in ten languages"]
    end
    library --> shelf
    library --> desk
    reading --> desk
    desk --> bridge
    bridge --> session
    session --> formats
    bridge --> words
```

- The **shell** knows touch and screens. It knows nothing of formats or layout.
- The **book desk** owns the open book. It does all work on the book on one worker, in order,
  away from the screen's own thread.
- The **bridge** is the only door to the core. Commands go in; a picture of the page and plain
  facts (page 12 of 340, the contents) come out.
- The **core** is the desktop's, without change: dependencies still point inwards.

**Risks, and the order of work:** (1) the core on Android's processor types and the bridge;
(2) files that Android gives as links, not paths; (3) fonts without the desktop's font service.
These are done first.

## 3. Design decisions

| ID | Decision | Reason | Rejected |
|---|---|---|---|
| D1 | The core is reused as a native library (`libcogitata.so`), built from `android/core` | The fastest and smallest code we have; tested on real books (N1–N4) | Writing the formats again in Java: slower, more memory, all new bugs |
| D2 | The shell is plain Java on Android's own views. No Kotlin, AndroidX, Compose or Gradle | Nothing is added to the APK but our code (N1, N5); the build needs only the SDK tools | Kotlin with Jetpack: 1–3 MB more and a slower cold start |
| D3 | The bridge is hand-written JNI with a few calls; text crosses as UTF-8 bytes | No dependency; five JNI functions are enough | The `jni` crate: more code for the same five functions |
| D4 | The core paints straight into the screen's bitmap | No copy of a page of 10 MB (N3, N4) | Returning pixels as an array: one more copy for each page |
| D5 | One worker thread does all calls into the core | The session is not made for threads; the screen never waits (N3) | Calls on the screen's thread: the app would freeze on a large chapter |
| D6 | Text is set in the fonts of the device (`/system/fonts`), found by `android/core` | 0.7 MB less than carrying a typeface (N1) | The bundled Noto Serif of the desktop |
| D7 | The interface texts come from the core's `locale` crate | Ten checked languages without a second set of texts (R13, N1) | Android string resources: every text translated twice |
| D8 | A PDF or DjVu page is shown fitted to the screen by the session; enlarged, it is drawn again at the larger size and moved by the shell | Uses the session as it is; touch belongs to the shell (R10) | Moving the desktop's page view into the engine first: a larger change, planned separately |
| D9 | `android/core` is a workspace of its own, outside the main one, and may use `unsafe` in the bridge only | JNI cannot be written without it; the main workspace keeps `unsafe_code = "forbid"` | A member of the main workspace |
| D10 | A book is read through the descriptor Android gives; where that cannot be opened again, the file is copied to the app's cache | No copy of a large book in the usual case (N4) | Always copying |

Layout of the folder:

| Path | Holds |
|---|---|
| `android/core/` | The bridge and the Android composition root, in Rust |
| `android/app/java/` | The shell, in Java (`it.golovchenko.cogitata`) |
| `android/app/res/` | Icons and the few values Android wants as resources |
| `android/build.sh` | Builds the library and the APK |
| `android/emulator.sh`, `android/test.sh` | The phone and tablet emulators, and the tests on them |
| `android/build/` | Everything made or downloaded; not in git |

## 4. Test plan

| ID | For | Stimulus | Expected response |
|---|---|---|---|
| T1 | UC1, R1, N2 | Start the app with an EPUB, FB2, PDF and DjVu file | The first page is shown; the time to it is measured |
| T2 | UC1, N6 | Open a file that is not a book | A message; the library stays |
| T3 | UC2, R2, N3 | Tap right, tap left, swipe | Next page, page before; the time of a turn is measured |
| T4 | UC1, R3, R4 | Leave a book on page n, start the app again | The library lists it first; it opens on page n |
| T5 | UC3, R5, R6 | Open the contents and tap an entry; move the slider | The page of that entry; the place of the slider |
| T6 | UC4, R7 | Change theme, size, typeface, spacing, margins | The page is drawn anew in that look, and stays so after a restart |
| T7 | UC3, R9 | Bookmark a page; open the list; tap it | The mark is shown; the list leads back to the page |
| T8 | UC5, R10 | Enlarge a PDF page | The page is larger and sharp |
| T9 | R12 | T1 and T3 on the tablet, upright and on its side | Two pages side by side on the wide screen |
| T10 | R13 | Set the device to Russian | The interface is in Russian |
| T11 | N1, N4 | Build; read | APK size and memory are measured |
| T12 | UC6, R14, R15 | Hold a word, choose a colour, write a note; export | The highlight is on the page and in the list; the file has it |
| T13 | UC1, R16 | Open a locked PDF; give a wrong password, then the right one | It is asked for again, then the book opens |

## 5. Where each requirement is, and how it was tested

`core` is `android/core/src`; `shell` is `android/app/java/it/golovchenko/cogitata`.

| Requirement | Code | Test |
|---|---|---|
| R1, R16, N6 | `core/book.rs`, `core/reading.rs` (`Reading::open`, `Refusal`), `shell/Desk.java` (`find`) | `reading.rs` tests; `test.sh` T1, T2; by hand: T13, the system's file chooser |
| R2, R8, N3 | `core/reading.rs` (`act`, `tap`), `shell/PageView.java` | `reading.rs` tests; `test.sh` T3 |
| R3, R4, R17 | `shell/Shelf.java`, `shell/LibraryActivity.java`, `core/reading.rs` (`cover`) | `test.sh` T4; by hand: the pictures |
| R5, R6, R9, R11 | `core/reading.rs` (`list`, `slide`, `find`), `shell/Lists.java` | `reading.rs` tests; `test.sh` T5–T7; by hand: search |
| R7 | `core/view.rs`, `shell/LookSheet.java` | `view.rs` tests; by hand: T6 |
| R10 | `core/reading.rs` (`fitted`, `paint_page`), `shell/PageView.java` | by hand: T8 |
| R12 | `core/view.rs` (`pages`) | `view.rs` tests; `test.sh` on the tablet; by hand: T9 |
| R13 | `core/reading.rs` (`texts`), `shell/T.java` | `reading.rs` tests; `test.sh` T10 |
| R14, R15 | `core/reading.rs` (`act`, `notes_file`), `shell/ReaderActivity.java` (`tools`, `note`, `export`) | `reading.rs` tests; by hand: T12 |
| N5 | no dependency but the SDK's own classes; `android/build.sh` | the list of files in the APK |

"By hand" means: done on the emulator through `adb`, and the screen looked at.

## 6. What was measured

On the emulators (Android 14, x86_64, on the build machine), 25 December 2026.

| Requirement | Assumed limit | Measured |
|---|---|---|
| N1 size | 5 MB | 1.69 MB (arm64-v8a), 1.78 MB (x86_64) |
| N2 start | 1 s | Cold start to the screen 150–190 ms, then to the first page: 85–100 ms (EPUB, PDF), 210–220 ms (a large FB2, DjVu); on the tablet 130–360 ms |
| N3 page | 50 ms | Text 3 ms (phone), 6 ms (tablet); PDF and DjVu 20 ms (phone), 40–47 ms (tablet) |
| N4 memory | 100 MB | 43 MB (phone), 55 MB (tablet) with an EPUB; 74 MB with a large FB2 on the phone |

Built for size instead of speed (`opt-level = "s"`), the APK is 1.51 MB and a page takes about
twice as long. Speed was chosen. Catching a fault of the core instead of ending the app
(`panic = "unwind"`) costs 0.12 MB, and was chosen too.

Tests of the bridge and the composition root run on the build machine (`cargo test` in
`android/core`); the rest runs on the two emulators (`android/test.sh`).
