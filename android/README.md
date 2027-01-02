<p align="center">
  <img src="../packaging/icons/128.png" width="96" height="96" alt="">
</p>

<h1 align="center">cogitata for Android</h1>

<p align="center"><strong>Nothing between you and the book.</strong></p>

<p align="center">
  A lightweight reader for EPUB, FB2, PDF and DjVu on phones and tablets.<br>
  About 2 MB · Android 4.3+ · 10 languages
</p>

<p align="center">No ads. No accounts. No tracking. No network access.</p>

<p align="center">
  <a href="https://play.google.com/store/apps/details?id=it.golovchenko.cogitata"><img src="https://play.google.com/intl/en_us/badges/static/images/badges/en_badge_web_generic.png" height="80" alt="Get it on Google Play"></a><br>
  <strong><a href="https://github.com/euler2dot7/cogitata/releases/latest/download/cogitata-arm64-v8a.apk">Download APK (ARM64)</a></strong> ·
  <a href="#choose-an-apk">Other devices</a> ·
  <a href="../README.md">Linux version</a>
</p>

<p align="center">
  <img src="../fastlane/metadata/android/en-US/images/phoneScreenshots/1.png" width="30%" alt="A book open on an Android phone">
  <img src="../fastlane/metadata/android/en-US/images/phoneScreenshots/2.png" width="30%" alt="Adjusting the appearance of the page while reading">
  <img src="../fastlane/metadata/android/en-US/images/phoneScreenshots/4.png" width="30%" alt="Search results with matching passages and page numbers">
</p>

## Start reading

Choose **Open a book** to pick a file, or **Add a folder** to include books from that folder
and its subfolders. The next time you open cogitata, you'll be back where you left off.

| Gesture | What it does |
|---|---|
| Tap the middle of the page | Show the controls for contents, search, bookmarks and appearance |
| Tap the right or left side | Move forward or back |
| Slide a finger along the left edge | Adjust brightness |
| Pinch or spread two fingers | Resize text or zoom a PDF or DjVu page |
| Press and hold a word | Select text to highlight, annotate, copy or share |

## Make the page yours

- **On a phone**, scroll continuously or turn pages with a tap. You can also use the volume keys
  to turn pages. While audio is playing, they control the volume instead.
- **On a tablet**, turn the screen sideways to see two pages side by side by default.
  Prefer scrolling? cogitata remembers that choice separately for landscape reading.
- **For EPUB and FB2**, choose a theme, use your own fonts and adjust spacing, margins and columns.
  Tap a footnote to read it without leaving the page.
- **For PDF and DjVu**, fit the page to the screen or its width, trim empty margins and zoom in
  on details. You can also read a PDF as flowing text.
- **For study**, search across the book, jump to a result and export bookmarks, highlights and
  notes to a file. Selecting text in PDF and DjVu requires a text layer.

## Choose an APK

Google Play picks the right version for you. To install manually, choose an APK from the
[latest release](https://github.com/euler2dot7/cogitata/releases/latest).

| Device | APK | Android |
|---|---|---|
| Most phones and tablets | `cogitata-arm64-v8a.apk` | 5.0+ |
| Older 32-bit ARM devices | `cogitata-armeabi-v7a.apk` | 4.3+ |
| 64-bit Intel devices and emulators | `cogitata-x86_64.apk` | 5.0+ |
| 32-bit Intel devices and emulators | `cogitata-x86.apk` | 4.3+ |

<details>
<summary>Known limitations and older Android versions</summary>

- cogitata opens password-protected PDFs but doesn't save passwords.
- **Android 6.0–7.1:** If a file manager passes a `file://` path, use **Open a book** instead.
- **Android 4.4:** The system navigation bar stays visible.
- **Android 4.3–4.4:** Rotating the device closes the built-in file picker. Large folders may
  open slowly, and the app keeps only one custom font file.
- Android 4.4 through 7 have not been tested.

</details>

## Build from source

Run the commands below from the repository root. You need a JDK and the Android SDK with
platform 36, Build Tools 36 and NDK 28. No Gradle required. For 32-bit APKs, install NDK r23
as well (`NDK_OLD`); otherwise the build skips them.

```sh
ONLINE=1 android/build.sh       # First build: allow Cargo to download dependencies
android/build.sh                # Rebuild all available APKs
android/build.sh java           # Reuse the native libraries after Java-only changes
ABIS=x86_64 android/build.sh    # Build for one processor type
```

The first build downloads the [pinned Rust toolchain](rust-version) into `android/build/rust`.
Debug-signed APKs go to `android/build/out`. See [build.sh](build.sh) for all options.

## Test

Without a device:

```sh
(cd android/core && cargo test)  # Rust core, Java bindings and layer boundaries
android/test-java.sh             # Java tests
android/lint-old.sh              # After a build; requires SDK platform android-18
```

For emulator tests, build the APKs first. Replace `FOLDER` with a directory containing at least
one book in each format: `.epub`, `.fb2`, `.pdf` and `.djvu`.

```sh
android/emulator.sh start phone  # Use tablet in both commands to test a tablet
android/test.sh phone FOLDER

android/emulator.sh start old    # Android 4.3
android/test-old.sh FOLDER
```

## Release

1. Set the version in the root [Cargo.toml](../Cargo.toml).
2. Add release notes in `fastlane/metadata/android/<language>/changelogs/<number>.txt` for each ABI.
3. If dependencies changed, run `packaging/third-party.py` to update the licence notices.
4. Push the matching `v<version>` tag. The [release workflow](../.github/workflows/release.yml)
   publishes the signed APKs, Linux AppImage and checksums.

For the Android version code, calculate `major * 10000 + minor * 100 + patch`, then append
`1` for `armeabi-v7a`, `2` for `arm64-v8a`, `3` for `x86`, `4` for `x86_64` or `0` for the
Google Play bundle. For example, version 0.1.4 gives APK codes 1041–1044 and bundle code 1040.

```sh
SIGN=none android/build.sh                              # Unsigned APKs
SIGN=release android/build.sh bundle                    # Signed APKs and Google Play bundle
TOOLCHAIN=system SIGN=none ABIS=arm64-v8a android/build.sh  # Use Rust from PATH
```

For `SIGN=release`, set `KEYSTORE` and `KEYSTORE_PASS` in the environment. Keep the key outside
the repository and use the same signing key for updates.

## How it works

The [Rust core](core/src) shares the Linux reading engine. The [Java app](app/java) handles
screens, touch and files using Android's own APIs. For design decisions, tests and performance
measurements, see the [Android architecture guide](../architecture/android.md).

- [Layer tests](core/tests/layers.rs) check the boundaries between components. Only `bridge.rs`
  uses `unsafe`, only `book.rs` selects formats, and `Parts.java` assembles the Java components.
- Generate `Wire.java` from [wire.rs](core/src/wire.rs), never by hand:
  `(cd android/core && COGITATA_WRITE_WIRE=1 cargo test wire)`.
- Interface text comes from [shared translations](../crates/locale/texts). Route calls to newer
  Android APIs through `Newer.java` to keep Android 4.3 support.

## Support cogitata

Share cogitata with another reader, help translate it or
[report an issue](https://github.com/euler2dot7/cogitata/issues).
For bug reports, include your Android version, device model and book format.

cogitata is free software under [GPL-3.0-or-later](../LICENSE). See [third-party notices](THIRD-PARTY.md).
