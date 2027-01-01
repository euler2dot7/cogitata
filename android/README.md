# cogitata for Android

The reader as an Android app: EPUB, FB2, PDF and DjVu, on phones and tablets, in ten languages,
on Android 4.3 and everything since.
It is the desktop's core (`crates/`) with a thin shell around it, and is made to be small and
fast: one APK of 1.8 MB, a page of text in 3 ms, a page of a PDF in 5 ms once it is drawn
ahead, no library but Android's own.

`architecture/android.md` is the model: requirements, design decisions with their reasons, the
test plan, and what was measured.

## What it does

- **Library:** the reader's books, the one read last first (or by name), each with its cover or
  a picture of its first page, how far it is read and when. "Open a book" uses the system's
  file chooser; "Add a folder" lists every book in a folder and in the folders inside it. The
  app asks for no permission (but on Android before 6.0, where it reads the storage itself:
  see "Old systems"). Other apps can hand a book over ("open with"). With many books,
  a line finds one by a word. The app starts with the book that was being read.
- **Reading:** a tap at the right or a stroke to the left turns the page; so do the volume keys
  once that is switched on in the settings (and not while something is playing: then they are
  the volume's).
  A tap in the middle shows the bars. The book opens where it was left. Under the page: the
  time, the battery, the page, and the pages left in the chapter. The screen stays lit while
  pages are turned. A finger along the left edge sets the brightness. Along the foot of the
  page a thin line says how far into the book the reader is, cut where its chapters begin, as
  in the window of the desktop.
- **Scrolling:** a book of text is read as one strip at first: it moves under the finger,
  goes on when thrown, and a tap at a side glides on by a screen. Chapter follows chapter. Its
  pages can be turned instead, by a switch. A page is still a page: its number, a bookmark and
  the place kept are the same either way (but where two pages lie side by side, on a tablet on
  its side, scrolled text is one column with pages of its own). The pages of a PDF or DjVu are
  scrolled at first too, by a choice of their own: they lie one under another, each as large as
  when it was turned, and a tap at a side glides to the next one; on a phone they are as wide
  as the screen. On a tablet on its side two pages lie side by side at first, and are turned:
  what the reader chooses there is kept for a tablet so held.
- **Notes of the book:** a tap on the number of a note shows the note over the foot of the page.
- **Bars:** at the top, the title and the part. At the bottom, in reach of a thumb: a slider
  through the book and the page number (tap it to go to a page); contents, bookmarks and
  highlights; search; bookmark; the look.
- **Search:** the bar that is searched with goes to the next place or the one before. Its last
  button opens a list of all the places found, each with the text around it and its page; it
  fills while the book is looked through. A touch on a row goes there, and the search goes on
  from that place.
- **Look:** a short sheet over the foot of the page has what is changed often, and the page
  shows each change as it is made: the theme as five small pages (as the system, light, sepia,
  dark, black), the brightness with "Auto" for the system's own, and for text three sliders
  (size, line spacing, margins), the typeface and scrolling; for a PDF or DjVu how a page is
  fitted, and scrolling. "All settings" on it leads to a screen of rows, as the system's
  settings are, with these last choices too and the rest: typeface (serif, sans, or font files of the reader's own), how lines end
  (straight where words can be broken, always straight, or uneven), hyphenation, scrolling,
  one column of text or two (two also on a tablet held upright, where they fit; choosing
  either ends scrolling); for a PDF or DjVu how a page is fitted, whether its margins are cut,
  scrolling, and a PDF as text; which side of the screen turns the page (for the right hand,
  for one thumb, for the left hand), what is at the top of the screen beside the camera (Android's
  bar, the time and the page number, nothing, or the page itself), the volume keys, how fast what
  is thrown goes on (slowly, as at first, or as fast as the finger went), and whether the screen turns with the
  device. "Reset to defaults" puts everything back. Two fingers on a page of text change its
  size.
- **Marks:** hold a word, then draw the selection out by its two handles. Highlight in four
  colours, write a note, copy, search for the words, share them, or hand them to another app
  (a dictionary, a translator). Tap a highlight to change or remove it. All marks can be
  written to a file. The same on the pages of a PDF or DjVu that carry their text; a link on
  a page of a PDF is followed by a tap, and "back" leads back.
- **PDF and DjVu:** a page fills the screen, or its width (then a tap moves down the page
  before it turns it); the empty margins can be cut, on all pages alike. Two fingers or a
  double tap make the pages larger, two fingers smaller too (down to half a whole page): they
  then lie on a strip that moves under the finger and goes on when thrown, and "back" fits
  them again. The page that comes next is drawn ahead, by
  a thread of its own, so turning to it takes no time and moving the pages never waits for one. Words looked for are marked on the page. A PDF can be read as
  text, set like any other book. A tablet on its side shows two pages. A locked PDF asks for
  its password.

Not yet: remembering a password. A book in a folder that Android does not let be read in its
place is copied to the app's cache while it is read (one book at a time).

Known limits there, found by review and not yet dealt with:

- Android 6.0 to 7.1: a book handed over by a file manager as a plain path (`file://`) cannot
  be read, since the app holds no permission for the storage there; "Open a book" works.
- Android 4.4: the system's bar at the foot is never hidden (the app is not told its height
  before 5.0).
- Android 4.3 and 4.4: the app's own chooser lists a folder on the screen's thread, and is
  closed when the device is turned; only one file of a reader's own font is kept.
- None of this was run on Android 4.4 to 7: only 4.3 and 13/14 were.

## Build

Needs the Android SDK (platform 36, build-tools 36, NDK 28) and a JDK. Gradle is not used. For
devices of 32 bits, which are built for Android 4.3, it also needs NDK r23 (the NDK of today
begins at Android 5.0); without it (`NDK_OLD`) those two builds are left out.

```
android/build.sh            # everything: android/build/out/cogitata-<abi>.apk
android/build.sh java       # after changing only Java
ABIS=x86_64 android/build.sh
```

There is one APK for each kind of processor: `arm64-v8a` and `x86_64` (Android 5.0 and later),
`armeabi-v7a` and `x86` (Android 4.3 and later).

The first run downloads a Rust toolchain with the Android targets into `android/build/rust`;
nothing is installed outside the project. Its version is the one in `android/rust-version`: the
app is built and tested with that one. The APK is signed with a debug key made on the spot. The
licence (GPL-3.0-or-later), the notices of the crates that are built in (`android/THIRD-PARTY.md`)
and those of the hyphenation patterns are in the APK's `assets`.

## Release

The version is the one of the root `Cargo.toml`. Android wants it as a number too: major x 10000
+ minor x 100 + patch, and after it one digit for the kind of processor, higher for the kind a
device would rather run: `armeabi-v7a` 1, `arm64-v8a` 2, `x86` 3, `x86_64` 4. Version 0.1.0 is
1001 to 1004. A release is the commit that has the tag `v` and the version (`v0.1.0`): the build
refuses to go on where the tag says another version than the files.

```
SIGN=none android/build.sh                     # android/build/out/cogitata-<abi>-unsigned.apk
android/build.sh bundle                        # also cogitata-<version>.aab, for Google Play
TOOLCHAIN=system SIGN=none ABIS=arm64-v8a android/build.sh
packaging/third-party.py                       # after a crate was added, removed or updated
```

- `SIGN=release` signs the APKs with the key of the releases: `KEYSTORE` is its file,
  `KEYSTORE_PASS` its password, `KEY_ALIAS` the name of the key in it (`cogitata`, if not given).
  The key is in no repository. Every release has to be signed with the same key, or a device
  will not take the new version over the old one.
- On GitHub a tag `v<version>` makes the release (`.github/workflows/release.yml`): the AppImage
  for Linux and the four APKs, signed, are built there and put on the release's page, with their
  checksums and with what is new (the changelog of `fastlane/metadata/android`). The key comes
  from two secrets of the repository, `RELEASE_KEYSTORE` (the file, in base64) and
  `RELEASE_KEYSTORE_PASSWORD`. Every push is built and tested there too (`ci.yml`).
- `android/build.sh bundle` makes, beside the APKs, one bundle with every kind of processor in
  it, which is what Google Play takes. Its number is the version's with a 0 after it (1020 for
  0.1.2). With `SIGN=release` it is signed with the key given, which for Google Play is the
  upload key of the developer's account (Google signs what devices get with a key it keeps).
  The tool that makes a bundle, Google's bundletool, is fetched once into `android/build/tools`
  and checked against the file that was tried.
