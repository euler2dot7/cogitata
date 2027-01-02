<p align="center">
  <img src="packaging/icons/128.png" width="96" height="96" alt="">
</p>

<h1 align="center">cogitata</h1>

<p align="center"><strong>Nothing between you and the book.</strong></p>

<p align="center">
  One Rust reading engine for the Linux desktop, the terminal and Android.<br>
  EPUB · FB2 · PDF · DjVu
</p>

<p align="center">
  <a href="https://github.com/euler2dot7/cogitata/actions/workflows/ci.yml"><img src="https://github.com/euler2dot7/cogitata/actions/workflows/ci.yml/badge.svg" height="18" alt="CI"></a>
  <a href="https://github.com/euler2dot7/cogitata/releases/latest"><img src="https://img.shields.io/github/v/release/euler2dot7/cogitata" height="18" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-blue" height="18" alt="GPL-3.0-or-later"></a>
  <a href="https://play.google.com/store/apps/details?id=it.golovchenko.cogitata"><img src="https://img.shields.io/badge/Google_Play-Get_it-414141?logo=googleplay&amp;logoColor=white" height="18" alt="Get it on Google Play"></a>
</p>

<p align="center">
  <strong><a href="https://github.com/euler2dot7/cogitata/releases/latest">Download for Linux</a></strong> ·
  <strong><a href="https://github.com/euler2dot7/cogitata/releases/latest/download/cogitata-arm64-v8a.apk">Download Android APK (ARM64)</a></strong> ·
  <a href="#download">Other devices</a>
</p>

<p align="center">
  <img src="docs/pictures/desktop.png" width="72%" alt="Two pages side by side on Linux, with a highlighted passage">
  <img src="fastlane/metadata/android/en-US/images/phoneScreenshots/1.png" width="21%" alt="A book open on an Android phone">
</p>

## Why I built it

I spend a lot of time reading books on Linux, but I struggled to find a reader that combined good performance with an intuitive, minimal interface.

Cogitata is built around four priorities: low resource consumption, fast rendering, stability, and a distraction-free reading experience with configurable keybindings.

The Linux executable is about 7 MB, including both the window and the terminal. The Android
APK is about 2 MB and runs on Android 4.3 and later. Neither version needs an account or
network access. There are no ads or trackers.

## Reading in a terminal

<p align="center"><img src="docs/pictures/terminal.png" width="620" alt="A book in two columns in a Linux terminal"></p>

```sh
cogitata --tui book.epub
```

Open the same book in a Linux window and you'll find your place, bookmarks and notes there.
The [engine](crates/engine) saves a position in the text rather than a page number, so changing
the font or resizing the window doesn't lose your place. The terminal supports EPUB and FB2 only.

## Under the hood

The Linux and Android apps choose the book format and pass it to the shared Rust engine.
This package diagram shows the main dependencies. Each arrow points to a package the one above it uses.

```mermaid
flowchart TB
    L["Linux<br/>crates/app"] -.-> T["Terminal<br/>tui"]
    T -.-> E["Reading session<br/>engine"]
    L -.-> E
    A["Android UI<br/>android/app"] -.-> B["JNI bridge<br/>android/core"]
    B -.-> E
    L -.-> F["Book formats<br/>epub · fb2 · pdf · djvu"]
    B -.-> F
    E -.-> R["Page layout and drawing<br/>layout · render"]
    E -.-> M["BookSource and reading positions<br/>model"]
    R -.-> M
    F -.-> M
    class L,T,A pres
    class B plat
    class E ctrl
    class R,F dom
    class M iface
    classDef pres fill:#e2e2e2,stroke:#555,color:#111
    classDef plat fill:#fbdcb8,stroke:#a3631a,color:#111
    classDef ctrl fill:#fff3a8,stroke:#8a7a00,color:#111
    classDef dom fill:#cfe8fa,stroke:#2b6a99,color:#111
    classDef iface fill:#b9efb4,stroke:#2d7a27,color:#111
```

The engine knows the [BookSource interface](crates/model), not the individual formats.
That keeps format-specific code, including cogitata's own [PDF](crates/pdf) and [DjVu](crates/djvu)
renderers, out of the reading session. [Layer tests](crates/app/tests/layers.rs) enforce that boundary.

