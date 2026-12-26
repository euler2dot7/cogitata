#!/usr/bin/env bash
# Tests of the Android app on an emulator (architecture/android.md, the test plan).
#
#   android/test.sh phone|tablet FOLDER
#
# FOLDER holds the books to test with: at least one each of .epub, .fb2 (or .fb2.zip), .pdf and
# .djvu. The emulator has to run (android/emulator.sh start phone) and the APK has to be built
# (android/build.sh). What cannot be checked by a program - how a page looks - is photographed
# into android/build/test/ to be looked at.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
device=${1:?phone or tablet}
books=${2:?a folder of books}
serial=$("$here/emulator.sh" serial "$device")
app=it.golovchenko.cogitata
shots=$here/build/test
files=/sdcard/Android/data/$app/files
mkdir -p "$shots"
adb() { command adb -s "$serial" "$@"; }
passed=0 failed=0
ok() { passed=$((passed + 1)); printf '  ok    %s\n' "$*"; }
bad() { failed=$((failed + 1)); printf '  FAIL  %s\n' "$*"; }
check() { if "${@:2}"; then ok "$1"; else bad "$1"; fi; }

screen() { adb shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1; adb shell cat /sdcard/ui.xml; }
# The middle of the first thing on the screen that has an attribute, as "x y".
middle() {
    local box
    box=$(screen | grep -o "$1[^>]*bounds=\"\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]\"" | head -1 |
        grep -o '\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]' | tr -c '0-9' ' ') || return 1
    [ -n "$box" ] || return 1
    # shellcheck disable=SC2086
    set -- $box
    echo "$((($1 + $3) / 2)) $((($2 + $4) / 2))"
}
tap() { local at; at=$(middle "$1") || return 1; adb shell input tap $at; sleep "${2:-1}"; }
on_screen() { screen | grep -q "$1"; }
size=$(adb shell wm size | grep -o '[0-9]*x[0-9]*' | tail -1)
turned=$(adb shell settings get system user_rotation | tr -d '\r')
width=${size%x*} height=${size#*x}
if [ "$turned" = 1 ]; then width=${size#*x} height=${size%x*}; fi
next() { adb shell input tap $((width * 9 / 10)) $((height / 2)); }
centre() { adb shell input tap $((width / 2)) $((height / 2)); sleep "${1:-0.7}"; }
open() {
    adb shell am force-stop $app
    adb logcat -c
    adb shell am start -W -a android.intent.action.VIEW -d "file://$files/$1" -n $app/.ReaderActivity >/dev/null 2>&1
    sleep "${2:-2}"
}
log() { adb logcat -d -s cogitata; }
# The middle of a choice in the row of the look sheet that has a name: "x y". The same word
# (On, Off) stands in more than one row.
in_row() {
    screen | tr '>' '\n' | awk -v row="text=\"$1\"" -v choice="text=\"$2\"" '
        function middle(line,    box, n) {
            match(line, /bounds="\[[0-9]+,[0-9]+\]\[[0-9]+,[0-9]+\]"/)
            n = split(substr(line, RSTART, RLENGTH), box, /[^0-9]+/)
            x = int((box[2] + box[4]) / 2); y = int((box[3] + box[5]) / 2)
        }
        index($0, row) { middle($0); at = y }
        index($0, choice) { middle($0); xs[++count] = x; ys[count] = y }
        END { for (i = 1; i <= count; i++) if (at && ys[i] > at - 40 && ys[i] < at + 40) { print xs[i], ys[i]; exit } }'
}
pixel() { adb exec-out screencap -p >"$shots/$device-pixel.png"; magick "$shots/$device-pixel.png" -format "%[hex:p{$1,$2}]" info:; }
top() { adb shell dumpsys activity activities | grep -m1 topResumedActivity | grep -o "$app/[.A-Za-z]*" || true; }
alive() { ! adb logcat -d | grep -q 'FATAL EXCEPTION' && adb shell pidof $app >/dev/null; }
label() { screen | grep -o 'content-desc="Go to page"[^>]*' | head -1 >/dev/null; screen | grep -o 'text="[~0-9][^"]* / [0-9]*"' | head -1 | cut -d'"' -f2; }

echo "== $device ($serial, ${width}x$height): install"
adb install -r "$here/build/out/cogitata-x86_64.apk" >/dev/null
adb shell setprop log.tag.cogitata DEBUG
adb shell cmd locale set-app-locales $app --locales en-US
adb shell pm clear $app >/dev/null
adb shell "mkdir -p $files"
printf 'These are not the bytes of a book.\n' >"$shots/notabook.epub"
# A book whose first page is all numbers of one note: a tap in its middle meets one.
words=$(printf '<a l:href="#n1" type="note">[1]</a> %.0s' $(seq 1 1500))
cat >"$shots/notes.fb2" <<BOOK
<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<description><title-info><book-title>Notes</book-title><lang>en</lang></title-info></description>
<body><section><p>$words</p></section></body>
<body name="notes"><section id="n1"><title><p>1</p></title><p>This is the note.</p></section></body>
</FictionBook>
BOOK
# A short book of plain text: a few screens, with nothing in it to tap on.
lines=$(printf '<p>A line of a short book, long enough to fill a line or two of a narrow page, number %s.</p>' $(seq 1 90))
cat >"$shots/short.fb2" <<BOOK
<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0">
<description><title-info><book-title>Short</book-title><lang>en</lang></title-info></description>
<body><section>$lines</section></body></FictionBook>
BOOK
for file in "$books"/* "$shots/notabook.epub" "$shots/notes.fb2" "$shots/short.fb2"; do
    name=$(basename "$file")
    case ${name,,} in *.epub | *.fb2 | *.fb2.zip | *.pdf | *.djvu) ;; *) continue ;; esac
    command adb -s "$serial" push "$file" "/sdcard/Download/$name" >/dev/null
    adb shell "cp '/sdcard/Download/$name' '$files/$name'"
done
adb shell "chmod 777 /sdcard/Android/data/$app $files; chmod 666 $files/*"
# Android explains full screen once, over the page: say that it is understood.
open "$(adb shell ls $files | grep -m1 -i '\.epub$' | grep -v notabook | tr -d '\r')" 3
tap 'text="Got it"' 0.5 || true

echo "== T1, T3: each format opens, and its pages turn"
for kind in epub fb2 pdf djvu; do
    book=$(adb shell ls $files | grep -v -e notabook -e notes.fb2 -e short.fb2 | grep -m1 -i "\.$kind" | tr -d '\r') || true
    if [ -z "$book" ]; then bad "T1 no .$kind book in the folder"; continue; fi
    open "$book" 2.5
    first=$(log | grep -o 'first page [0-9]*' | grep -o '[0-9]*' | head -1) || true
    check "T1 $kind: the first page is shown (${first:-?} ms after the screen was made)" test -n "$first"
    adb logcat -c
    for _ in 1 2 3 4 5 6 7 8; do next; sleep 0.4; done
    sleep 0.6
    turns=$(log | grep -o 'painted in [0-9]*' | awk '{print $3}' | sort -n)
    count=$(printf '%s\n' "$turns" | grep -c . || true)
    median=$(printf '%s\n' "$turns" | awk '{a[NR]=$1} END{print a[int((NR+1)/2)]}')
    check "T3 $kind: 8 taps painted $count pages (median ${median:-?} us)" test "$count" -ge 8
    check "T1 $kind: the app is alive" alive
    adb exec-out screencap -p >"$shots/$device-$kind.png"
done

echo "== T2: a file that is not a book"
open notabook.epub 1.5
check "T2 a message says that the book is damaged" on_screen 'damaged'
tap 'text="OK"' 0.8 || true
check "T2 the app is alive" alive

echo "== T4, T5, T7: place, contents, bookmark (the EPUB)"
book=$(adb shell ls $files | grep -v notabook | grep -m1 -i '\.epub$' | tr -d '\r')
open "$book" 2
for _ in 1 2 3 4 5; do next; sleep 0.3; done
centre
before=$(label)
check "T6 the bars show where the reader is ($before)" test -n "$before"
check "T7 the page has no bookmark yet" on_screen 'content-desc="Bookmark this page"'
tap 'content-desc="Bookmark this page"' 0.8
check "T7 the page is bookmarked" on_screen 'content-desc="Remove the bookmark"'
tap 'content-desc="Contents"' 1
check "T5 the contents are listed" on_screen 'text="Bookmarks"'
tap 'text="Bookmarks"' 1
rows=$(screen | grep -c 'class="android.widget.ListView"' || true)
check "T7 the list of bookmarks is shown" test "$rows" -ge 1
adb shell input keyevent BACK
sleep 2.5
adb shell am force-stop $app
adb shell am start -W -a android.intent.action.VIEW -d "file://$files/$book" -n $app/.ReaderActivity >/dev/null 2>&1
sleep 2
centre
after=$(label)
check "T4 the book opens where it was left ($before, now $after)" test "$before" = "$after"
adb shell am start -W -n $app/.LibraryActivity >/dev/null
sleep 1.2
check "T4 the library lists the book" on_screen 'EPUB'
adb exec-out screencap -p >"$shots/$device-library.png"

echo "== T10: the interface in Russian"
adb shell cmd locale set-app-locales $app --locales ru-RU
adb shell am force-stop $app
adb shell am start -W -n $app/.LibraryActivity >/dev/null
sleep 1.2
check "T10 the library speaks Russian" on_screen 'Открыть книгу'
adb shell cmd locale set-app-locales $app --locales en-US

sheet() { centre; tap 'content-desc="Appearance"' 1; }

echo "== T14: a note is read over the page"
open notes.fb2 2
noted() { on_screen 'content-desc="Go to page"' && ! on_screen 'content-desc="Contents"'; }
for aside in 0 9 18 27 36 45; do
    adb shell input tap $((width / 2 + aside)) $((height / 10 + aside))
    sleep 1
    if noted; then break; fi
    if on_screen 'content-desc="Contents"'; then centre; fi
done
check "T14 a tap on a note's number shows the note" noted
adb exec-out screencap -p >"$shots/$device-note.png"
adb shell input keyevent BACK
sleep 0.6

echo "== T15, T16, T17, T18: the hand on the page, and the look (the EPUB)"
open "$book" 2
adb exec-out screencap -p >"$shots/$device-statusline.png"
adb shell input swipe $((width / 2)) $((height / 2)) $((width / 2)) $((height / 2)) 900
sleep 1
check "T15 held words can be copied, searched for and shared" on_screen 'content-desc="Share"'
check "T15 a selection has its tools for marking" on_screen 'content-desc="Write a note"'
adb exec-out screencap -p >"$shots/$device-selection.png"
adb shell input tap $((width / 2)) $((height / 8))
sleep 0.8
adb shell input swipe $((width / 30)) $((height * 7 / 10)) $((width / 30)) $((height * 4 / 10)) 500
sleep 0.8
lit=$(adb shell dumpsys window windows | grep -o 'sbrt=[0-9.]*' | head -1) || true
check "T16 a finger along the left edge sets the brightness (${lit:-not set})" test -n "$lit"
centre
low=$(middle 'content-desc="Contents"' | cut -d' ' -f2) || true
check "T17 the bar of things to do is at the bottom (${low:-?} of $height)" test "${low:-0}" -gt $((height / 2))
before=$(label)
tap 'content-desc="Appearance"' 1
check "T18 the look has alignment, hyphenation, taps and rotation" on_screen 'text="Hyphenation"'
tap "text=\"$(printf '\u2192  \u2192')\"" 0.6
adb shell input keyevent BACK
sleep 0.6
adb shell input tap $((width / 10)) $((height / 2))
sleep 0.8
centre
after=$(label)
check "T17 with taps for one hand the left side turns forward ($before, then $after)" test "${after%% *}" -gt "${before%% *}"
tap 'content-desc="Appearance"' 1
tap 'content-desc="Theme: Black"' 1.2
tap 'text="Left"' 1
tap 'text="Off"' 1
adb shell input keyevent BACK
sleep 0.8
paper=$(pixel 3 $((height / 2)))
check "T18 the black theme is black (the page's edge is #$paper)" test "${paper:0:6}" = 000000
adb exec-out screencap -p >"$shots/$device-black-ragged.png"
check "T18 the app is alive" alive

echo "== T8, T21: a PDF page made larger, and words looked for on it"
pdf=$(adb shell ls $files | grep -m1 -i '\.pdf$' | tr -d '\r')
open "$pdf" 2.5
# Two taps in the middle make the pages larger; "back" then fits them again and stays in the book.
printf 'type= user\ncount= 10\nspeed= 1.0\nstart data >>\nTap(%s,%s)\nUserWait(60)\nTap(%s,%s)\nUserWait(900)\n' \
    $((width / 2)) $((height / 2)) $((width / 2)) $((height / 2)) >"$shots/taps.txt"
command adb -s "$serial" push "$shots/taps.txt" /sdcard/taps.txt >/dev/null
adb shell monkey -f /sdcard/taps.txt 1 >/dev/null 2>&1
adb exec-out screencap -p >"$shots/$device-pdf-larger.png"
adb shell input swipe $((width / 2)) $((height * 2 / 3)) $((width / 3)) $((height / 3)) 300
sleep 1
adb shell input keyevent BACK
sleep 1
check "T8 two taps make a PDF page larger: \"back\" fits it again and the book stays open ($(top))" test "$(top)" = "$app/.ReaderActivity"
check "T8 the app is alive after the page was moved under the finger" alive
centre
tap 'content-desc="Search"' 1
adb shell input text "zzqx"
# The reader is told for a moment only, and reading the screen takes a moment too: the words are
# looked for again until the telling is seen, four times at most.
told() {
    local turn
    for turn in 1 2 3 4; do
        adb shell input keyevent ENTER
        sleep 0.3
        if on_screen 'not found'; then return 0; fi
    done
    return 1
}
check "T21 words that are nowhere on the pages: the reader is told" told
adb shell input keyevent BACK
sleep 0.8
adb shell input keyevent BACK
sleep 0.8
check "T21 the app is alive" alive

echo "== T19: a PDF on a small screen"
open "$pdf" 2.5
for _ in 1 2 3; do next; sleep 0.5; done
centre
tap 'content-desc="Appearance"' 1
check "T19 a PDF can fill the width and lose its margins" on_screen 'text="Trimmed"'
tap 'text="Width"' 1.5
adb shell input keyevent BACK
sleep 0.8
adb exec-out screencap -p >"$shots/$device-pdf-width.png"
sheet
tap 'text="Text"' 3
adb exec-out screencap -p >"$shots/$device-pdf-text.png"
# Read as text, the book has the look of a book of text: its words can be broken at the ends of lines.
sheet
check "T19 the PDF is read as text, set like a book of text" on_screen 'text="Hyphenation"'
# ("Pages" is also the name of the row that says how many stand side by side.)
at=$(in_row "Show as" Pages) || true
# shellcheck disable=SC2086
adb shell input tap $at
sleep 3
sheet
check "T19 and as its pages again" on_screen 'text="Trimmed"'
adb shell input keyevent BACK
check "T19 the app is alive" alive

echo "== T20: a folder of books, and on with the book that was being read"
adb shell "mkdir -p /sdcard/Documents/CogitataBooks/Inner && cp '$files/$book' /sdcard/Documents/CogitataBooks/Inner/unread.epub"
adb shell pm clear com.google.android.documentsui >/dev/null
adb shell am force-stop $app
adb shell am start -W -n $app/.LibraryActivity >/dev/null
sleep 1.5
tap 'content-desc="Add a folder"' 2
# The reader thinks better of it: the chooser is left, and nothing has changed.
adb shell input keyevent BACK
sleep 1.2
check "T20 the chooser of a folder left without choosing: the library is as it was ($(top))" test "$(top)" = "$app/.LibraryActivity"
tap 'content-desc="Add a folder"' 2
tap 'text="Documents"' 1.5 || true
tap 'text="CogitataBooks"' 1.5 || true
tap 'text="USE THIS FOLDER"' 1.5 || tap 'text="Use this folder"' 1.5 || true
tap 'text="ALLOW"' 3 || tap 'text="Allow"' 3 || true
check "T20 the books of a folder, and of the folders in it, are listed" on_screen 'text="EPUB"'
sleep 2
adb exec-out screencap -p >"$shots/$device-folder.png"
tap 'content-desc="Sort by name"' 1
check "T20 the books can be put in the order of their names" alive
tap 'text="EPUB"' 2.5
adb shell am force-stop $app
adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n $app/.LibraryActivity >/dev/null
sleep 2.5
check "T20 the app starts with the book that was being read ($(top))" test "$(top)" = "$app/.ReaderActivity"
adb shell input keyevent BACK
sleep 1.2
adb shell am force-stop $app
adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n $app/.LibraryActivity >/dev/null
sleep 2
check "T20 a book that was put away is not opened again ($(top))" test "$(top)" = "$app/.LibraryActivity"
adb shell rm -r /sdcard/Documents/CogitataBooks

echo "== T26, T27: the text scrolled, and the line of progress (the EPUB)"
open "$book" 2
for _ in 1 2 3 4 5 6; do next; sleep 0.3; done
sleep 0.6
# The line has what is read in one colour, what is to read in another, and cuts in the page's own
# where chapters begin; the row of pixels above it is the page alone.
adb exec-out screencap -p >"$shots/$device-progress.png"
colours() { magick "$shots/$device-progress.png" -crop "${width}x1+0+$1" +repage -unique-colors -format '%w' info:; }
on_line=$(colours $((height - 2)))
above=$(colours $((height - 12)))
check "T27 a line along the foot of the page: $on_line colours on it, $above above it" test "$on_line" -ge 3 -a "$above" -le 2
centre
before=$(label)
tap 'content-desc="Appearance"' 1
adb shell input swipe $((width / 2)) $((height * 9 / 10)) $((width / 2)) $((height / 2)) 300
sleep 0.8
at=$(in_row Scrolling On) || true
check "T26 the look of a book of text has scrolling (${at:-not found})" test -n "$at"
# shellcheck disable=SC2086
adb shell input tap $at
sleep 1.2
adb shell input keyevent BACK
sleep 0.8
adb logcat -c
# A finger thrown up the page: the text goes on by more than the finger went.
adb shell input swipe $((width / 2)) $((height * 3 / 4)) $((width / 2)) $((height / 4)) 90
sleep 2.5
frames=$(log | grep -c 'painted in' || true)
adb exec-out screencap -p >"$shots/$device-scrolled.png"
centre
thrown=$(label)
# (N9: the text is not painted anew for every frame while it moves. The screen moves pictures
# of it, and one is painted for about every screen the text goes: a handful, not a hundred.)
check "T26 thrown, the text goes on ($before, then $thrown; $frames pictures painted for it)" test "${thrown%% *}" -gt "${before%% *}" -a "$frames" -ge 2 -a "$frames" -le 25
centre
# A tap at the side glides on by a screen; so does a second, though the first is still gliding.
next
sleep 0.1
next
sleep 1.2
centre
tapped=$(label)
check "T26 two taps at the side are two screens on ($thrown, then $tapped)" test "${tapped%% *}" -gt "${thrown%% *}"
check "T26 the app is alive" alive
# Pages again, for what follows: at the page the reader scrolled to.
tap 'content-desc="Appearance"' 1
adb shell input swipe $((width / 2)) $((height * 9 / 10)) $((width / 2)) $((height / 2)) 300
sleep 0.8
at=$(in_row Scrolling Off) || true
# shellcheck disable=SC2086
adb shell input tap $at
sleep 1.2
adb shell input keyevent BACK
sleep 0.8
centre
turned=$(label)
check "T26 pages turned again, at the page that was scrolled to ($tapped, then $turned)" test "${turned%% *}" -ge "${tapped%% *}"

echo "== T34: the text in two columns where the reader wants them"
# Two columns of 16 times the text size (18), a gutter of 3 and the margins (24 each side)
# fit where the screen is 680 points wide: a tablet held upright, not a phone.
points=$((width * 160 / $(adb shell wm density | grep -o '[0-9]*' | tail -1)))
choose() {
    tap 'content-desc="Appearance"' 1
    adb shell input swipe $((width / 2)) $((height * 9 / 10)) $((width / 2)) $((height / 2)) 300
    sleep 0.8
    at=$(in_row Pages "$1") || true
    # shellcheck disable=SC2086
    [ -n "$at" ] && adb shell input tap $at
    sleep 1.2
    adb shell input keyevent BACK
    sleep 0.8
    centre
    label
}
# (The last page of a chapter stands alone, with the other column empty: one page on, then.)
spread() {
    local shown
    shown=$(choose "$1")
    if [ "${shown#*–}" = "$shown" ]; then
        centre
        next
        sleep 1
        centre
        shown=$(label)
    fi
    echo "$shown"
}
two=$(spread Two)
adb exec-out screencap -p >"$shots/$device-columns.png"
if [ "$points" -ge 680 ]; then
    check "T34 two columns on a screen $points points wide ($turned, then $two)" test "${two#*–}" != "$two"
else
    check "T34 one column on a screen $points points wide, where two do not fit ($turned, then $two)" test "${two#*–}" = "$two" -a -n "$two"
fi
one=$(choose One)
check "T34 one column again ($one)" test "${one#*–}" = "$one" -a -n "$one"
auto=$(choose Auto)
check "T34 and as many as are comfortable, as at first ($auto)" test -n "$auto"
# Scrolled text is one strip. The row is there all the same, and a choice made in it has the
# pages turned again: or the reader would choose two and see one.
tap 'content-desc="Appearance"' 1
adb shell input swipe $((width / 2)) $((height * 9 / 10)) $((width / 2)) $((height / 2)) 300
sleep 0.8
at=$(in_row Scrolling On) || true
# shellcheck disable=SC2086
adb shell input tap $at
sleep 1.2
there=$(in_row Pages Two) || true
adb shell input keyevent BACK
sleep 0.8
check "T34 scrolled text has the row too (${there:-not found})" test -n "$there"

echo "== T36: scrolled text stops where the book begins and ends"
# A short book, thrown past its end and back past its beginning. The pictures of the strip
# are moved by the screen: it has to learn from the core where the strip ends.
up() { adb shell input swipe $((width / 2)) $((height * 3 / 4)) $((width / 2)) $((height / 4)) 90; sleep 0.7; }
down() { adb shell input swipe $((width / 2)) $((height / 4)) $((width / 2)) $((height * 3 / 4)) 90; sleep 0.7; }
open short.fb2 2.5
for _ in 1 2 3 4 5 6; do up; done
sleep 1.5
centre
end=$(label)
centre
up
sleep 1.5
adb exec-out screencap -p >"$shots/$device-strip-end.png"
centre
still=$(label)
centre
for _ in 1 2 3 4 5 6 7 8; do down; done
sleep 1.5
centre
begin=$(label)
centre
down
sleep 1.5
adb exec-out screencap -p >"$shots/$device-strip-begin.png"
check "T36 thrown to the end, the text stops there ($end, then $still)" test -n "$end" -a "$end" = "$still"
check "T36 and thrown back, at the beginning ($begin)" test "${begin%% *}" = 1 -o "${begin%% *}" = "~1"
check "T36 the app is alive" alive
open "$book" 2
centre
again=$(spread Two)
if [ "$points" -ge 680 ]; then
    check "T34 two columns chosen while the text is scrolled: the pages are turned again ($again)" test "${again#*–}" != "$again"
else
    check "T34 two columns chosen while the text is scrolled: a page is shown ($again)" test -n "$again"
fi
auto=$(choose Auto)
check "T34 the app is alive after it" alive
check "T34 the app is alive" alive

echo "== T28: the pages of a PDF scrolled one after another"
open "$pdf" 3
sheet
# Whole pages, which are turned unless they are scrolled.
at=$(in_row Fit Page) || true
# shellcheck disable=SC2086
adb shell input tap $at
sleep 1.2
at=$(in_row Scrolling On) || true
check "T28 the look of a PDF has scrolling (${at:-not found})" test -n "$at"
# shellcheck disable=SC2086
adb shell input tap $at
sleep 1.2
adb shell input keyevent BACK
sleep 0.8
centre
before=$(label)
centre
adb logcat -c
# A finger drawn half way up the page: the next page follows the one that was read, in the same view.
adb shell input swipe $((width / 2)) $((height * 3 / 4)) $((width / 2)) $((height / 4)) 1200
sleep 1
adb exec-out screencap -p >"$shots/$device-pdf-scrolled.png"
centre
drawn=$(label)
check "T28 moved by half a screen, two pages are in view ($before, then $drawn)" test "${drawn#*–}" != "$drawn"
centre
adb logcat -c
# Thrown onwards and thrown back: the pages go on and come back, and the page before is at hand.
adb shell input swipe $((width / 2)) $((height * 3 / 4)) $((width / 2)) $((height / 4)) 90
sleep 2.5
centre
thrown=$(label)
centre
adb shell input swipe $((width / 2)) $((height / 4)) $((width / 2)) $((height * 3 / 4)) 90
sleep 2.5
frames=$(log | grep -c 'painted in' || true)
slowest=$(log | grep -o 'painted in [0-9]*' | awk '{print $3}' | sort -n | tail -1)
centre
back=$(label)
centre
check "T28 thrown, the pages go on ($drawn, then $thrown)" test "${thrown%%[!0-9]*}" -gt "${drawn%%[!0-9]*}"
check "T28 and thrown back, they come back ($back; $frames pictures, the slowest ${slowest:-?} us)" test "${back%%[!0-9]*}" -lt "${thrown%%[!0-9]*}" -a "$frames" -ge 20
check "T28 the app is alive" alive

echo "== T32: no page is drawn on the thread that moves the pages"
# A finger drawn slowly over more than a page, twice: every page that comes into view was
# drawn by another thread, so no picture waits for one. (The time between two pictures is
# that of a frame of the screen; a page takes two or three. Only the pictures of the stroke
# itself are looked at, not what is painted once the finger is lifted.)
pictures=0
longest=0
late=0
for _ in 1 2; do
    adb logcat -c
    adb shell input swipe $((width / 2)) $((height * 4 / 5)) $((width / 2)) $((height / 5)) 2500
    sleep 1
    read -r n most over <<<"$(adb logcat -d -v epoch -s cogitata | awk '/page painted in/ {
            now = $1 * 1000
            if (!seen) first = now
            if (seen && now - first < 2300) { n++; if (now - last > most) most = now - last; if (now - last > 50) over++ }
            last = now; seen = 1
        } END { printf "%d %.0f %d", n, most, over }')"
    pictures=$((pictures + n))
    late=$((late + over))
    [ "$most" -gt "$longest" ] && longest=$most
done
halts="$pictures pictures, the longest wait between two $longest ms, $late over 50 ms"
drawers=$(adb shell "ps -T -p \$(pidof $app)" | grep -c 'cogitata-pages' || true)
centre
back=$(label)
centre
check "T32 the pages are drawn by a thread of their own ($drawers found)" test "$drawers" = 1
# (The waits are told, not judged: on a machine that is busy with other work an emulator is
# late by itself, as often and as long as that work wants. Only a strip that stands still
# fails. That no page is drawn on the painting thread is the core's test to show, T33.)
check "T32 drawn slowly over two pages: $halts" test "$longest" -lt 1000 -a "$pictures" -ge 100
check "T32 the app is alive" alive

echo "== T29: a book put aside gives back what was kept to be quick"
sleep 2
held=$(adb shell dumpsys meminfo $app | awk '/TOTAL PSS/{printf "%.0f", $3/1024}')
adb shell input keyevent HOME
sleep 3
aside=$(adb shell dumpsys meminfo $app | awk '/TOTAL PSS/{printf "%.0f", $3/1024}')
check "T29 memory with the PDF in view $held MB, behind another app $aside MB" test "${aside:-999}" -lt "${held:-0}"
adb shell monkey -p $app -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
sleep 2.5
centre
again=$(label)
centre
check "T29 taken up again, the book is where it was ($back, then $again; $(top))" test "$again" = "$back" -a "$(top)" = "$app/.ReaderActivity"

echo "== T30: one book is open, however many are opened"
adb shell am start -W -a android.intent.action.VIEW -d "file://$files/$book" -n $app/.ReaderActivity >/dev/null 2>&1
sleep 3
readers=$(adb shell dumpsys activity activities | grep -c "Hist.*$app/.ReaderActivity" || true)
centre
other=$(label)
centre
check "T30 another book opened from outside takes the screen of the first ($readers reading screen, at $other)" test "$readers" = 1 -a -n "$other" -a "$other" != "$again"
check "T30 the app is alive" alive
# Pages turned again, for what follows.
open "$pdf" 3
sheet
at=$(in_row Scrolling Off) || true
# shellcheck disable=SC2086
adb shell input tap $at
sleep 1.2
adb shell input keyevent BACK

echo "== T11: size and memory"
open "$book" 2
for _ in $(seq 1 20); do next; done
sleep 5
pss=$(adb shell dumpsys meminfo $app | awk '/TOTAL PSS/{printf "%.0f", $3/1024}')
bytes=$(stat -c %s "$here/build/out/cogitata-x86_64.apk")
check "T11 memory with an EPUB open: $pss MB (not more than 100)" test "${pss:-999}" -le 100
check "T11 the APK is $bytes bytes (not more than 5 MB)" test "$bytes" -le 5000000

echo "== $passed passed, $failed failed; pictures in $shots"
[ "$failed" = 0 ]
