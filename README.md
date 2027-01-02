<p align="center">
  <img src="packaging/icons/128.png" width="96" height="96" alt="">
</p>

<h1 align="center">cogitata</h1>

<p align="center">A small, fast reader for EPUB, FB2, PDF and DjVu books, for Linux and Android.</p>

<p align="center">
  <a href="https://github.com/euler2dot7/cogitata/actions/workflows/ci.yml"><img src="https://github.com/euler2dot7/cogitata/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/euler2dot7/cogitata/releases/latest"><img src="https://img.shields.io/github/v/release/euler2dot7/cogitata?label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-blue" alt="Licence: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/Linux-x86__64-informational" alt="Linux, x86_64">
  <img src="https://img.shields.io/badge/Android-4.3%2B-informational" alt="Android 4.3 and later">
</p>

<p align="center">
  <a href="https://play.google.com/store/apps/details?id=it.golovchenko.cogitata"><img src="https://play.google.com/intl/en_us/badges/static/images/badges/en_badge_web_generic.png" height="80" alt="Get it on Google Play"></a>
</p>

cogitata reads EPUB and FB2 books as text set for your screen, and PDF and DjVu books as their
pages. The four formats are read, laid out and drawn by its own code, written in Rust and shared
by the Linux program and the Android app. It has no network access, no ads and no tracking.

| | Linux | Android |
|---|---|---|
| Size | one program of 7 MB | an app of 2 MB |
| A book is open in | about 20 ms | a fraction of a second |
| Runs | in a window or in a terminal, x86_64 | on phones and tablets, Android 4.3 and later |

## Pictures

In a window:

<p align="center"><img src="docs/pictures/desktop.png" width="820" alt="Two pages of a book side by side in a window, with a highlighted passage"></p>

In a terminal:

<p align="center"><img src="docs/pictures/terminal.png" width="620" alt="The same book in two columns in a terminal"></p>

On a phone:

<p align="center">
  <img src="fastlane/metadata/android/en-US/images/phoneScreenshots/1.png" width="230" alt="A page of a book">
  <img src="fastlane/metadata/android/en-US/images/phoneScreenshots/2.png" width="230" alt="The sheet that changes the look of the page">
  <img src="fastlane/metadata/android/en-US/images/phoneScreenshots/4.png" width="230" alt="The list of all the places a search found">
</p>

## Download

The files of each version are on the [releases page](https://github.com/euler2dot7/cogitata/releases/latest).

| File | For |
|---|---|
| `cogitata-<version>-x86_64.AppImage` | Linux. Make it executable and run it: `./cogitata-*.AppImage book.epub` |
| `cogitata-arm64-v8a.apk` | Android phones and tablets of today |
| `cogitata-armeabi-v7a.apk` | old Android devices of 32 bits (Android 4.3 and later) |
| `cogitata-x86_64.apk`, `cogitata-x86.apk` | Android on Intel processors, and emulators |

## What it does

- **Text books (EPUB, FB2):** pages or continuous scrolling; light, sepia and dark themes; text
  size, typeface, line spacing and margins; one or two columns; hyphenation in twelve languages;
  footnotes shown in place; tables.
- **Page books (PDF, DjVu):** fit to the page or its width, margins cut, zoom, pages turned or on
  a strip; scanned books; PDFs locked with a password; a PDF read as text.
- **Finding:** contents, bookmarks, search with a list of every place found, links with "back".
- **Marking:** selection, copying, highlights in four colours with notes, export to a file.
- **Library:** the books read, with covers on Android; each opens where it was left.
- **Languages of the interface:** English, Italian, Russian, German, French, Spanish, Portuguese
  (Brazil), Indonesian, Turkish, Chinese (simplified).

## Build from source

```
cargo build --release              # the Linux program: target/release/cogitata
packaging/build-appimage.sh        # an AppImage (needs docker)
android/build.sh                   # the Android packages (needs the Android SDK and NDK)
cargo test --workspace             # the tests
```

## Documents

- [docs/manual.md](docs/manual.md): the Linux program in full - keys, options, how it is made.
- [android/README.md](android/README.md): the Android app - what it does, how to build, test and release it.
- [architecture/android.md](architecture/android.md): the model of the Android app - requirements, decisions, tests, measurements.
- [PERFORMANCE.md](PERFORMANCE.md) and [TODO.md](TODO.md): what was measured, and what is not done yet.

## Licence

cogitata is free software under the GNU General Public License, version 3 or any later version;
see [LICENSE](LICENSE). What of other people's work is built in, and under which licences, is in
[THIRD-PARTY.md](THIRD-PARTY.md) and [android/THIRD-PARTY.md](android/THIRD-PARTY.md). The icon
was drawn by euler2dot7 and is under the same licence as the program.