For EPUB and FB2, the same [layout code](crates/layout) breaks lines and lays out pages on a phone
and in a terminal. What changes is how it measures a word: pixels on screen, character cells in the terminal.

## cogitata vs MuPDF

MuPDF was the fastest reader I found, so I used it as a performance reference. Including its libraries, MuPDF takes up around 50 MB on my system, while cogitata is a 7 MB executable containing both the GUI and TUI.

I benchmarked six books across different formats. The main findings:

EPUB and FB2: cogitata used 72–77% less memory at startup.
Scanned PDFs: cogitata opened its window sooner, while MuPDF displayed the first page faster. During 30 page turns, cogitata used approximately 40% less CPU time and 13–16 MB less memory by the end.
Text PDFs: MuPDF performed better in rendering speed, CPU usage, and memory consumption.
DjVu: cogitata opened the sample successfully; MuPDF could not.

These results are based on six files, not a comprehensive ranking. The full benchmark, methodology, limitations, and reproducible comparison script are available in the repository.

See the [full results and method](PERFORMANCE.md#35-cogitata-014-and-mupdf-1287-2027-01-02)
for window times and startup CPU. To compare your own books, install the tools listed at the
top of [compare.sh](bench/compare.sh) and run from the repository root:

```sh
bench/compare.sh a.pdf b.epub
```

The script builds cogitata in release mode. With no arguments it reads `bench/samples/`
(books not included). Set `RUNS=5` for five measured launches. The six-book run took about seven minutes.

## Features

- **EPUB and FB2:** Scroll continuously or turn pages. Choose fonts, spacing, margins and themes.
  Read in one or two columns, open footnotes in place and use hyphenation in twelve languages.
- **PDF and DjVu:** Zoom, trim margins or fit pages to the screen. Open scanned books and
  password-protected PDFs, or read a PDF as flowing text.
- **Find your place:** Jump to a chapter, follow links, search the whole book or pick up where you left off.
- **Take notes:** Highlight passages in four colours, add notes and export them to a file.
- **Read in your language:** The interface is available in English, Italian, Russian, German, French,
  Spanish, Brazilian Portuguese, Indonesian, Turkish and Simplified Chinese.

## Download

Get cogitata on [Google Play](https://play.google.com/store/apps/details?id=it.golovchenko.cogitata)
or choose a file from the [latest release](https://github.com/euler2dot7/cogitata/releases/latest).

| File | For |
|---|---|
| `cogitata-<version>-x86_64.AppImage` | Linux on x86_64 |
| `cogitata-arm64-v8a.apk` | Most Android phones and tablets (64-bit ARM, Android 5.0+) |
| `cogitata-armeabi-v7a.apk` | Older Android devices (32-bit ARM, Android 4.3+) |
| `cogitata-x86_64.apk`, `cogitata-x86.apk` | Intel devices and Android emulators |

On Linux, run these commands in the folder where you downloaded the AppImage:

```sh
chmod +x cogitata-*.AppImage
./cogitata-*.AppImage book.epub
```

## Build from source

```sh
cargo build --release              # the Linux program: target/release/cogitata
packaging/build-appimage.sh        # an AppImage (needs docker)
android/build.sh                   # the Android packages (needs the Android SDK and NDK)
cargo test --workspace             # the tests
```

## Documentation

- [Linux manual](docs/manual.md) · [Android guide](android/README.md)
- [Android architecture and tests](architecture/android.md) · [Linux benchmarks](PERFORMANCE.md) · [Roadmap](TODO.md)

## Contributing

If a book renders incorrectly, [open an issue](https://github.com/euler2dot7/cogitata/issues)
with the format, platform and steps to reproduce it. A link to a public sample helps.
You can also [help translate the interface](crates/locale/texts).

## Licence

cogitata is free software under [GPL-3.0-or-later](LICENSE). The icon by euler2dot7 uses the same
licence. See the third-party notices for [Linux](THIRD-PARTY.md) and [Android](android/THIRD-PARTY.md).