- The app is built for Android 16 (`target_sdk` in `build.sh`), as Google Play asks of new
  apps, and runs from Android 4.3 on. Two things Android 16 does otherwise are switched off in
  the manifest for now: "back" is told to the app as before (`enableOnBackInvokedCallback`),
  and "Lock rotation" is still heard on tablets. A window lies under the system's bars from
  Android 15 on whatever it asks: the library keeps clear of them itself (`Edges.clear`).
- The libraries name their sources by paths from the project and from `~`, not by where they
  were on the machine that built them.
- `SIGN=none` leaves the APKs unsigned, for whoever signs the release (your own key, kept outside
  this repository, or F-Droid's). Built twice from the same files on one machine, an unsigned APK
  is the same, byte for byte; across machines this was not tried.
- `TOOLCHAIN=system` builds with the `cargo` and `rustc` on `PATH`, which need the Android
  targets, instead of downloading a toolchain. A build server that installs Rust itself (F-Droid's)
  uses this; it is warned if the version is not the one of `android/rust-version`.
- What a store shows is in `fastlane/metadata/android/` at the root: the title, the short and the
  full description, the icon, screenshots, and what is new in each version
  (`changelogs/<number of the version>.txt`, one for each kind of processor). F-Droid reads it
  from there.
- `THIRD-PARTY.md` (Linux) and `android/THIRD-PARTY.md` (Android) are written by
  `packaging/third-party.py` from what cargo says is built in; `--check` says whether they are
  up to date, and a test fails when they name a version that is no longer built in.

Not done yet for F-Droid: the repository is not public, the recipe for F-Droid's own repository
is not written, and whether its build server has the old NDK that the two builds of 32 bits need
is not known.

## Test

```
cd android/core && cargo test          # the core's rules, and the guard of the layers, on this machine
android/test-java.sh                   # the shell's rules that need no device, in plain Java
android/emulator.sh start phone        # also: tablet; stop, shot, rotate, status (WINDOW=1: with a window)
android/test.sh phone  FOLDER          # FOLDER: one .epub, .fb2, .pdf and .djvu at least
android/test.sh tablet FOLDER
android/lint-old.sh                    # what of the app's code Android 4.3 lacks (needs the platform android-18)
android/emulator.sh start old          # an emulator of Android 4.3 (image "system-images;android-18;default;x86")
android/test-old.sh FOLDER             # the tests on it
```

**Old systems.** The app is one for Android 4.3 and for today's. What newer systems have is
asked for through `Newer`, which looks at the system's number first; a class that names what
an old system lacks (`Edges`, `Handles`, `Ripples`, `TreeFolders`) is never loaded there. A
new call into Android goes the same way, and `lint-old.sh` says so if it does not. The signs
are drawn by `Icon` from their vector drawings on every system. Where the system has no
chooser of files (before 4.4) or of folders (before 5.0) the app shows the storage itself
(`PathChooser`), and only there asks for leave to read it.

- `cargo test` opens a small book and a book of sheets and does with them all the app can ask
  for; it checks that `Wire.java` is what the core would write; and `tests/layers.rs` reads the
  sources of both languages and fails when a part reaches where it may not.
- `test-java.sh` compiles the classes of the shell that use nothing of Android without Android,
  and runs the checks in `app/test`: the shelf and its folders, the order of the list of books,
  the look, the record of the state, what a tap means. No test library is used.
- `test.sh` installs the APK, opens each format, turns pages, checks the place after a restart,
  the contents, a bookmark, a note of the book, the tools of a selection, the brightness, the
  look, a PDF made larger, searched and read as text, the list of places found, a folder of
  books and the language, and measures time, size and memory. The two emulators (Android 14) are made by `emulator.sh` in
  `android/build/avd`.

## How it is made

| Folder | What | Language |
|---|---|---|
| `core/` | The composition root for Android (formats, the device's fonts) and the bridge to Java | Rust |
| `app/java/` | The shell: screens, touch, files | Java, Android's own classes only |
| `app/test/` | Tests of the shell's rules that need no device | Java, no library |
| `app/res/` | Icons as vectors; colours and themes | XML |

The core (`core/src`):

- **`reading.rs`** is one open book: all that can be done with it, by the numbers the app sends.
  **`telling.rs`** is what it tells: where the reader is, its lists and texts. **`pages.rs`**
  puts the engine's page view (`cogitata_engine::PageView`, the window's own) into the part of
  the screen that pages of a PDF or DjVu have. **`drawer.rs`** is the thread that draws those
  pages beside the reading, with the book open a second time: the two share nothing of it.
  **`cover.rs`** and **`words.rs`** need no open book.
- **`wire.rs`** has every number the two languages share, once. `Wire.java` is written from
  it (`COGITATA_WRITE_WIRE=1 cargo test wire`), never by hand.
- **`book.rs`** is the one place that names a format; **`fonts.rs`** finds the device's fonts
  and the reader's own. **`bridge.rs`** only passes bytes and numbers between Java and the
  rest; it is the one place with `unsafe`.

The shell (`app/java/it/golovchenko/cogitata`):

- **`Parts`** is the one place that makes the concrete parts. The screens get them as what they
  are for: **`OpenBook`** (the open book; `Desk` is it, with one worker thread for all work on
  the book), **`Portraits`** (small pictures of books), **`Library`** (the books kept; `Shelf`
  is it, on a `Store` of short texts and the `Folders` the reader granted).
- **`LibraryActivity`** and **`ReaderActivity`** are the two screens. The reading screen is
  divided by task - `Bars`, `SearchBar`, `Tools`, `NoteSheet`, `Sheets`, `OwnFonts`,
  `NotesFile`, `Ambient`, `Dialogs`, `Notice` - and each part knows the screen only as `Stage`.
- **`PageView`** is the page and the hand on it; `Lists`, `Places`, `LookSheet` and `Settings` are the
  panel of the contents and marks, the list of places found, the sheet of the look and the
  screen of all settings. They show what they are told, and say what the hand did.
- What decides and needs no Android class is by itself and tested without a device:
  `Catalogue` (the order of the books), `Zones` (what a tap means), `Strip` (which pictures of
  scrolled text are kept while it moves, and where each is shown), `ToolsPlace`,
  `StatusLine`, `State`, and the rules of `Shelf`.
- The texts are the desktop's (`crates/locale`); `T` has them by the numbers of `Wire`.
- Text is set in the device's fonts (`core/src/fonts.rs`): Noto Serif, and a sans serif.
