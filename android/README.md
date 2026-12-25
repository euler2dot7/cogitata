# cogitata for Android

The reader as an Android app: EPUB, FB2, PDF and DjVu, on phones and tablets, in ten languages.
It is the desktop's core (`crates/`) with a thin shell around it, and is made to be small and
fast: one APK of 1.8 MB, a page of text in 3 ms, no library but Android's own.

`architecture/android.md` is the model: requirements, design decisions with their reasons, the
test plan, and what was measured.

## What it does

- **Library:** the reader's books, the one read last first (or by name), each with its cover or
  a picture of its first page, how far it is read and when. "Open a book" uses the system's
  file chooser; "Add a folder" lists every book in a folder and in the folders inside it. The
  app asks for no permission. Other apps can hand a book over ("open with"). With many books,
  a line finds one by a word. The app starts with the book that was being read.
- **Reading:** a tap at the right or a stroke to the left turns the page; so do the volume keys.
  A tap in the middle shows the bars. The book opens where it was left. Under the page: the
  time, the battery, the page, and the pages left in the chapter. The screen stays lit while
  pages are turned. A finger along the left edge sets the brightness.
- **Notes of the book:** a tap on the number of a note shows the note over the foot of the page.
- **Bars:** at the top, the title and the part. At the bottom, in reach of a thumb: a slider
  through the book and the page number (tap it to go to a page); contents, bookmarks and
  highlights; search; bookmark; the look.
- **Look:** theme (as the system, light, sepia, dark, black), brightness, text size, typeface
  (serif, sans, or font files of the reader's own), line spacing, margins, justified or ragged
  text, hyphenation, which side of the screen turns the page (for the right hand, for one
  thumb, for the left hand), and whether the screen turns with the device. Two fingers on a
  page of text change its size.
- **Marks:** hold a word, then draw the selection out by its two handles. Highlight in four
  colours, write a note, copy, search for the words, share them, or hand them to another app
  (a dictionary, a translator). Tap a highlight to change or remove it. All marks can be
  written to a file.
- **PDF and DjVu:** a page fills the screen, or its width (then a tap moves down the page
  before it turns it); the empty margins can be cut; two fingers or a double tap make the page
  larger. A PDF can be read as text, set like any other book. A tablet on its side shows two
  pages. A locked PDF asks for its password.

Not yet: highlights, selection and links on PDF and DjVu pages; a list of all places a search
found; remembering a password. A book in a folder that Android does not let be read in its
place is copied to the app's cache while it is read (one book at a time).

## Build

Needs the Android SDK (platform 34, build-tools 36, NDK 28) and a JDK. Gradle is not used.

```
android/build.sh            # everything: android/build/out/cogitata-<abi>.apk
android/build.sh java       # after changing only Java
ABIS=x86_64 android/build.sh
```

The first run downloads a Rust toolchain with the Android targets into `android/build/rust`;
nothing is installed outside the project. The APK is signed with a debug key made on the spot:
for a release, sign `android/build/out/*.apk` with your own. The licence (GPL-3.0-or-later) and the
notices of the hyphenation patterns are in the APK's `assets`.

## Test

```
cd android/core && cargo test          # the bridge's rules, on this machine
android/emulator.sh start phone        # also: tablet; stop, shot, rotate, status (WINDOW=1: with a window)
android/test.sh phone  FOLDER          # FOLDER: one .epub, .fb2, .pdf and .djvu at least
android/test.sh tablet FOLDER
```

`test.sh` installs the APK, opens each format, turns pages, checks the place after a restart,
the contents, a bookmark, a note of the book, the tools of a selection, the brightness, the
look, a PDF as text, a folder of books and the language, and measures time, size and memory. The two emulators
(Android 14) are made by `emulator.sh` in `android/build/avd`.

## How it is made

| Folder | What | Language |
|---|---|---|
| `core/` | The composition root for Android (formats, the device's fonts) and the bridge to Java | Rust |
| `app/java/` | The shell: screens, touch, files | Java, Android's own classes only |
| `app/res/` | Icons as vectors; colours and themes | XML |

- **`core/src/reading.rs`** is one open book: all that can be done with it, as plain
  functions. It is tested on the build machine. **`bridge.rs`** only passes bytes and
  numbers between Java and it; it is the one place with `unsafe`.
- **`Desk.java`** owns the open book and does all work on it on one worker thread; the
  screen's thread only asks and is told. **`Shelf.java`** keeps the books, places and look.
- **`ReaderActivity`** and **`LibraryActivity`** are the two screens; `PageView` is the page
  and the hand on it; `Lists` and `LookSheet` are the panel and the sheet.
- The texts are the desktop's (`crates/locale`): `T.java` has their numbers.
- Text is set in the device's fonts (`core/src/fonts.rs`): Noto Serif, and a sans serif.
