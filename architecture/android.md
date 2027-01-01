# cogitata for Android: model

This file is the model of the Android app in `android/`: what it must do, how it is divided,
why, and how it is tested. It is short on purpose. The desktop program is described in
`docs/manual.md` and `architecture/assessment.md`.

## 1. Requirements

**What was asked for:** an Android app in a folder of its own, as small and as fast as possible,
well designed and useful for reading books, built and tested on emulators of a phone and a
tablet. Earlier: no proprietary libraries; the app is FOSS. Later: everything that a good book
reader needs, and the eight improvements R18–R25, chosen from a list of what a reader needs day
by day. Then: a book scrolled as one strip, not only turned page by page (R26), and, with a
tablet of their own connected: the pages of a PDF scrolled one after another too (R28). And,
having tried that on the tablet: the scrolling of a PDF stopped for a moment between two pages
and was not smooth (N8). And: two columns for a book of text on a screen held upright (R29).
And, after a comparison with another reader on the tablet showed that scrolled text kept a
processor busy: the causes were to be found, and the solution that costs least (N9). And:
support for Android 4.3, then in a branch of its own, tested on an emulator (N7, R30).

### Functional requirements

| ID | The reader can | Priority |
|---|---|---|
| R1 | open an EPUB, FB2, PDF or DjVu book from the storage of the device, or from another app ("open with") | essential |
| R2 | read it page by page: a tap or a swipe turns the page | essential |
| R3 | continue each book at the place where they stopped | essential |
| R4 | see their books, the one read last first, and open one of them | essential |
| R5 | go to a part of the book from its contents | essential |
| R6 | see where they are (page, pages in all, the part) and go to another place by a slider | essential |
| R7 | change how the text looks: theme, size, typeface, line spacing, margins | essential |
| R8 | follow a link in the text and come back | important |
| R9 | put a bookmark on a page, see the bookmarks, go to one | important |
| R10 | make a page of a PDF or DjVu larger or smaller and move it | important |
| R11 | search for words in the book | important |
| R12 | read on a phone and on a tablet, upright or on its side (two pages on a wide screen) | essential |
| R13 | read the interface in the language of the device, if cogitata has it (ten languages) | important |
| R14 | highlight words in a book of text, in four colours, and write a note on a highlight | important |
| R15 | write the highlights, notes and bookmarks to a file | useful |
| R16 | open a PDF that is locked with a password | useful |
| R17 | know a book in the library by its cover, or by a small picture of its first page | useful |
| R18 | read a note of the book where its number stands, without leaving the page | important |
| R19 | see the time, the battery and the pages left in the chapter under the page | useful |
| R20 | set the brightness with a finger along the left edge; the screen stays lit while they read; lock the rotation | important |
| R21 | draw a selection out by its two handles; copy it, search for it, share it, or hand it to another app (a dictionary, a translator) | important |
| R22 | add a folder, and see all its books; put the books in the order of their names; find one by a word; start the app with the book that was being read | important |
| R23 | read a PDF or DjVu on a small screen: the page fills the width and taps move down it; its empty margins are cut; a PDF is read as text | important |
| R24 | do everything with one thumb: what is done is at the bottom of the screen, and the reader chooses which side turns the page | important |
| R25 | choose more of the look: a black theme, the system's dark mode, font files of their own, text with a ragged edge, no hyphenation | useful |
| R26 | read a book of text as one strip that moves under the finger and goes on when thrown, chapter after chapter, instead of turning its pages | important |
| R27 | see along the foot of the page how far into the book they are, and where its chapters begin, as on the desktop | useful |
| R28 | read the pages of a PDF or DjVu one after another on one strip too, whole pages as well, instead of turning them | important |
| R30 | on a device with Android 4.3 to 4.4, which has no chooser of folders (and before 4.4 none of files), choose a book, a folder of books or a font file among the files of its storage, and have notes exported into it | important |
| R29 | choose how many columns the text of a book stands in: as many as are comfortable, always one, or two wherever two fit - on a tablet held upright too | useful |
| R31 | change the look in two places, each made of the system's own parts: a short sheet over the page with what is changed often and is seen on the page as it changes (the theme, the light, and for text its size, line spacing and margins, each on a slider, its typeface and whether it is scrolled; for a PDF or DjVu how a page is fitted and whether the pages are scrolled), and a screen of all settings in rows, as the system's settings are; how fast what is thrown goes on is one of them; put every setting back to what it was at first. At first what is read is scrolled, text and pages alike, but on a tablet on its side, where two pages lie side by side and are turned; and the look suits the device: on a phone the text is a little smaller, and a PDF is as wide as the screen | important |
| R32 | have the volume keys turn the pages, by switching that on (at first they are the volume's); while something is playing, the keys change the volume as everywhere else | useful |
| R33 | see all the places where the words looked for stand, in one list - the words with the text around them, and the page - and go to one of them; the search goes on from there | useful |
| R34 | on the pages of a PDF or DjVu that carry their text, do what is done in a book of text: hold a word and draw the selection out by its two handles; copy, search for, share and highlight the words, and write a note on a highlight; tap a highlight to change it or take it away; follow a link on a page of a PDF and come back | important |
| R35 | read, from the settings, what the app keeps and that it sends nothing (Google Play asks that this can be reached in the app) | useful |
| R36 | choose what is at the top of the screen while they read, where a phone has its camera: Android's own bar (at first), the time and the page number, nothing, or the page itself over the whole screen | useful |

Not in this version: a password that is remembered.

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
| N7 | Runs on | Android 4.3 (API 18) and later. (The customer's number; it was 8.0, an assumption) |
| N9 | Scrolling costs little | While scrolled text moves, the app uses not more than 5 ms of processor time for a frame of the screen |
| N8 | Smooth scrolling | While pages are moved under the finger, the wait between two pictures is never longer than three frames of the screen (33 ms at 90 pictures a second) |

### Glossary

| Word | Meaning |
|---|---|
| Book | A file in one of the four formats |
| Library | The list of the reader's books: those read before, and those in the folders they added |
| Page | What the screen shows of a book at one time |
| Place | A position in the text of a book (`Locator`); it does not depend on the screen |
| Look | Theme, text size, typeface, line spacing, margins, alignment and hyphenation |
| Core | The Rust code of cogitata that both the desktop and Android use |
| Shell | The Android code around the core: screens, touch, files |

### Use cases

| ID | Use case | Requirements |
|---|---|---|
| UC1 | Open a book | R1, R3, R4, R16, R17, R22, N6 |
| UC2 | Read | R2, R6, R8, R12, R18, R19, R20, R24, R26, R27, R28 |
| UC3 | Go to a place | R5, R6, R9, R11, R33 |
| UC6 | Mark the text | R14, R15, R21 |
| UC4 | Change the look | R7, R25, R29, R31, R32 |
| UC5 | Enlarge a page | R10, R23 |

**UC1, main scenario.** 1. The reader starts the app. 2. The app shows the library, or, if a
book was being read when the app was left, that book (then step 4). 3. The reader
taps a book, or "Open a book" and chooses a file. 4. The app shows the page where the reader
stopped, or the first page. *Alternative 3a:* the reader opens a file from another app; the app
starts at step 4. *Alternative 4a:* the file is not a book the core can read; the app says why
and stays in the library.

**UC2, main scenario.** 1. The reader taps the right part of the page, or swipes to the left.
2. The app shows the next page. *Alternatives:* the left part or a swipe to the right shows the
page before; a tap in the middle shows the bars (the title at the top; the slider, contents,
search, bookmark and look at the bottom); a tap on a link goes where it leads, and "back"
returns; a tap on the number of a note shows the note over the foot of the page.

**UC2, scrolling (R26).** 1. The reader chooses "Scrolling: On" in the look of a book of text.
2. The text is one column and moves with the finger; thrown, it goes on and slows down. 3. A tap
at a side moves it by a screen less a line, gliding. 4. Where a chapter ends the next one
follows after a gap. 5. The line under the page names the page at the top of the screen, as
when pages are turned; the place kept for the next reading is the line at the top.
*Alternatives:* at the end of the book the text stops with its last line at the foot of the
screen, at its beginning with its first at the top; the screen is turned or the text made
larger: the same line is at the top; a word is held: it is selected, and marked, where it is;
the book is a PDF or DjVu: its pages lie one under another on the strip, as large as they were
when they were turned (R28, below); words are looked for: what is found is shown a third of the way down the screen, not
under the bar at its top; the screen is wide enough for two pages side by side (a tablet on its
side): scrolled text is one column there, and its pages are counted anew.

**UC3, the places a search found (R33).** 1. The reader looks for words in the bar that is
searched with, and touches the sign of the list. 2. A panel at the side says how many places
there are and shows them; it grows while the book is still being looked through. The place the
search is at is tinted. 3. The reader touches a row. 4. The panel closes and the page of that
place is shown; the bar stays, and "next" and "previous" go on from there. *Alternatives:*
"back" closes the panel, and the search stays as it was; the words were not looked for yet:
they are, first; the search ends or other words are looked for: the list is gone.

**UC5, main scenario.** 1. The reader opens a PDF or DjVu. 2. The app shows its pages as
printed, a whole page in view, without its empty margins. 3. The reader spreads two fingers, or
taps twice. 4. The pages are larger, and lie on a strip that moves under the finger and goes on
when thrown. 5. "Back", or two taps, shows a whole page again. *Alternatives:* the reader
chooses "Width": a page fills the width, and a tap moves down it before it turns it; "Whole":
the margins are shown; "Text" (a PDF): the book is laid out as text.

**UC2, the pages of a PDF or DjVu scrolled (R28).** 1. The reader chooses "Scrolling: On" in
the look of a PDF or DjVu (it is one choice, for every book). 2. The pages lie one under
another with a small gap, each as large as when it was turned; they move with the finger and go
on when thrown. 3. A tap at a side glides to the next page, its top at the top of the screen
(pages that fill the width: by most of a screen). 4. The line under the page names the pages in
view ("30–31 / 400"); the place kept is the page at the top. *Alternatives:* the reader goes
back: the page before is the one drawn in quiet moments, and the one just left is kept, so
neither way waits for a page to be drawn; "Scrolling: Off": the page that was being read has
the screen to itself, and is turned; two taps or two fingers make the pages larger, as before
(UC5); another app comes in front: the drawn pages are let go, and drawn again when the reader
is back (D30).

**What can go wrong, and what the app does.** Each has a test, or is marked as not tested.

| Use case | When | The app | Test |
|---|---|---|---|
| UC1 | The file is not a book | Says why, in the reader's language; the library stays | `test.sh` T2; core tests |
| UC1 | The reader leaves the chooser of a folder without choosing | Nothing changes | `test.sh` T20 |
| UC1 | A folder is gone, or may not be read any more | Lists what it can; the folders beside it are read; books listed before stay | `FolderTests` |
| UC1 | A folder holds very many files, or folders very deep | Stops at 3000 books and at 6 folders deep | `FolderTests` |
| UC1 | A book the reader took out of the list is still in its folder | It is not listed again | `FolderTests` |
| UC1 | What was kept by an older version of the app | It is read as it is | `LookTests`, `ShelfTests` |
| UC2 | A tap forward on the last page, or back on the first | Nothing happens | core tests |
| UC3 | Words that are nowhere in the book | Says so once; the reader stays where they are | core tests; `test.sh` T21 |
| UC3 | The list of places is asked for, and the words are nowhere | The reader is told so, as by the search; no list is opened | core tests; by hand |
| UC3 | The words are everywhere in the book | The list ends at 1000 places, and says that these are the first | core tests; by hand |
| UC3 | The reader turns a page, or leaves the list, while it is still being made | The page waits for one step at most (a chapter, or eight fixed pages); the list is finished in quiet moments | core tests; by hand (section 6) |
| UC3 | A page number beyond the last | Nothing happens | core tests |
| UC4 | A file chosen as the reader's font is not a font | It is passed over; the device's serif stands in | `fonts.rs` test |
| UC4 | The reader leaves the chooser of fonts without choosing | The font stays | not tested |
| UC4 | Two columns are chosen where two do not fit: a phone held upright, or text set large (a column would be less than 16 times the text size wide) | The text stays in one column; the choice is kept, and holds as soon as two fit | core test T35; `test.sh` T34 (phone) |
| UC4 | The text is scrolled when the reader chooses a number of columns | Scrolled text is one strip, so no choice is marked in the row; one that is made turns scrolling off, and the pages are turned again. (At first the row was hidden while the text was scrolled: the customer, who reads scrolled, did not find it) | `LookTests`; core test T35; `test.sh` T34 |
| UC4 | The reader chose a line spacing, margins, an uneven edge or scrolling in a version that had three of each and one choice of scrolling | The page looks the same: the old spacings and margins are among the steps, an uneven edge stays uneven, and scrolling holds for text and for fixed pages as it did | `LookTests`; `view.rs` test |
| UC4 | The widest margins are chosen on a narrow screen | Each margin takes a fifth of the width at most | `view.rs` test |
| UC4 | The book is in a language whose words cannot be broken here, and the reader has not chosen how lines end | The right edge is left uneven: lines made straight without broken words have wide gaps on a narrow screen | `view.rs` test |
| UC4 | Music is playing when a volume key is pressed | The key changes the volume; the page stays | `LookTests` (the rule); not tested on a device |
| UC4 | A number of columns was kept that there is not | The nearest that there is | `LookTests`; `view.rs` test |
| UC5 | Pages wanted smaller than half a whole page, or larger than can be drawn | They are half a whole page; they are as large as the engine draws a page | core test (`fixed_pages_are_made_larger_moved_and_fitted_again`) |
| UC5 | A finger is held on a page that carries no text (a scan), or beside the text | Nothing is selected; the page stays | core test (`words_on_fixed_pages_are_selected_marked_and_followed`) |
| UC5 | The lines of a page are a few pixels high (a whole page on a phone), and a handle of the selection is taken | The end that was taken follows the finger from where it stood; the other end stays (D46) | engine test; by hand on the emulator |
| UC5 | A selection runs over two pages and is highlighted | A highlight on each page; the first is the one a note is written on | engine's rule (`Paged::highlight_selection`); not tested on Android |
| UC5 | A PDF without text is read as text | A notice says its pages are scanned pictures | not tested on Android (the desktop's rule) |
| UC6 | No other app takes words (no dictionary is installed) | The button for other apps is not shown | not tested |
| UC2 | While scrolling, a chapter of the book cannot be read | A notice stands in its place in the strip; the chapters around it are read | engine tests |
| UC2 | While scrolling, the book is shorter than the screen | Nothing moves | core tests |
| UC2 | The pages of a PDF are moved faster than they can be drawn | The strip goes on moving; a page that is not drawn yet is paper, and is shown as soon as it is drawn | engine test; core test T33 |
| UC2 | The book cannot be opened a second time for the thread that draws pages, or that thread meets a fault | Pages are drawn between what the reader asks for, as they were before D33; the reader sees a halt at a page, and no fault | core test T33 |
| UC1 | The system has no chooser of folders or files (before Android 5.0, before 4.4) | The app shows the folders and books of the shared storage itself; there, and only there, it asks to read that storage | `OldTests`; `test-old.sh` T38 |
| UC1 | The storage cannot be read, or a folder is empty | The chooser says that nothing is here; the way up stays | not tested (`OldTests` tries which rows a folder gives, not the chooser) |
| UC1 | A folder holds links to other folders, or the reader goes up as far as the chooser lets them | Links are not followed, so no book is listed twice and nothing goes round in circles; the chooser does not go up to the top of all files | `OldTests` |
| UC4 | On Android 4.3, notes are exported for a book whose title another export already has | A file with other notes is not written over: the new one gets a number | not tested |
| any | The system lacks something newer the app uses (a shadow, a ripple, the cut-out, vector drawings) | It goes without, or the app draws it itself; no class the system lacks is ever loaded | `lint-old.sh`; `test-old.sh` T38 (no fault in the log) |
| UC2 | Scrolled text is moved to where the book begins or ends | The strip stops there: the core says how far it really went, and the pictures the screen moves go no further | engine test; `StripTests`; `test.sh` T36 |
| UC2 | Something is asked of the book while scrolled text is still moving (a tap, a search, a bookmark, another look) | The strip is first put where the reader sees it, to the pixel; what is asked then means that place | `StripTests` (a strip that stops); `test.sh` T26 (taps while it glides), by hand on a tablet (a word held after scrolling) |
| UC2 | The reader touches the text again just as it stops | It goes on moving as a strip; no picture is asked for twice | `StripTests` |
| UC2 | The core paints a picture by itself while the text moves (the pages have been counted) | It is kept where it belongs, and is not taken for the answer to what was asked | `StripTests`; `test.sh` T26 on the tablet emulator, where it was found |
| UC2 | A book is opened from another app while one is open | The reading screen takes the new book; no book stays open behind another | `test.sh` T30 |
| UC2 | Another app is in front for a while | What was kept to be quick is let go; the page is painted again when the reader is back, where it was | engine and core tests; `test.sh` T29 |
| any | The core meets a fault while a book is used | The book is closed, the reader is told, the app lives | not tested |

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
  away from the screen's own thread. One kind of work is not done there: the pages of a PDF or
  DjVu are drawn by a thread of the core's own, which has the book open a second time (D33).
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
| D8 | *Replaced by D21.* A PDF or DjVu page is shown fitted to the screen by the session; enlarged, it is drawn again at the larger size and moved by the shell | Uses the session as it is; touch belongs to the shell (R10) | Moving the desktop's page view into the engine first: a larger change, planned separately |
| D9 | `android/core` is a workspace of its own, outside the main one, and may use `unsafe` in the bridge only | JNI cannot be written without it; the main workspace keeps `unsafe_code = "forbid"` | A member of the main workspace |
| D10 | A book is read through the descriptor Android gives; where that cannot be opened again, the file is copied to the app's cache | No copy of a large book in the usual case (N4) | Always copying |

| D11 | The books of a folder are found through Android's document tree, with the reader's grant for that folder only | No permission to read all files is asked (privacy, N5) | The "all files" permission: more than is needed, and refused by app stores |
| D12 | *Replaced by D21.* To fill the width, the core draws the page as wide as the screen and taller than it; the shell moves it, and a tap moves down the page before it turns it | The page is sharp; touch stays in the shell (R23, D8) | Enlarging the fitted picture: not sharp |
| D13 | The empty margins of a page are measured from a small drawing of it, by `render::empty_margins`, which the desktop uses too | One rule for both front ends | A second measuring in Java |
| D14 | Ragged text is a decorator of the book (`book::Set`), chosen in the composition root | Layout and formats stay as they are, and a place means the same either way | A setting in the layout crate for one front end |
| D15 | Words are looked up and translated by the apps the reader has: Android's "process text" and "share" | No dictionary in the APK (N1), no network (N5) | A dictionary of our own |
| D16 | Font files of the reader's own are copied into the app's files | They can be read after the grant for the chosen file has ended | Reading them where they are at each start |
| D17 | A note is laid out by the core as an excerpt and painted into a bitmap of its own (`paintNote`) | The same text engine as the page; the shell only shows a picture | Text views of Android: other fonts and line breaks than the book |
| D18 | What the two languages share - the numbers of the texts, commands and answers, the order of the fields of the state and of the view, the endings of book files - is written once, in `core/wire.rs`. `Wire.java` is written from it by a test of the core, and that test fails when the file in the repository is not what the core would write | A number changed on one side cannot be forgotten on the other | Writing `Wire.java` at every build: the core would have to be built for the build machine before each APK. Asking the core for each number while the app runs: more calls and more code |
| D19 | Rules the shell had taken over go back to the core: which endings are books, which font file is which face, how a page is named ("12 / 340") | One owner for each rule; the desktop names pages by the same function | Leaving them in Java, tested only on a device |
| D20 | The control of fixed pages is the engine's (`engine::PageView`, `engine::Paged`, behind its feature `fixed-pages`): how pages are arranged and fitted, how their margins are cut, which drawn pages are kept, how the session follows. The desktop and Android use the same | It was in the window's crate, and Android had a second, smaller copy (the assessment's finding). Android gains what the desktop had: all pages cut alike, and the next page drawn ahead | Android's own copy, kept in step by hand |
| D21 | On fixed pages the shell sends what the hand does as commands (move by, larger by, fit again); where the pages are and how large is known to the core alone. Replaces D8 and D12 | One state, in one place; the shell has no rule of its own for a page taller than the screen | The shell moving a picture by itself, and telling the core afterwards |
| D22 | The screens reach the open book and the books through interfaces (`OpenBook`, `Library`); the shelf keeps its records through `Store` and finds files through `Folders`. What decides without Android's classes (the order of the books, what a tap means, the records) is in classes that are tested on the build machine, by plain Java | The rules of the shell can be tested without an emulator | A test library that plays Android on the build machine: a dependency, for classes that are mostly layout |
| D23 | The reading screen is divided by task: the bars, the tools for marked words, the note of the book, the reader's own fonts, the clock and the light. Each part reaches the screen through `Stage`, not through the activity | One class had every task (1214 lines) | Leaving it whole |
| D24 | A test of the core (`core/tests/layers.rs`) reads the sources of both languages and fails when a layer reaches where it may not: only `book.rs` names a format, only `bridge.rs` is `unsafe`, only `Desk` calls the core for a book, a class marked as free of Android imports none of it | The main workspace's guard does not see this folder | Rules kept by review alone |
| D25 | On Android the page view draws no page with more than 12 million pixels (`engine::Limits`). (It kept no page behind the reader at first; since D29 it does.) | A phone has less memory than a desk (N4). The window keeps its own limits | The window's limit of 24 million pixels a page |
| D26 | Scrolled text is the chapter's own pages laid end to end, by the engine (`Session::set_scrolling`, `scroll_by`); the chapter after the one being read is laid out too where its beginning is in view. The shell sends what the finger did, as for fixed pages (D21) | Nothing is laid out twice, and a page is still a page: its number, a bookmark and the place kept mean the same in both ways of reading (R6, R9, R3) | A second layout of each chapter as one tall page: twice the time and memory, and other page numbers. A picture taller than the screen moved by the shell: the state in two places |
| D27 | The line of progress is the engine's (`ProgressLine`), painted by the core into the picture of the page | One rule for where chapters begin and how far the reader is, for the window and the app | Drawn by the shell from numbers of its own |
| D28 | Whether fixed pages are turned or lie on a strip is the page view's (`PageView::set_continuous`, `turns_pages`, `step_distance`); "Scrolling" is one word for books of text and of pages (the choice was one too; since D40 each has its own) | The strip was there already, for pages made larger or as wide as the screen: whole pages on it need no second way of moving, and the shell moves them as it moves scrolled text (D21, D26) | A list of page pictures scrolled by the shell: the pages, their places and what is kept would be in two languages |
| D29 | The page drawn in quiet moments is the one the reader is going towards - after those in view, or before them when they go back - and the one left behind is kept too (`Limits::keep_behind`) | On the tablet a page takes 40–90 ms to draw, several frames of the screen: thrown back, the strip stopped for that long at every page. A reader who scrolls moves a little each way all the time | Only the page after is kept and drawn ahead (D25 as it was): one page less in memory, about 10 MB, and a halt at every page on the way back |
| D30 | A canvas keeps its pixels in the order its owner asks for (`render::PixelOrder`); the core paints straight in the order of an Android bitmap, and the drawn pages are kept in it | Painted as for a window and then put in order, every pixel was gone through twice: on the tablet (2.4 million pixels, 120 pictures a second) a picture took 9.5 ms, and 5.3 ms without the second pass. The frame there is 8.3 ms | A bitmap in the window's order: Android has none without alpha before the colours. Converting on the Java side: the same second pass |
| D31 | There is one reading screen (`singleTask`): a book opened while another is open takes its place. When the app is no longer in front the core lets go of the drawn pages, the chapter laid out ahead and the decoded pictures (`ask::REST`), and the shell of its spare picture | Found on the tablet: a book opened from outside lay on top of the one open, each with its pages and pictures (170 MB with two). Behind another app the memory is wanted elsewhere, and what was let go is made again in the time of one page | Keep everything while the app lives: quicker by one page when the reader comes back, and the first app Android ends when memory is short |
| D33 | The pages of a PDF or DjVu are drawn by a second thread, which has the book open a second time and does nothing else (`core/drawer.rs`). The engine says which page is wanted and takes it back drawn (`PageView::wanted`, `keep`); while the pages are moved, they are painted without waiting for one (`paint_drawn`), and a page turned or gone to is still shown whole at once | On the tablet a page takes about 100 ms to draw. Drawn in a quiet moment on the worker that paints, it held the strip still for that long, once for every page that came into view: 98–113 ms between two pictures, against 11 ms otherwise. The two threads share nothing of the book, so there is no lock, and the formats stay as they are. It costs 1–4 MB for the second opening | One open book for both threads, under a lock: the formats keep what they have read without locks, and every question of the reading (the text of a page, a link, the place) would wait for the page being drawn. Drawing a page a piece at a time between pictures: a scanned page is one picture, decoded in one go. The shell keeps the drawn pages and moves them itself: the page's place on the screen would be worked out twice, in Java and in the engine |
| D36 | One app for Android 4.3 and for today's. What newer systems have is asked for through `Newer`, which looks at the system's number first; code that names classes an old system lacks is in classes that system never loads (`Edges`, `Handles`, `Ripples`, `TreeFolders`). The signs are drawn by the app itself from their vector drawings on every system (`Icon`, `IconPath`). Where the system has no chooser, a chooser and a list of folders of our own (`PathChooser`, `PathList`, `FileFolders`), with leave to read the storage that only those systems are asked for (`maxSdkVersion`). The libraries of 32 bits are built with an older NDK (r23), which still serves 4.3; the bridge gives the one function Android before 5.0 lacks on ARM. `lint-old.sh` compiles the app against Android 4.3's own classes, so that what it lacks is an error on the build machine | Devices that run 4.3 are 32-bit, slow and short of memory: what is wanted there is the same small reader, not another one to keep. The core needed nothing: it ran on a 4.3 emulator as it was. One way of drawing signs means one look and nothing packed twice | A second app for old systems: every change made twice. Android's support libraries (AppCompat, VectorDrawableCompat): the look of new systems on old ones, at the price of megabytes, where the app is under two. Pictures of the signs for old systems at four sizes: about 100 files more, and two looks to keep alike. Rust's own toolchain for Android says it begins at 5.0: an update of it may one day stop the 32-bit build for 4.3, and the test on the old emulator is what will show it |
| D37 | The look is in two places. `LookSheet`: a short sheet with five small pages for the themes, and sliders for the light and for the size, line spacing and margins of text. `Settings`: a screen of rows under headings; a row is a name with what is chosen under it (a touch opens the system's box of single choices) or a name with a switch. Only the system's parts (`SeekBar`, `Switch`, `AlertDialog`), and one colour: the ink of the page. The last rows of the sheet (typeface, scrolling, fit) are in `Settings` too: the sheet is the short way to them. Headings have a line above them | The customer found the first sheet looked made up: thirteen rows of boxes of our own in one list. What is changed often is seen on the page as it changes; the rest is where a reader of Android looks for it. Less code of our own to draw. Compared afterwards with Android's guidelines for settings (the most used first, the rest a screen further, a line with a heading) and with the first menus of Kindle and Play Books, which have the typeface, and of Apple Books, which has scrolling: so these came onto the sheet | One long sheet with headings; tabs in the sheet (the customer chose this of three drawings). Android's `PreferenceActivity`: it keeps values by itself, past `Library`, and has the system's colours, not the page's |
| D38 | Line spacing and margins are steps of a slider: tables of the core (`view.rs`: 9 spacings from 1.2 to 2.0, 10 margins from 6 to 82 points), and how many there are is shared (`wire.rs`: `choices`). The three of earlier versions are among them, and `Shelf` carries the reader's old choice over. A margin stays a size in points, and takes a fifth of the width at most | The customer asked for margins "as a number". Nothing changes on the page of a reader who had chosen | Margins as a share of the width, as first proposed: at the usual text size it takes the two columns from a tablet held upright (D34: a column needs 16 times the text size) |
| D39 | How lines end is one of three (`line::ALIGN`): at one edge, as the words fall, or - at first - as suits the book: at one edge only where its words can be broken (`View::ragged`: the language has rules, and the reader has not switched them off) | Words are broken in twelve languages. In the others, lines made straight have wide gaps on a narrow screen | At one edge always, as before |
| D40 | What the look is at first depends on the screen: `Parts` tells `Shelf` whether it is a phone's (less than 600 points at its shorter side). There the text is 17 points and a fixed page is as wide as the screen; on a tablet 18 and whole. Scrolling is kept apart for text and for fixed pages (`Look.scroll`, `scrollPages`; the core is told the one that holds for the book), and is on at first (D52). Only what was never chosen is so: what a reader chose stays. (The numbers are the developer's proposal, not measured with readers) | A whole page of a PDF cannot be read on a phone; a book of text is better turned, a PDF on a phone better scrolled | One look for every screen; one choice of scrolling for both |
| D41 | A volume key turns the page if the reader has it so (at first they have: the customer's choice of 1 January 2027, after a while with the keys left alone at first) and nothing is sounding (`Look.keysTurn`, `Ambient.sounding`: Android's "music is active"); else it is the system's key | The keys always turned pages: with music on, the volume could not be changed while a book was open, and nothing said why | A second setting for it; keys that never turn pages while music plays, with no switch |
| D45 | On fixed pages the words are selected, marked and followed by the engine's `Paged`, the rules the window has: `select_word`, `extend_selection`, `selection_ends`, `highlight_selection`, `highlight_at`, `link_at`. The app sends the numbers it sends for a book of text (`ask::SELECT_WORD`, `SELECT_TO`, `HIGHLIGHT`, `TAP`, ...) and the core gives them to `Pages` where the book has pages. A tap is, in this order: a selection put away, a highlight, a link, nothing (then the side of the screen says what it means); a highlight before a link, as in a book of text, or words that are both could not be unmarked where they stand | One set of rules for the window and the phone: highlighting a selection and finding the highlight under a point were the window's own and are the engine's now. The shell needs nothing new: its handles, tools and lists are those of text | Rules of the core's own for a hand: a third copy of what a selection on a page is |
| D46 | A handle taken on a fixed page says which end of the selection stays (`ask::SELECT_FROM` with 1 or 2, `Paged::draw_from`), and the finger means the end it took exactly: how far it is below and beside that end when it comes down is kept for as long as it is down (`PageView`: `under`, `aside`) | For text the shell names a point a little above the other handle, and takes the finger to be 16 points under its line. A whole PDF page on a phone has lines of 5 pixels: such a point is in another line, and the selection would jump when a handle is only touched | The same points as for text |
| D47 | A word that was held stays whole while the selection is drawn out from it (`Paged`: `held`): drawn out to before it, the selection ends where the word ends | A finger that is held and lifted where it was would else leave the part of the word before it; in a book of text the session widens a selection to whole words | Whole words everywhere on pages: a handle could then not end a selection inside a word, which the window allows |
| D48 | A release is built by the same script as every build, told two things: leave the APK unsigned (`SIGN=none`) and use the Rust that is installed (`TOOLCHAIN=system`). The version is the root `Cargo.toml`'s and its tag's; the number Android wants is made of it and of the kind of processor (1 to 4, the kind a device would rather run being higher). Rust is one named version (`android/rust-version`). What a store shows is in `fastlane/metadata/android/`, and the notices of the crates built in are written from what cargo says (`packaging/third-party.py`) and go into the APK | The customer wants the app in F-Droid, which builds from the sources at a tag with its own tools and signs with its own key; four APKs with one number could not be told apart, and a device could be given the slower one | A second script for releases: two ways to build the same app, of which only one is tested every day |
| D49 | The app is built for Android 16 (`target_sdk`) and still runs from 4.3 on, one code base and one manifest for every store. Google Play gets a bundle (`build.sh bundle`), made by Google's bundletool from the same compiled parts as the APKs. Android 16's new "back" and its deafness to "Lock rotation" on tablets are switched off in the manifest; the library keeps clear of the system's bars itself from Android 15 on (`Edges.clear`) | Google Play takes no new app that is built for less, and no APKs. "Back" does five things here, in an order the old call lets the reading screen decide | A variant of the app for Google Play: two apps to test, with nothing that differs |
| D50 | What is at the top of the screen is one of four (`Look.top`; the rules are `Top`'s, which knows no screen). The page is laid out for the space the choice keeps: the camera's strip, or Android's bar where that is higher - as high whether it is shown or not, so that the page does not jump. The line with the time and the page goes to the top only where it has room beside the camera (a wide notch leaves none: then it stays at the foot), and the foot then keeps 14 points instead of 34. The space over the text (22 points) is not added to what is kept there: 8 are | The strip and the space over the text were added up: 58 points of white over the first line of a phone. The customer wants all four; at first the line with the time and the page (their choice of 1 January 2027; Android's bar before that). Beside the time a small battery is drawn, filled as far as it is charged, with the number after it (`PageView.status`, `StatusLine.charge`): the number alone did not say what it was a share of | A choice made by the app alone; the text always clear of the camera, as before |
| D51 | Every step of the margins narrows the text, also where the text is a column narrower than the view (one column on a tablet, or scrolled text there). Such a column is of the comfortable width with the margins as they are at first (`USUAL_MARGIN`); wider margins take from it and narrower ones give to it, as they do where the text fills the view. The core says so by the widest line it gives the engine (`View::settings`: `max_line_em`); the engine's rule is unchanged, and the window's | The engine sets a column no wider than 36 letters, and took the margins from the view: on a tablet most steps of the slider, or all of them, changed nothing | The margins taken from the column in the engine: the window's pages would change too. Fewer steps on a wide screen: a slider of another length on each device |
| D52 | What is read is scrolled at first (the customer's choice, 1 January 2027), on every device; on a tablet on its side two pages lie side by side like an open book, and are turned. So the reader's choice of scrolling is kept twice, for text and for fixed pages each: as the device is held upright, and for a tablet on its side (`Look.scrollWide`, `scrollPagesWide`; `Look.held` says which holds, by the size of the view: wider than high, and `choices::WIDE_FROM` points high or more, the number the core has two pictures of pages from). The one switch shows and changes the choice for how the device is held. A reader who had pages turned keeps them; one who scrolled on a tablet on its side has two pages there until they switch scrolling on there | One look could not be both: scrolled upright and two pages on its side. A switch that means what is seen needs no new words | A third choice in the row ("as suits the screen"): new words in ten languages, and a switch no longer. Scrolling on a tablet on its side at first too: one column of text in the middle of a wide screen |
| D53 | What is thrown goes on at a share of the speed the finger had, text and fixed pages alike: three quarters at first, a half or the whole of it if the reader chooses so in the settings ("Scrolling speed": slow, normal, fast; `Look.speed`, `Look.thrown`, asked by the page of its `Hand` at every throw). The customer found the finger's own speed too fast, and asked for the choice; the three numbers are the developer's, not measured with readers | At the finger's own speed the lines went by faster than the eye follows them, and further than was meant; readers differ in how fast they follow | More friction: the throw ends sooner but begins as fast. A slider: a number nobody can name, where three words are enough |
| D54 | A stroke that begins in the strip at the top or the bottom of the screen where strokes are the system's does not move what is read, throw it, turn a page or change the light: it calls the system's bar down, or leaves the app (`Zones.systems`; the strips are what the system says from Android 10 on, and no less than its bars are high, shown or not: `Edges.take`, `Space.strokesTop`, `strokesBottom`; `PageView` asks at each touch, by the place on the whole screen). A tap there is still a tap | With Android's bar hidden, the stroke that calls it down also reached the page: the text was thrown on while the bar came down (seen by the customer on a phone, 1 January 2027) | The app's own bars shown by that stroke too: they would come when only the notifications were wanted. Only the throw left out: the page would still follow the finger |
| D55 | Two fingers make fixed pages smaller than fitted too, down to half a whole page in view (`pages.rs`, `SMALLEST`); a size within a twenty-fifth of the fitted one is the fitted one. Smaller pages are a strip like larger ones: moved by a finger, fitted again by two taps or "back", and a tap at a side calls the bars | The customer opened a PDF, closed two fingers on it, and it sprang back: as wide as the screen was the least, which on a phone held upright is the whole page already, so nothing could be seen about. Half a whole page shows two rows of pages, and what is on them can still be told apart | No limit but the engine's (a tenth of the paper's size): pages that say nothing, and many of them to draw at once. The whole page as the least: on a phone held upright that is the fitted size, and the fingers would still do nothing |
| D42 | Of many looks asked for one after another, only the last is laid out (`Desk.view` counts what was asked) | A slider that is moved asks for a look at every step; each is a layout of the chapter | Waiting in the sheet until the finger rests: the page would not follow the slider |
| D43 | The list of places is the engine's (`engine::Results`): what is in it, how it is made step by step, when it is worth showing anew, which place the search is at, going to one, and the sentence about it. It was in the window's crate; the window and the app now use the same | One rule for both front ends, tested once. The app adds only the numbers that carry it (`wire.rs`) | A list of the app's own in the core or in Java: a second copy of the cap, the steps and the sentence |
| D44 | The list is made by the worker in quiet moments, one step at a time, before the other quiet work, and only once it was asked for (`ask::PLACES`). The core answers a quiet moment with "found" when the list is worth asking for again: at its first places, then every tenth of a second at most, and when it is complete. Only then does the panel ask for it | A page turn waits for one step at most; nothing runs when nothing changes; a search without the list costs what it did | A timer in the panel that asks again and again: it keeps the processor busy, and is late or early. The whole list in one call: a large book would hold up the page for a second |
| D35 | While scrolled text moves, the screen moves pictures of it and the text is not painted. A picture of the strip shows it through a window of so many rows; one taken with the strip a window further on goes on where it ends, to the pixel. The shell keeps three such pictures (`Strip`: the two in view and the one the reader goes towards), asks the core for the next by its place on the strip (`ask::STRIP`, `field::TRAVEL`, `field::WINDOW`), and when the strip stops has the picture of that place taken, which is the page again: from then on it is the one picture wanted, and is kept before those a window apart (it was let go for them at first, and the strip never ended: what the reader then changed of the look was painted and not shown). A page laid out for another view or look ends the strip whatever it keeps (`Watcher.relaid`, `PageView.relaid`): its pictures show the text as it was. Before anything else is asked of the book the strip is put where the reader sees it (`Desk.settle`) | Measured on the tablet: 15 strokes cost 28.8 s of processor time in 20 s, 52% of it painting the text anew for each of 1765 frames (8 ms each) and 35% handing each picture, 9.6 MB, to the graphics chip. Moved as pictures the same strokes cost 7.4 s, with 26 pictures painted. The strip stays the engine's: the shell knows no line and no chapter, only places along the strip and rows | A picture taller than the screen, moved until its edge comes near: two and a half screens painted and handed over at once, 14 ms on the thread that draws frames. Painting straight into the window's own buffer from native code: no handing over, but the text is still painted for every frame. Tiles laid by the engine with their own geometry in Java: the place of every line worked out twice |
| D34 | How many columns the text stands in is the session's rule (`engine::PageMode`: `Auto`, `One`, `Two`), as in the window; the app only sends the reader's choice (`line::COLUMNS`), in a row named "Pages" with the window's words (since D37 the row is "Columns", with words of its own for one and two: in Chinese the words for one and two pages do not suit columns) | A tablet held upright is too narrow for the two comfortable columns the engine chooses by itself (20 times the text size each), and wide enough for two that the reader asks for (16 times). One rule and one set of words for the window and the app; no new text to translate | A rule of the app's own for when two columns fit: two rules for one thing. A name of its own for the row ("Columns"): clearer beside "Show as: Pages, Text" of a PDF read as text, but a new text in ten languages for one row |
| D32 | The worker that paints the book in view runs with the priority of what is shown (`THREAD_PRIORITY_DISPLAY`); the one that makes covers for the library with the usual one | On the tablet a painting at the usual priority took up to 25 ms now and then, while its median was 10 ms: the worker was kept waiting. The page under a finger is part of what is shown | The usual priority for both |

The parts, and what each may reach (`core/tests/layers.rs` keeps it so):

```mermaid
flowchart TB
    subgraph shell["Shell: Java, android/app"]
        direction TB
        screens["Screens<br/>LibraryActivity, ReaderActivity and its parts"]
        views["Views<br/>PageView, Lists, Places, LookSheet, Settings"]
        rules["Rules without Android<br/>Catalogue, Zones, State, Shelf"]
        ports["Interfaces<br/>OpenBook, Portraits, Library, Store, Folders"]
        adapters["Adapters<br/>Desk, PrefStore, TreeFolders"]
        parts["Parts<br/>makes the concrete parts"]
    end
    subgraph core["Core: Rust, android/core"]
        direction TB
        bridge["bridge.rs<br/>the door to Java, the only unsafe"]
        reading["reading.rs, telling.rs, pages.rs<br/>one open book"]
        wire["wire.rs<br/>the shared numbers"]
        book["book.rs<br/>chooses formats and fonts"]
    end
    subgraph shared["Shared with the desktop: crates/"]
        direction LR
        engine["engine<br/>Session, PageView, Paged"]
        formats["epub, fb2, pdf, djvu"]
    end
    screens --> views
    screens --> rules
    screens --> ports
    adapters -.->|implement| ports
    parts -.->|makes| adapters
    adapters -->|Desk alone| bridge
    bridge --> reading
    reading --> wire
    reading --> book
    reading --> engine
    book -.->|makes| formats
    wire -.->|"Wire.java is written from it"| rules
    classDef pres fill:#e2e2e2,stroke:#555,color:#111
    classDef ctrl fill:#fff3a8,stroke:#8a7a00,color:#111
    classDef dom fill:#cfe8fa,stroke:#2b6a99,color:#111
    classDef iface fill:#b9efb4,stroke:#2d7a27,color:#111
    classDef plat fill:#fbdcb8,stroke:#a3631a,color:#111
    classDef root fill:#f9cbd3,stroke:#a33b50,color:#111
    classDef band fill:#fafafa,stroke:#888,color:#111
    class screens,views pres
    class rules,reading,engine ctrl
    class ports,wire iface
    class adapters,bridge,formats plat
    class parts,book root
    class shell,core,shared band
```

Grey shows and takes touch; yellow decides; green is an interface or a contract; orange reaches
the platform or a format; pink puts the parts together. A full arrow means "uses".

Layout of the folder:

| Path | Holds |
|---|---|
| `android/core/` | The bridge and the Android composition root, in Rust |
| `android/app/java/` | The shell, in Java (`it.golovchenko.cogitata`) |
| `android/app/res/` | Icons and the few values Android wants as resources |
| `android/build.sh` | Builds the library and the APK |
| `android/app/test/`, `android/test-java.sh` | Tests of the shell's rules that need no device, in plain Java |
| `android/core/tests/layers.rs` | The guard of the layers of both languages |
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
| T8 | UC5, R10 | Tap a PDF page twice; move it; press "back" | The page is larger and sharp, and moves under the finger; "back" fits it again |
| T9 | R12 | T1 and T3 on the tablet, upright and on its side | Two pages side by side on the wide screen |
| T10 | R13 | Set the device to Russian | The interface is in Russian |
| T11 | N1, N4 | Build; read | APK size and memory are measured |
| T12 | UC6, R14, R15 | Hold a word, choose a colour, write a note; export | The highlight is on the page and in the list; the file has it |
| T13 | UC1, R16 | Open a locked PDF; give a wrong password, then the right one | It is asked for again, then the book opens |
| T14 | UC2, R18 | Tap the number of a note | The note is shown over the foot of the page |
| T15 | UC6, R21 | Hold a word; draw a handle; tap "share" | The tools are shown; the selection grows; the system offers apps |
| T16 | UC2, R19, R20 | Read; slide a finger along the left edge | The line under the page has the time and the pages left; the screen's brightness is set |
| T17 | UC2, R24 | Show the bars; in the settings choose "Both sides forward" for taps; tap the left side | The actions are in the lower half; the page turns forward |
| T18 | UC4, R25 | Choose the black theme, ragged text, no hyphenation, a font file | The page is black; the text is set anew each time |
| T19 | UC5, R23 | Open a PDF; in the settings choose "Width", see "Crop margins", choose "Text" | The page fills the width; the PDF is read as text, with another count of pages |
| T20 | UC1, R22 | Add a folder with a book in a folder inside it; open that book; start the app again; leave the book; start again | The book is listed; the app starts with it; then with the library |
| T21 | UC3, R11 | Look for words on the pages of a PDF: some that are there, some that are nowhere | They are marked where they stand; the reader is told that the others are not found |
| T22 | D18 | Change a number in `core/wire.rs`, or `Wire.java` by hand | A test of the core fails until `Wire.java` is written anew from it |
| T23 | D19, D22 | Run `android/test-java.sh` | The rules of the shell hold, without a device |
| T24 | D24 | Let a module or a class reach where it may not | `core/tests/layers.rs` fails and names it |
| T25 | UC5, R10, R23, D20, D21 | In the core, with a book of sheets: turn pages, go to one, make them larger around a point, move them, fit them again, cut their margins, look for words, use quiet moments | The page and the place are right after each; nothing is done with what is no number; the quiet work ends |
| T26 | UC2, R26, D26 | Choose "Scrolling"; move the text with a finger, throw it, tap at a side; go through the end of a chapter; turn the screen | The text moves as one piece, the page named changes with it, the chapter after follows, the same line stays at the top |
| T27 | R27, D27 | Read to the middle of a book | The line along the foot is filled to there, and cut where chapters begin |
| T28 | UC2, R28, D28, D29 | In a PDF choose "Scrolling"; draw the pages half a screen up; throw them on, and back | Two pages are in view, one under the other; they go on and come back; no painting waits for a page to be drawn |
| T29 | D31 | With the PDF scrolled, go to the home screen; come back | The app holds less memory behind the home screen; back, the book is where it was |
| T30 | D31 | With a book open, open another from outside the app | There is one reading screen, and the new book is in it |
| T32 | N8, D33 | In a PDF with "Scrolling", draw the pages slowly over more than a page, twice | The app has a thread that draws pages. The waits between two pictures are told, and only a strip that stands still (a wait of a second) fails: on a build machine busy with other work the emulator is late by itself |
| T33 | N8, D33 | In the core, with a book of sheets whose pages are drawn only when the test lets them: move the strip to pages that are not drawn; let them be drawn one by one; go to a page; go to the page that is being drawn; put the book aside; the same with a book that cannot be opened a second time | The picture comes at once, with paper for the pages; each page is shown when it is drawn, the one the reader goes towards first; a page gone to is whole at once, and one that is being drawn is waited for; without the second opening the pages are drawn by the reading itself |
| T34 | UC4, R29, D34 | In a book of text choose Two, then One, then Auto; scroll the text, and choose Two again | On the tablet (800 points wide) Two shows two pages in the line under the page ("42–43 / 299"), One and Auto one; on the phone (411 points) Two leaves one. Scrolled, the row is there too, with nothing chosen in it, and Two turns the pages again and the switch of scrolling off |
| T35 | UC4, R29, D34 | In the core, a book of text in the view of a tablet held upright: no choice, two columns, a tap, one column, text too large for two, a phone, scrolled; then the tablet on its side | One column by itself; two when chosen, with more pages and the place kept, and a tap turns both; one by name, and where two do not fit, and scrolled; on its side two by itself and one by name |
| T38 | N7, R30, D36 | On an emulator of Android 4.3 (`test-old.sh`): install; choose a folder in the app's own chooser; open a book from the list and each of the four formats; turn pages; open the look sheet, choose a theme, scroll the text, set a bookmark, look for a word; go to the home screen and back; read the log | 24 checks: the books are listed with their pictures, every format shows its page and turns it, the signs are drawn, the page takes the theme, three strokes paint 8 pictures, no fault and no refused class in the log |
| T39 | N7, D36 | On the build machine: `lint-old.sh` compiles the app against Android 4.3's classes; `OldTests` reads the outline of every sign of the app and of made-up ones (lines, curves, arcs, marks without spaces, nonsense), and orders the rows of the chooser | Nothing the old system lacks is named outside the classes that are for newer ones; every outline ends as steps with whole numbers of numbers; folders first, then what can be chosen |
| T40 | UC4, R31, D40, D52 | Install the app anew; open a book of text and a PDF | On the phone: text of 17 that is scrolled, the PDF as wide as the screen and scrolled. On the tablet: 18 and whole pages, scrolled unless it lies on its side. In plain Java (`LookTests`): the choice for a tablet on its side is its own, and kept |
| T41 | UC4, R31, D37, D38 | Show the sheet; put the sliders of size, line spacing and margins elsewhere; close and open it; take another typeface; move the slider of the light, then "Auto" | The numbers after the sliders say where they are, and are there again; the typeface taken stands in its row; the light is set, then the system's again. The sheet of a PDF has the fit and scrolling, and no sliders for text (T19, T28); text is scrolled from the sheet (T26) |
| T42 | UC4, R32, D41 | Press a volume key; switch "Volume keys turn pages" on; press it again | The page stays; then it turns |
| T45 | UC5, R34, D45–D47 | In a PDF, hold a word; highlight it; tap the highlight; take it away | The tools for a selection are shown, with handles at the word; the tools for a highlight; none after it is gone. In the core: the same by numbers, with the handles' places, a selection drawn out and taken by each end, the highlight in the list and painted |
| T48 | UC4, R36, D50 | With a camera made up by the emulator, choose each of the four in "Top of the screen" | Android's bar is seen with the first only; the page has the more room the less is kept. In plain Java (`TopTests`): what is kept, and where the line stands beside a camera in the middle, in a corner, and a wide one |
| T47 | UC4, R35 | In the settings tap "Privacy policy" | The browser is in front, and the app lives |
| T49 | UC2, UC4, R26, D35 | With "Scrolling", throw the text and tap at its side; then move the slider of the text size, and back | The page is shown in the other size at once, and in the first again. In plain Java (`StripTests`): a strip that stops with three pictures kept keeps the one of where it stopped, and a picture that comes by itself there takes its place |
| T50 | UC5, R10 | On a page of a PDF spread two fingers; move the page a little with one; fit it again and close two fingers on it; move it; press "back" | The page is larger, and of the same size after it was moved; closed on, it is smaller, and as small after it was moved; "back" fits it again. In plain Java (`TouchTests`): the picture in hand is stretched until the core has answered, and no longer |
| T51 | UC2, R26, R31, D53 | With "Scrolling", choose "Slow" in "Scrolling speed" and throw the text; choose "Fast" and throw it again | It goes less far slowly than fast; the speed chosen stands in its row. In plain Java (`LookTests`): the three speeds, the one at first, and that it is kept |
| T46 | UC5, R34, D45 | On a page of a PDF with links (its own contents), tap a line; press "back" | Another page is shown; then the page of the contents again. In the core: a link out of the book gives its address |
| T43 | UC4, R31 | Choose "Reset to defaults", and say yes | It is asked first. The rows say what they said at first, and the page is light again |
| T44 | UC3, R33, D43, D44 | In a book of text and in a PDF: look for a sign, open the list; move it on; touch a row; open the list again and press "back", twice | The list says how many places there are, and has rows with a page; the touch closes it and the bar stays; the first "back" closes the list, the second ends the search; the page is that of the row |
| T36 | N9, D35 | In a short book with "Scrolling", throw the text past its end, and back past its beginning | It stops at the last page and at the first, and the app lives. (T26 counts the pictures painted for one throw: a handful, where there were more than a hundred) |
| T37 | N9, D35 | In the engine: paint the strip, moved by part of a window, by a whole one, back; move it past the ends of the book. In the core: the window and the travel in the record; the strip moved to a place by name. In plain Java (`StripTests`): which picture is asked for, kept and let go as the view moves on, turns round, meets an end, stops, is touched again; a picture that comes unasked | The pictures join without a seam and the way back ends on the same picture; the distance told is the distance gone, less at the ends; never more than three pictures, never one asked for twice, an unasked one is no end of the book |
| T31 | D30 | In the core: paint a page of pictures, a page of text with marks, and a note, as for a window and in Android's order | The same picture, each pixel in its order, every one opaque |

## 5. Where each requirement is, and how it was tested

`core` is `android/core/src`; `shell` is `android/app/java/it/golovchenko/cogitata`; `engine` is
`crates/engine/src`. The tests: "core tests" are `cargo test` in `android/core`; "Java tests" are
`android/test-java.sh` (the class in `android/app/test` is named); `test.sh` runs on the emulators.

| Requirement | Code | Test |
|---|---|---|
| R1, R16, N6 | `core/book.rs` (`open`, `ENDINGS`), `core/reading.rs` (`Reading::open`, `Refusal`), `shell/Desk.java` (`find`), `shell/Dialogs.java` (`password`, `refused`) | core tests; Java `StateTests` (endings); `test.sh` T1, T2; by hand: T13, the system's file chooser |
| R2, R8, N3 | `core/reading.rs` (`act`, `tap`), `shell/PageView.java`, `shell/Zones.java` | core tests; Java `TouchTests`; `test.sh` T3 |
| R3, R4, R17 | `shell/Shelf.java`, `shell/Catalogue.java`, `shell/LibraryActivity.java`, `core/cover.rs`, `BookSource::cover` | core, `epub` and `fb2` tests; Java `ShelfTests`, `CatalogueTests`; `test.sh` T4; by hand: the pictures |
| R5, R6, R9, R11 | `core/reading.rs` (`slide`, `go_to_entry`, `bookmark`, `find`), `core/telling.rs` (`state`, `list`), `core/words.rs` (`label`), `core/pages.rs` (`find`), `shell/Lists.java`, `shell/Bars.java`, `shell/SearchBar.java` | core tests; Java `StateTests`, `TouchTests`; `test.sh` T5–T7, T21 |
| R7, R25 | `core/view.rs`, `core/fonts.rs` (`with_own`, `face_of`, `dress`), `core/book.rs` (`Set`), `shell/LookSheet.java`, `shell/Settings.java`, `shell/Sheets.java`, `shell/OwnFonts.java`, `shell/Shelf.java` (`Look`) | core tests; Java `LookTests`; `test.sh` T18; by hand: T6, a font file |
| R10, R23 | `engine/pageview.rs`, `engine/paged.rs`, `core/pages.rs` (`step`, `move_by`, `larger`, `fit`), `core/book.rs` (`open`), `shell/PageView.java` (`moved`, `larger`, `fit` of its `Hand`), `shell/Stretch.java` (how long the picture in hand is shown stretched), `shell/Desk.java` (`move`, `quiet`; `act` tells its answer with the page it painted) | engine tests; core tests (T25); Java `StateTests`, `TouchTests` (the stretch); `test.sh` T8, T19, T50; by hand: the phone on its side. Not tested on a device: two fingers spread |
| R12 | `core/view.rs` (`pages`, `arrangement`) | core tests; `test.sh` on the tablet; by hand: T9 |
| R13 | `core/wire.rs` (`TEXTS`, `texts`), `shell/T.java`, `shell/Wire.java` | core tests; `test.sh` T10 |
| R14, R15 | `core/reading.rs` (`act`), `core/telling.rs` (`notes_file`), `shell/Tools.java`, `shell/Dialogs.java` (`note`), `shell/NotesFile.java` | core tests; by hand: T12 |
| R18 | `core/reading.rs` (`tap`, `paint_note`), `shell/NoteSheet.java` | core tests; `test.sh` T14 |
| R19, R20 | `core/telling.rs` (`state`), `shell/PageView.java` (`setClock`), `shell/StatusLine.java`, `shell/Ambient.java` (`clock`, `awake`, `brighter`, `rotation`) | Java `TouchTests`; `test.sh` T16; by hand: the line under the page, the rotation |
| R21 | `core/reading.rs` (`ask::SELECT_FROM`), `core/telling.rs` (`selection_ends`), `shell/PageView.java` (`handleAt`), `shell/Tools.java`, `shell/ToolsPlace.java` | core tests; Java `TouchTests`, `StateTests`; `test.sh` T15; by hand: the other apps. Not tested on a device: drawing a handle |
| R22 | `shell/Shelf.java` (`addFolder`, `scan`, `reading`), `shell/Folders.java`, `shell/TreeFolders.java`, `shell/Catalogue.java`, `shell/LibraryActivity.java` | Java `FolderTests`, `ShelfTests`, `CatalogueTests`; `test.sh` T20 |
| R24 | `shell/Bars.java`, `shell/Zones.java` | Java `TouchTests`; `test.sh` T17 |
| R26 | `layout` (`Page::line_tops`, `height`, `gap_above`), `engine/session/scroll.rs` (`set_scrolling`, `scroll_by`, `scroll_step`), `core/reading.rs` (`act`: `ask::MOVE`), `core/telling.rs` (`state`: the step, "moves"), `shell/PageView.java` (`glide`, `moved` of its `Hand`), `shell/ReaderActivity.java` (`step`), `shell/LookSheet.java` | layout test (pages end to end are the chapter in one piece); engine tests (the picture moves as one piece through pages and chapters); core tests; Java `LookTests`, `StateTests`; `test.sh` T26; by hand: a word held, the screen turned |
| R27 | `engine/progress.rs` (`ProgressLine`, `marks`, `read`), `core/reading.rs` (`paint`), `core/view.rs` (`progress_line`) | engine test; core tests; `test.sh` T27 |
| R28, D28, D29 | `engine/pageview.rs` (`set_continuous`, `turns_pages`, `step_distance`, `draw_ahead`, `forget_old`, `paint_around`), `core/pages.rs` (`of`, `set_view`, `moves`, `step_distance`, `LIMITS`), `core/telling.rs` (`state`: the step), `shell/LookSheet.java` | engine tests (whole pages on a strip; the page drawn ahead is the one the reader goes towards; a painting leaves nothing of the picture before); core test (`fixed_pages_are_scrolled_one_after_another`); `test.sh` T28; by hand on a tablet (section 6) |
| N8, D33 | `engine/pageview.rs` (`Wanted`, `Finished`, `wanted`, `keep`, `shows`, `paint_drawn`), `core/drawer.rs` (`Drawer`), `core/reading.rs` (`paint_pages`, `take_drawn`, `ask_ahead`, `quiet`, `draw_beside`), `core/pages.rs` (`paint`) | engine tests (a page drawn elsewhere is painted as one drawn here; a page that comes back late, twice or not at all does no harm); core test T33 (`pages_are_drawn_beside_the_reading_while_they_are_moved`); `test.sh` T32; measured on a tablet (section 6) |
| R29, D34 | `engine/session.rs` (`spread`), `core/wire.rs` (`line::COLUMNS`), `core/view.rs` (`columns`, `pages`), `shell/Shelf.java` (`Look.columns`, `choose`, `columnsInForce`, `line`, `look`, `keep`), `shell/Settings.java` (the row "Columns") | `view.rs` test; core test T35 (`text_is_set_in_as_many_columns_as_the_reader_wants`); `LookTests`; `test.sh` T34 |
| R31, D37–D40, D42, D51–D53 | `shell/LookSheet.java`, `shell/Settings.java`, `shell/Sheets.java` (`look`, `settings`, `chosen`), `shell/Dialogs.java` (`choose`, `sure`), `shell/Shelf.java` (`Look.fresh`, `set`, `held`, `scrolled`, `scroll`, `thrown`, `look`, `step`), `shell/Parts.java` (`small`), `shell/Desk.java` (`view`), `core/wire.rs` (`choices`, `line::ALIGN`), `core/view.rs` (`SPACINGS`, `MARGINS`, `WIDEST_MARGIN`, `USUAL_MARGIN`, `ragged`, `settings`), `core/reading.rs` (`breaks`, `set_view`), `engine/session.rs` (`read_again`) | `view.rs` test (every step of the margins narrows the text); core test (`lines_end_as_the_reader_wants_in_the_chapter_in_view`); Java `LookTests`; `test.sh` T40, T41, T43, T18, T19; `test-old.sh` T38; pictures looked at |
| R32, D41 | `shell/Shelf.java` (`Look.volume`, `keysTurn`), `shell/Ambient.java` (`sounding`), `shell/ReaderActivity.java` (`onKeyDown`, `turns`, `onKeyUp`) | Java `LookTests`; `test.sh` T42. With music playing: not tested on a device |
| R33, D43, D44 | `engine/results.rs` (`Results`, `Place`), `core/reading.rs` (`list_places`, `look_on`, `go_to_place`, `find`), `core/telling.rs` (`list`, `text`), `core/wire.rs` (`ask::PLACES`, `ask::TO_PLACE`, `came::FOUND`, `list::FOUND`, `text::FOUND`), `shell/Places.java`, `shell/SearchBar.java` (`list`, `panel`, `found`), `shell/Desk.java` (`quiet`, `quietly`) | engine tests; the window's tests; core tests (`all_the_places_found_in_a_text_...`, `..._on_fixed_pages_...`); `test.sh` T44 |
| R36, D50 | `shell/Top.java`, `shell/Edges.java` (`take`, `camera`, `bars`), `shell/Newer.java` (`bars`), `shell/ReaderActivity.java` (`line`, `top`), `shell/PageView.java` (`head`, `lineFits`), `core/view.rs` (`settings`, `margin_bottom`), `core/wire.rs` (`line::FOOT`) | Java `TopTests`, `LookTests`; `view.rs` test; `test.sh` T48 |
| R35 | `shell/Settings.java`, `shell/Sheets.java` (`PRIVACY`), `docs/privacy.md` | `test.sh` T47 |
| R34, D45–D47 | `engine/paged.rs` (`select_word`, `extend_selection`, `draw_from`, `selection_ends`, `highlight_selection`, `highlight_at`, `link_at`), `core/pages.rs` (`select_word`, `select_from`, `select_to`, `selection_ends`, `highlight`, `tapped`), `core/reading.rs` (`do_it`, `tap`), `core/telling.rs` (`state`, `text`), `shell/PageView.java` (`onLongPress`, `under`, `aside`), `shell/ReaderActivity.java` (`from`) | engine tests (a held word, a selection taken by its ends, a highlight under a point); core test (`words_on_fixed_pages_are_selected_marked_and_followed`); `test.sh` T45, T46; `test-old.sh` (T46: a link, on Android 4.3) |
| N7, R30, D36 | `android/build.sh` (four processor types, `NDK_OLD`, both signatures, `--no-version-vectors`), `core/bridge.rs` (`dl_iterate_phdr`), `core/examples/draw.rs`, `shell/Newer.java`, `Edges`, `Handles`, `Ripples`, `Icon`, `IconPath`, `PathChooser`, `PathList`, `FileFolders`, `Parts` (`folders`), `AndroidManifest.xml`, `res/values` and `values-v21` | `OldTests`; `lint-old.sh`; `test-old.sh` T38 on the Android 4.3 emulator; `test.sh` on today's; the library for ARM of 32 bits was built and its needs checked against Android 4.3's, but not run (section 6) |
| N9, D35 | `engine/session/scroll.rs` (`scroll_distance`, `strip_window`), `core/reading.rs` (`ask::STRIP`, `travel`), `core/telling.rs` (`field::WINDOW`, `field::TRAVEL`), `shell/Strip.java`, `shell/PageView.java` (`carry`, `pump`, `rest`, `settleNow`, `strip`), `shell/Desk.java` (`strip`, `settle`, `paint(answer)`), `shell/State.java` | engine test (`pictures_of_the_strip_a_window_apart_show_it_without_a_seam`); core test (`the_core_says_where_a_picture_of_the_strip_belongs`); `StripTests`; `test.sh` T26, T36, T49; measured on a tablet (section 6) |
| D30 | `render/canvas.rs` (`PixelOrder`, `Canvas::new_as`), `engine/pageview.rs` (`order`), `core/reading.rs` (`paint_as`, `paint_note_as`), `core/bridge.rs` (`with_pixels`, `ANDROID`) | render test (a canvas in another order holds the same picture); engine test; core test (T31); the pictures of `test.sh` looked at |
| D31, D32 | `shell/AndroidManifest.xml`, `shell/ReaderActivity.java` (`onNewIntent`, `onStop`, `onStart`), `shell/Desk.java` (`rest`, `show`, its thread), `core/reading.rs` (`act`: `ask::REST`), `engine/session/scroll.rs` (`rest`), `engine/pageview.rs` (`forget_drawn`) | engine tests (a book put aside is as it was; pages let go are drawn again); `test.sh` T29, T30; D32 measured on a tablet only |
| N5 | no dependency but the SDK's own classes; `android/build.sh` | `core/tests/layers.rs`; the list of files in the APK |
| D18, D19 | `core/wire.rs` (`java`), `shell/Wire.java` | core tests (T22) |
| D22, D23 | `shell/Parts.java`, `shell/OpenBook.java`, `shell/Portraits.java`, `shell/Library.java`, `shell/Store.java`, `shell/Stage.java` | `core/tests/layers.rs` (T24); Java tests (T23) |

"By hand" means: done on the emulator through `adb`, and the screen looked at.

## 6. What was measured

On the emulators (Android 14, x86_64, on the build machine), 26 December 2026, after D28–D33.
`test.sh` passed its 74 checks on the phone and on the tablet (both run at once, so the times
are a little longer than those of one alone).

| Requirement | Assumed limit | Measured |
|---|---|---|
| N1 size | 5 MB | 1.87 MB (arm64-v8a), 1.97 MB (x86_64); 25 KB of it came with D33 (threads) |
| N9 scrolling cost | 5 ms of processor time a frame | On the customer's tablet: 4.3 ms a frame (7.4 s for 1723 frames), where it was 16 ms; see below. On the emulators a throw has 7 or 8 pictures painted, where it had 115 to 184 |
| N2 start | 1 s | From the screen to the first page: 80–90 ms (EPUB, PDF), 215–290 ms (a large FB2, DjVu); on the tablet 140–365 ms |
| N3 page | 50 ms | Text 2–3 ms (phone), 4–6 ms (tablet). PDF and DjVu, turning to the page that was drawn ahead: 2–3 ms (phone), 4–6 ms (tablet). Before D30 all of these were 3–5 ms and 5–10 ms |
| N4 memory | 100 MB | With an EPUB: 46 MB (phone), 53 MB (tablet). With a PDF scrolled, three or four drawn pages kept: 99 MB (phone), 150 MB (tablet), of which 1–4 MB is the book opened a second time (D33); behind another app 48 MB and 46 MB (D31) |
| N8 scrolling | Three frames between two pictures: 50 ms on the emulators, 33 ms on the customer's tablet | Emulators (60 pictures a second), a PDF drawn slowly over two pages: 36 ms (phone), 41 ms (tablet) at the longest, both run at once. On the customer's tablet (90 a second): 17 ms, and 24 ms when thrown; see below |

- **Scrolled text (R26):** a throw of the finger over a third of the book's page painted 115 to
  184 pictures on the phone, each in 5.4 ms at the median and 13 ms at the most: the text can
  follow the finger at every frame of the screen.
- **A fixed page that was not drawn ahead** - the first of a book, one gone to by the slider,
  a page behind the reader - takes as long as drawing it: 20–30 ms on the phone, up to 130 ms
  for the first, which is also measured for its margins.
- **The memory with a PDF is above the assumed limit on the tablet.** N4 was written for an
  EPUB; a PDF was not measured before D20. The drawn pages in view, the one drawn ahead and the
  one left behind are kept (D29), each as large as the screen and a little more (the cut
  margins are drawn too): about 11 MB each on the phone and 26 MB on the tablet emulator. That
  is what turning a page in 3 ms, and scrolling either way without a halt, costs. Behind
  another app they are let go (D31). It is an open point: the limit for a PDF is the customer's
  to give.
- **On a tablet with Android 13** (arm64, 1200 x 2000 pixels at
  up to 120 pictures a second, Snapdragon 680), 25 and 26 December 2026, by hand through `adb`, with
  books that were on it. This was the first run of the arm64 build.

  | | Before D29, D30, D32 | After |
  |---|---|---|
  | A picture of scrolled PDF pages, median / slowest, finger drawn slowly | 9.6 / 25 ms | 5.5 / 10.6 ms |
  | The same, thrown onwards | 9.4 / 12.8 ms | 5.2 / 7.8 ms |
  | The same, thrown back | 9.5 / 89 ms (a halt at each page) | 5.3 / 10.6 ms |
  | Frames of the screen, median / 9 of 10 (`gfxinfo`) | 13 / 17 ms | 9 / 10 ms |

  Those are the times of single pictures. The customer still saw the strip halt between
  pages, and the wait from one picture to the next showed it (the screen ran at 90 pictures
  a second, 11 ms apart, while this was measured; it can show 60 to 120):

  | The longest wait between two pictures | Before D33 | After |
  |---|---|---|
  | Finger drawn slowly over a page (six strokes) | 98–113 ms in four of six, once at each page | 15–17 ms |
  | Thrown, fast and fastest, both ways (six throws) | not measured | 15–24 ms |

  Scrolled text, 15 strokes of a third of the screen with their glides, 20.7 s in all (D35;
  the screen ran at 120 pictures a second):

  | Processor time | Before D35 | After |
  |---|---|---|
  | In all | 28.8 s | 7.4 s |
  | The worker that paints (pictures painted, 8-11 ms each) | 15.2 s (1765) | 0.3 s (26) |
  | The thread that draws frames | 10.1 s | 3.8 s |
  | The screen's own thread | 2.7 s | 2.3 s |
  | For a frame | 16 ms | 4.3 ms |
  | Frames that were late | 0.1% | 0.2% (3 of 1723) |

  Another reader measured there the same way, which shows text through the system's browser
  engine, used 7.6 to 13 s for the same strokes (8 to 11 ms a frame); it glides less far, so
  it draws fewer frames. Memory while the text moved: 134 MB, where it was 111-123 MB after
  scrolling before (three pictures are kept, and one is on its way). Pages that are pictures
  (a PDF, a DjVu) are still painted for every frame while they move: about 20 ms of processor
  time a frame when a tap glides to the next page. That is the next thing to do the same for.

  In 16 pictures of the screen taken while the pages were thrown at their fastest, none showed
  a page as paper: the thread that draws kept up. With the PDF scrolled the app held 165 MB
  there after D33 (157–166 MB before).

  A picture of scrolled text (an EPUB) takes 9.0–9.5 ms there, 15 ms at the most; with the
  screen's own work a frame takes 8 ms at the median, and none of 384 was late. Text is laid on
  the picture at every painting, pages of a PDF are copied: that is the difference, and what
  could be made quicker next. The first page of the EPUB was shown 54 ms after the screen was
  made, of a PDF of 400 pages 229 ms. Memory: 93 MB with the EPUB just opened and 124 MB after
  scrolling it (78 MB of that is the screen's: its buffers, and the page pictures as the
  graphics chip holds them); 157–166 MB with the PDF scrolled, 98 MB behind the home screen.
  Not tried there: the screen on its side, selecting, a DjVu. Scrolled text was not measured
  there before D30.
- **On Android 4.3** (an emulator of 4.3.1, x86, 800 x 1280, 1 GB; 26 December 2026, D36),
  `test-old.sh` passed its 24 checks. From the screen to the first page: 171 ms (EPUB), 277 ms
  (a large FB2), 182 ms (PDF), 244 ms (DjVu), with the modern emulator's test running beside
  it; 45 to 204 ms when it ran alone. Memory: 20 MB with a short book of text just opened,
  55 MB with an EPUB after scrolling, 36 MB with a PDF. The APKs: 1.67 MB for ARM of 32 bits,
  2.15 MB for x86 of 32 bits (1.88 MB and 1.99 MB for those of 64 bits, 17 KB more than before
  D36: the second signature and the new classes). **Not run:** the build for ARM of 32 bits,
  which is the one real devices of that time need - there is no ARM emulator here. It was
  built, and it needs no function that Android 4.3 lacks. Not tried on 4.3: a book handed
  over by another app as a `content://` address, the reader's own font, exporting notes,
  selecting and highlighting, a turned screen, Android 4.4 to 7.
- **The list of places (R33, D44)**, on the tablet emulator, 30 December 2026, by hand, one run
  each. From the start of the making to the complete list: 0.12 s for a colon in an EPUB of 25
  chapters (129 places), 0.08 s for a digit in a PDF of 62 pages (72 places), 1.2 s for a word
  in a large FB2 (246 steps, 11 places). The panel shows the complete list 0.11 to 0.13 s after
  it was made (EPUB, PDF), and 1.1 s (FB2). The longest single step, for which a page turn may
  have to wait: 2 ms in the books of text (5 ms for a comma, of which there are a thousand at
  once), 9 to 15 ms in the PDF. In the FB2 eight pages were turned
  while the list was being made, each painted in 4 to 11 ms as without it. In the EPUB and the
  PDF it was complete before a page could be turned. A DjVu (466 places of a digit, the
  emulator set to the size of a phone): complete 0.17 s after the panel was made. Not measured:
  a real device, a long PDF.
- **Marks on fixed pages** (30 December 2026, D45–D47). What a selection needs of a page is
  its text, read once and kept for the eight pages last used: for the PDF of the tests (62
  pages, 5050 pieces of text) reading it takes 0.39 ms a page at the middle and 1.4 ms at the
  most on the build machine; its links, asked at every tap, 0.06 ms at the most. Neither was
  measured on a device. Tried by hand: on the phone emulator a word held on a PDF and on a
  DjVu page (handles and tools were shown); on the emulator of Android 4.3 a word held on a
  PDF, the selection drawn out by each handle to where the finger went, a highlight made and
  kept when the book was opened again, its tools called by a tap, and a link followed
  (`test-old.sh` cannot hold a finger: this was by a script of touches). **Not tried:** a
  selection drawn over two pages on a device, a note written on a highlight of a PDF, pages
  made larger while words are selected, the customer's tablet.
- **With marks on pages, the list of places and the volume keys' switch together** (30
  December 2026): `test.sh` passed its 104 checks on the phone emulator and on the tablet
  emulator, `test-old.sh` its 28 on the emulator of Android 4.3, each alone on a quiet
  machine. The APK for ARM of 64 bits is 1,911,689 bytes, 20 KB more than before the three.
- **Built for a release** (31 December 2026, D48): with the notices of the crates in it the APK
  for ARM of 64 bits is 1,919,949 bytes (8 KB more). An unsigned APK built twice from the same
  files on the build machine is the same, byte for byte (the Rust library was not built anew
  between the two; another machine was not tried). The build with the toolchain taken from
  `PATH` was tried with the private toolchain put on it, not on F-Droid's server.
- **Two fingers spread on a page** are tried on the emulator by a touch screen made up for
  them (`uinput`, T50): the test tool's own pinch arrives as one event. Until that was done the
  picture in hand stayed stretched after the core had painted the larger pages, until the next
  touch: the pages were shown too large, and changed their size under the finger that began
  to move them. On a device they were not tried again.
- The memory with a large FB2 (74 MB before) was not measured again.

Built for size instead of speed (`opt-level = "s"`), the APK is 1.51 MB and a page takes about
twice as long. Speed was chosen. Catching a fault of the core instead of ending the app
(`panic = "unwind"`) costs 0.12 MB, and was chosen too.

Tests of the bridge and the composition root run on the build machine (`cargo test` in
`android/core`); the rest runs on the two emulators (`android/test.sh`).
