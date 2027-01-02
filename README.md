<p align="center">
  <img src="packaging/icons/128.png" width="96" height="96" alt="">
</p>

<h1 align="center">cogitata</h1>

<p align="center"><strong>Nothing between you and the book.</strong></p>

<p align="center">
  A lightweight ebook reader for Linux and Android.<br>
  EPUB · FB2 · PDF · DjVu
</p>

<p align="center">
  No ads. No accounts. No tracking. No network access.
</p>

<p align="center">
  <a href="https://play.google.com/store/apps/details?id=it.golovchenko.cogitata"><img src="https://play.google.com/intl/en_us/badges/static/images/badges/en_badge_web_generic.png" height="80" alt="Get it on Google Play"></a><br>
  <strong><a href="https://github.com/euler2dot7/cogitata/releases/latest">Download for Linux</a></strong> ·
  <strong><a href="https://github.com/euler2dot7/cogitata/releases/latest/download/cogitata-arm64-v8a.apk">Download Android APK (ARM64)</a></strong> ·
  <a href="#download">Other devices</a>
</p>

<p align="center">
  <img src="docs/pictures/desktop.png" width="72%" alt="Two pages side by side on Linux, with a highlighted passage">
  <img src="fastlane/metadata/android/en-US/images/phoneScreenshots/1.png" width="21%" alt="A book open on an Android phone">
</p>

## Why cogitata?

- **Keep your reading private.** Your library, reading history and notes stay on your device.
- **Make room for books.** The Android app is about 2 MB and the Linux program about 7 MB.
- **Keep using your old tablet.** cogitata runs on phones and tablets as far back as Android 4.3.
- **Start reading quickly.** See how long it took to display the first page of each
  [test book on Linux](PERFORMANCE.md#31-cogitata-before-and-after-the-work).
- **Read in your terminal, too.** Open EPUB and FB2 books with `cogitata --tui book.epub` on Linux.
  Your place, bookmarks and notes carry over to the desktop window.

<details>
<summary>See the terminal, Android reading settings and search results</summary>

<p align="center"><img src="docs/pictures/terminal.png" width="620" alt="A book in two columns in a Linux terminal"></p>

<p align="center">
  <img src="fastlane/metadata/android/en-US/images/phoneScreenshots/2.png" width="230" alt="Adjusting the appearance of a page on Android">
  <img src="fastlane/metadata/android/en-US/images/phoneScreenshots/4.png" width="230" alt="Search results with page numbers on Android">
</p>

</details>

## Features

- **EPUB and FB2:** Scroll continuously or turn pages. Choose fonts, spacing, margins and themes.
  Read in one or two columns, open footnotes in place and use hyphenation in twelve languages.
- **PDF and DjVu:** Zoom, trim margins or fit pages to the screen. Open scanned books and
  password-protected PDFs, or read a PDF as flowing text.
- **Find your place:** Jump to a chapter, follow links, search the whole book or pick up where you left off.
- **Take notes:** Highlight passages in four colours, add notes and export them to a file.
- **Read in your language:** The interface is available in English, Italian, Russian, German, French,
  Spanish, Brazilian Portuguese, Indonesian, Turkish and Simplified Chinese.

## Why another ebook reader?

Opening a book should be as simple as picking it up. You shouldn't need an account, an internet
connection or a new device to read a file you already own.

That's why cogitata uses one open-source Rust engine across Linux and Android. It reads and draws
all four formats itself, from a novel on a phone to a scanned book on a desktop.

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

## Support cogitata

If you enjoy reading with cogitata, star the project on GitHub or share it with a fellow reader.
You can also [report a bug or suggest a feature](https://github.com/euler2dot7/cogitata/issues)
or help [translate the interface](crates/locale/texts).

## Licence

cogitata is free software under [GPL-3.0-or-later](LICENSE). The icon by euler2dot7 uses the same
licence. See the third-party notices for [Linux](THIRD-PARTY.md) and [Android](android/THIRD-PARTY.md).
