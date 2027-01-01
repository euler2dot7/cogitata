#!/usr/bin/env bash
# Tests of the Android app on the oldest system it is built for: Android 4.3
# (architecture/android.md, T38).
#
#   android/test-old.sh FOLDER
#
# FOLDER holds the books to test with: one each of .epub, .fb2 (or .fb2.zip), .pdf and .djvu.
# The emulator has to run (android/emulator.sh start old) and the APK has to be built
# (android/build.sh). That system has no chooser of files or folders, so the app's own is
# tried here; and its tools know less than today's (no stroke of a given time, no picture of
# the screen straight to this machine), so this is a script of its own beside test.sh.
# What a program cannot check - how a page looks - is photographed into android/build/test/.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
books=${1:?a folder of books}
serial=$("$here/emulator.sh" serial old)
app=it.golovchenko.cogitata
shots=$here/build/test
mkdir -p "$shots"
adb() { command adb -s "$serial" "$@"; }
passed=0 failed=0
ok() { passed=$((passed + 1)); printf '  ok    %s\n' "$*"; }
bad() { failed=$((failed + 1)); printf '  FAIL  %s\n' "$*"; }
check() { if "${@:2}"; then ok "$1"; else bad "$1"; fi; }

size=$(adb shell wm size | grep -o '[0-9]*x[0-9]*' | tail -1)
width=${size%x*} height=${size#*x}
# Everything on the screen that has words or a name: "words|name|[x,y][x,y]".
screen() {
    adb shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1
    adb shell cat /sdcard/ui.xml | tr -d '\r' | tr '>' '\n' |
        grep -o 'text="[^"]*"[^>]*content-desc="[^"]*"[^>]*bounds="[^"]*"' |
        sed -E 's/text="([^"]*)".*content-desc="([^"]*)".*bounds="([^"]*)"/\1|\2|\3/' | grep -v '^||' || true
}
middle() {
    grep -o '\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]' | head -1 | tr -c '0-9' ' ' |
        awk '{ print int(($1 + $3) / 2), int(($2 + $4) / 2) }'
}
# Tap the first thing whose line has these words.
tap() {
    local at
    at=$(screen | grep -F -- "$1" | middle) || true
    [ -n "$at" ] || return 1
    # shellcheck disable=SC2086
    adb shell input tap $at
    sleep "${2:-1.5}"
}
on_screen() { screen | grep -qF -- "$1"; }
shot() {
    adb shell screencap -p /sdcard/shot.png >/dev/null
    adb pull /sdcard/shot.png "$shots/old-$1.png" >/dev/null 2>&1
}
centre() { adb shell input tap $((width / 2)) $((height / 2)); sleep "${1:-0.8}"; }
next() { adb shell input tap $((width * 9 / 10)) $((height / 2)); sleep 0.7; }
label() { screen | grep '|Go to page|' | cut -d'|' -f1; }
# Faults of the app, not of the tools: a test tool of this system falls over words it
# cannot type, in a process of its own.
faults() {
    adb logcat -d | tr -d '\r' |
        grep -E 'FATAL EXCEPTION: |VerifyError|rejected class|NoSuchMethodError|NoClassDefFoundError|UnsatisfiedLinkError' || true
}
# The log is emptied to time things; what it held of faults is kept for the end.
seen=
clear_log() {
    seen="$seen$(faults)"
    adb logcat -c
}
alive() { [ -z "$(faults)" ] && adb shell ps | grep -q "$app"; }
top() { adb shell dumpsys activity | tr -d '\r' | grep -m1 mFocusedActivity | grep -o "$app/[.A-Za-z]*" || true; }
open() {
    adb shell am force-stop $app
    adb shell am start -W -a android.intent.action.VIEW -d "file:///sdcard/Books/$1" -n $app/.ReaderActivity >/dev/null 2>&1
    sleep "${2:-3}"
}
release=$(adb shell getprop ro.build.version.release | tr -d '\r')
echo "== old ($serial, Android $release, ${width}x$height): install"
adb install -r "$here/build/out/cogitata-x86.apk" >/dev/null 2>&1
adb shell pm clear $app >/dev/null
# What the system said of itself while it started is not the app's: the log begins here.
adb logcat -c
adb shell setprop log.tag.cogitata DEBUG
adb shell "rm -r /sdcard/Books /sdcard/Documents" >/dev/null 2>&1 || true
adb shell mkdir /sdcard/Books
# A short book in English: this system's tools type no other letters, and words are looked for in it.
lines=$(printf '<p>A line of a short book about a remarkable whale, long enough to fill a line or two, number %s.</p>' $(seq 1 400))
cat >"$shots/short.fb2" <<BOOK
<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0">
<description><title-info><book-title>Short</book-title><lang>en</lang></title-info></description>
<body><section>$lines</section></body></FictionBook>
BOOK
for file in "$books"/* "$shots/short.fb2"; do
    name=$(basename "$file")
    case ${name,,} in *.epub | *.fb2 | *.fb2.zip | *.pdf | *.djvu) ;; *) continue ;; esac
    adb push "$file" "/sdcard/Books/$name" >/dev/null 2>&1
done
clear_log
check "T38 the app is installed on Android $release" test -n "$(adb shell pm path $app | tr -d '\r')"

echo "== T38: the list of books, and the chooser of our own"
adb shell am start -W -n $app/.LibraryActivity >/dev/null 2>&1
sleep 2.5
check "T38 the list of books is shown" on_screen 'Open a book'
shot library-empty
tap '|Add a folder|' 2 || true
check "T38 a folder is chosen in the app's own chooser, which shows the storage" on_screen 'Up||'
tap 'Books||' 1.5 || true
check "T38 the folder's books are shown in it" on_screen 'short.fb2'
shot chooser
tap 'Add a folder||' 5 || true
listed=$(screen | grep -c -E '^(EPUB|FB2|PDF|DjVu)' || true)
check "T38 the books of the folder are listed ($listed)" test "$listed" -ge 5
sleep 4
shot library
check "T38 a book is opened from the list" tap 'Short||' 3
centre
first=$(label)
check "T38 its page is shown, and the bars with what they are for ($first)" test -n "$first" -a "$(screen | grep -c -E '\|(Contents|Search|Appearance)\|')" = 3
shot bars
adb shell input keyevent 4
sleep 1

echo "== T38: every format"
for kind in epub fb2 pdf djvu; do
    book=$(adb shell ls /sdcard/Books | tr -d '\r' | grep -v short.fb2 | grep -m1 -i "\.$kind" || true)
    clear_log
    open "$book" 4
    ms=$(adb logcat -d -s cogitata | grep -o 'first page [0-9]* ms' | head -1 || true)
    centre
    one=$(label)
    centre
    next
    next
    sleep 1
    centre
    two=$(label)
    centre
    shot "$kind"
    check "T38 $kind: opened ($ms), and two taps turn the page ($one, then $two)" test -n "$one" -a "$one" != "$two"
    check "T38 $kind: the app is alive" alive
done

echo "== T38: the look, scrolling, a bookmark, words looked for"
open short.fb2 3
centre
tap '|Appearance|' 1.5 || true
check "T38 the look sheet is shown" on_screen 'Text size'
shot look
tap 'Theme: Sepia' 1.5 || true
tap 'All settings' 1.5 || true
check "T38 the screen of all settings is shown" on_screen 'Volume keys turn pages'
shot settings
# (What is read is scrolled at first: the row is there, and is left as it is.)
check "T38 the settings have the row of scrolling" on_screen 'Scrolling'
adb shell input keyevent 4
sleep 1
paper=$(adb shell screencap -p /sdcard/shot.png >/dev/null; adb pull /sdcard/shot.png "$shots/old-sepia.png" >/dev/null 2>&1; magick "$shots/old-sepia.png" -format '%[hex:p{20,200}]' info:)
check "T38 the theme chosen is the page's paper ($paper)" test "${paper:0:6}" != FBFAF7 -a "${paper:0:6}" != FFFFFF
centre
before=$(label)
centre
clear_log
# (This system's tool draws a stroke at once, without a time: it is a throw.)
for _ in 1 2 3; do adb shell input swipe $((width / 2)) $((height * 3 / 4)) $((width / 2)) $((height / 4)); sleep 1.2; done
sleep 1.5
pictures=$(adb logcat -d -s cogitata | grep -c 'painted in' || true)
centre
after=$(label)
check "T38 scrolled, the text moves under the finger ($before, then $after; $pictures pictures painted for three strokes)" test "${after%% *}" -gt "${before%% *}" -a "$pictures" -le 30
tap '|Bookmark this page|' 1.2 || true
check "T38 a bookmark is set" on_screen '|Remove the bookmark|'
# Words that are nowhere: the reader is told so. Then a word that is on every page: nothing
# is told. (The notice shows for a moment only: it is looked for at once, a few times.)
missed() {
    local turn
    for turn in 1 2 3 4; do
        adb shell input keyevent 66
        sleep 0.3
        if screen | grep -q -i 'not found'; then return 0; fi
    done
    return 1
}
tap '|Search|' 1.5 || true
adb shell input text zzqx
check "T38 words that are nowhere in the book: the reader is told" missed
sleep 3
for _ in 1 2 3 4; do adb shell input keyevent 67; done
adb shell input text whale
shot search
found() { ! missed; }
check "T38 words that are there are found: nothing says they were not" found
check "T38 the app is alive" alive
adb shell input keyevent 4
sleep 0.8
adb shell input keyevent 4
sleep 0.8

echo "== T38: away and back; what it costs"
open short.fb2 3
adb shell input keyevent 3
sleep 2
was=$(adb shell ps | tr -d '\r' | awk -v app="$app" '$NF == app { print $2 }')
# (As the reader comes back: by the app's sign, which brings what was open to the front.)
adb shell monkey -p $app -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1 || true
sleep 2.5
now=$(adb shell ps | tr -d '\r' | awk -v app="$app" '$NF == app { print $2 }')
check "T38 behind the home screen and back, the book is open and the app is the same one ($(top), process $was then $now)" test "$(top)" = "$app/.ReaderActivity" -a -n "$was" -a "$was" = "$now"
text_mb=$(adb shell dumpsys meminfo $app | tr -d '\r' | awk '$1 == "TOTAL" { printf "%.0f", $2 / 1024; exit }')
pdf=$(adb shell ls /sdcard/Books | tr -d '\r' | grep -m1 -i '\.pdf' || true)
open "$pdf" 4
for _ in 1 2 3 4 5; do next; done
sleep 3
pdf_mb=$(adb shell dumpsys meminfo $app | tr -d '\r' | awk '$1 == "TOTAL" { printf "%.0f", $2 / 1024; exit }')
check "T38 memory with a book of text $text_mb MB, with a PDF $pdf_mb MB (not more than 100)" test "${text_mb:-999}" -le 100 -a "${pdf_mb:-999}" -le 100
# The third page of this PDF is its own contents, and every line of it a link: a tap on one
# leads to its page, and "back" leads back. (Words are held and marked in the test of the
# newer systems: this system's tool cannot hold a finger.)
centre
tap '|Go to page|' 1.5 || true
adb shell input text 3
tap 'OK||' 2 || true
contents=$(label)
centre
linked=$contents
for part in 9 10 11 12 13 14 16; do
    adb shell input tap $((width * 3 / 8)) $((height * part / 100))
    sleep 2
    # Between two lines the tap is in the middle of the screen, and calls the bars: put away again.
    if on_screen '|Go to page|'; then centre; continue; fi
    centre 1
    linked=$(label)
    centre
    break
done
check "T46 a tap on a line of the contents of a PDF leads to its page ($contents, then $linked)" test -n "$contents" -a -n "$linked" -a "$linked" != "$contents"
adb shell input keyevent 4
sleep 2
centre 1
returned=$(label)
check "T46 \"back\" leads back from it ($returned)" test "$returned" = "$contents"
seen="$seen$(faults)"
check "T38 no fault in the log, from the first screen on ($(echo "$seen" | head -1 | cut -c1-150))" test -z "$seen"

echo "== $passed passed, $failed failed; pictures in $shots (old-*.png)"
[ "$failed" = 0 ]
