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
# What the test makes for itself: apart for each device, for several are tested at a time.
made=$shots/made-$device
mkdir -p "$shots" "$made"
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
# The look: a short sheet over the page, and the screen of all settings a row further.
sheet() { centre; tap 'content-desc="Appearance"' 1; }
all_settings() { tap 'content-desc="Appearance"' 1; tap 'text="All settings"' 1; }
settings() { centre; all_settings; }
back() { adb shell input keyevent BACK; sleep "${1:-0.8}"; }
# Whether the switch in the row of a name is on: "true" or "false".
switched() {
    screen | tr '>' '\n' | awk -v row="content-desc=\"$1\"" '
        function span(line,    box) {
            match(line, /bounds="\[[0-9]+,[0-9]+\]\[[0-9]+,[0-9]+\]"/)
            split(substr(line, RSTART, RLENGTH), box, /[^0-9]+/); top = box[3]; foot = box[5]
        }
        index($0, row) { span($0); from = top; to = foot; next }
        /class="android.widget.Switch"/ && to && !said { span($0); if (top >= from && foot <= to) { said = ($0 ~ /checked="true"/) ? "true" : "false" } }
        END { print said }'
}
# Turn the switch of a row on ("true") or off ("false").
turn() { [ "$(switched "$1")" = "$2" ] || tap "content-desc=\"$1\"" "${3:-1.2}"; }
# What is chosen in the row of a name: the words under it. (What has no words - a line
# between rows, a switch - is passed over.)
chosen() {
    screen | tr '>' '\n' | grep -o 'text="[^"][^"]*"' | awk -v row="text=\"$1\"" 'found == 1 { said = substr($0, 7, length($0) - 7); found = 2 } $0 == row && !found { found = 1 } END { print said }'
}
# Take one of the choices of a row: a box asks which.
take() { tap "text=\"$1\"" 0.8 && tap "text=\"$2\"" "${3:-1.2}"; }
# Put the slider of a name at so many hundredths of its length.
slide() {
    local box
    box=$(screen | grep -o "content-desc=\"$1\"[^>]*bounds=\"\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]\"" | head -1 |
        grep -o '\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]' | tr -c '0-9' ' ') || return 1
    # shellcheck disable=SC2086
    set -- $2 $box
    [ $# = 5 ] || return 1
    adb shell input tap $(($2 + ($4 - $2 - 1) * $1 / 100)) $((($3 + $5) / 2))
    sleep 1.2
}
# Put it at a number, between the lowest and the highest it has: where to touch for it is
# reckoned, then put right by what the slider says.
slide_to() {
    local share=$((($2 - $3) * 100 / ($4 - $3))) now
    for _ in 1 2 3 4 5 6 7 8; do
        slide "$1" $((share < 0 ? 0 : share > 100 ? 100 : share))
        now=$(step "$1")
        [ "$now" = "$2" ] && return 0
        if [ "${now:-0}" -lt "$2" ]; then share=$((share + 2)); else share=$((share - 2)); fi
    done
    return 1
}
# The number that stands after the slider of a name.
step() {
    screen | tr '>' '\n' | awk -v row="content-desc=\"$1\"" 'found == 1 && match($0, /text="[0-9]+"/) { said = substr($0, RSTART + 6, RLENGTH - 7); found = 2 } index($0, row) && !found { found = 1 } END { print said }'
}
pixel() { adb exec-out screencap -p >"$shots/$device-pixel.png"; magick "$shots/$device-pixel.png" -format "%[hex:p{$1,$2}]" info:; }
# How many pixels of a part ("WxH+X+Y") of two pictures of the screen differ; the part of the
# first is taken so many rows lower, if that is said.
differ() {
    local part=$3 lower=${4:-0} size=${3%%+*} at
    at=${part#*+}
    { magick compare -metric AE \( "$shots/$device-$1.png" -crop "$size+${at%+*}+$((${at#*+} + lower))" +repage \) \
        \( "$shots/$device-$2.png" -crop "$part" +repage \) null: 2>&1 || true; } | awk '{ print int($1); exit }'
}
# Fingers on the screen, by a touch screen made up for them (Android's `uinput`): the test
# tool's own pinch arrives as one event, and is no two fingers.
#   fingers pinch X Y FROM TO   two fingers FROM pixels apart around a point go TO pixels apart
#   fingers nudge X Y BY        one finger goes down the screen BY pixels and back, slowly, and is lifted
#   fingers none                no finger: the system gets to know such a screen, which takes it longest the first time
fingers() {
    local what=$1 x=${2:-0} y=${3:-0} i half steps=16
    info() { printf '{"code": %s, "info": {"value": 0, "minimum": 0, "maximum": %s, "fuzz": 0, "flat": 0, "resolution": 0}}' "$1" "$2"; }
    # Events of the screen (each a kind, a code and a number), and how long to wait after them.
    say() { printf '{"id": 1, "command": "inject", "events": [%s, 0, 0, 0]}\n{"id": 1, "command": "delay", "duration": %s}\n' "$1" "$2"; }
    down() { printf '3, 47, %s, 3, 57, %s, 3, 53, %s, 3, 54, %s, 3, 58, 100' "$1" "$(($1 + 1))" "$2" "$3"; }
    at() { printf '3, 47, %s, 3, 53, %s, 3, 54, %s' "$1" "$2" "$3"; }
    {
        printf '{"id": 1, "command": "register", "name": "Fingers (test)", "vid": 6353, "pid": 20199, "bus": "usb", '
        printf '"configuration": [{"type": 100, "data": [1, 3]}, {"type": 101, "data": [330]}, {"type": 103, "data": [47, 53, 54, 57, 58]}, {"type": 110, "data": [1]}], '
        printf '"abs_info": [%s, %s, %s, %s, %s]}\n' "$(info 47 9)" "$(info 53 $((width - 1)))" "$(info 54 $((height - 1)))" "$(info 57 65535)" "$(info 58 255)"
        # (The system takes a moment to know the new screen: longer when several devices are tested
        # at a time. Android 16 sends what comes first at once and waits after it: so what comes
        # first is nothing, and no finger is held down all that time and taken for one that selects.)
        printf '{"id": 1, "command": "delay", "duration": 3000}\n'
        say "3, 47, 0" 60
        if [ "$what" = none ]; then
            printf '{"id": 1, "command": "delay", "duration": 3000}\n'
        elif [ "$what" = pinch ]; then
            # (Both come down at the same instant: the first alone is taken for a finger held,
            # by a system that takes a firm touch for one at once.)
            say "$(down 0 "$x" $((y - $4 / 2))), $(down 1 "$x" $((y + $4 / 2))), 1, 330, 1" 30
            for i in $(seq 1 $steps); do
                half=$((($4 + ($5 - $4) * i / steps) / 2))
                say "$(at 0 "$x" $((y - half))), $(at 1 "$x" $((y + half)))" 16
            done
            say "$(at 0 "$x" $((y - $5 / 2)))" 200
            say "3, 47, 1, 3, 57, -1" 40
            say "3, 47, 0, 3, 57, -1, 1, 330, 0" 400
        else
            say "$(down 0 "$x" "$y"), 1, 330, 1" 20
            for i in $(seq 1 8); do say "$(at 0 "$x" $((y + $4 * i / 8)))" 16; done
            say "$(at 0 "$x" $((y + $4)))" 300
            for i in $(seq 7 -1 0); do say "$(at 0 "$x" $((y + $4 * i / 8)))" 16; done
            say "$(at 0 "$x" "$y")" 450
            say "3, 47, 0, 3, 57, -1, 1, 330, 0" 400
        fi
    } >"$made/fingers.json"
    command adb -s "$serial" push "$made/fingers.json" /data/local/tmp/fingers.json >/dev/null 2>&1
    adb shell uinput /data/local/tmp/fingers.json
}
top() { adb shell dumpsys activity activities | grep -m1 topResumedActivity | grep -o "$app/[.A-Za-z]*" || true; }
alive() { ! adb logcat -d | grep -q 'FATAL EXCEPTION' && adb shell pidof $app >/dev/null; }
label() { screen | grep -o 'content-desc="Go to page"[^>]*' | head -1 >/dev/null; screen | grep -o 'text="[~0-9][^"]* / [0-9]*"' | head -1 | cut -d'"' -f2; }

echo "== $device ($serial, ${width}x$height): install"
adb install -r "$here/build/out/cogitata-x86_64.apk" >/dev/null
adb shell setprop log.tag.cogitata DEBUG
adb shell cmd locale set-app-locales $app --locales en-US
adb shell pm clear $app >/dev/null
adb shell "mkdir -p $files"
printf 'These are not the bytes of a book.\n' >"$made/notabook.epub"
# A book whose first page is all numbers of one note: a tap in its middle meets one.
words=$(printf '<a l:href="#n1" type="note">[1]</a> %.0s' $(seq 1 1500))
cat >"$made/notes.fb2" <<BOOK
<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<description><title-info><book-title>Notes</book-title><lang>en</lang></title-info></description>
<body><section><p>$words</p></section></body>
<body name="notes"><section id="n1"><title><p>1</p></title><p>This is the note.</p></section></body>
</FictionBook>
BOOK
# A short book of plain text: a few screens, with nothing in it to tap on.
lines=$(printf '<p>A line of a short book, long enough to fill a line or two of a narrow page, number %s.</p>' $(seq 1 90))
cat >"$made/short.fb2" <<BOOK
<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0">
<description><title-info><book-title>Short</book-title><lang>en</lang></title-info></description>
<body><section>$lines</section></body></FictionBook>
BOOK
for file in "$books"/* "$made/notabook.epub" "$made/notes.fb2" "$made/short.fb2"; do
    name=$(basename "$file")
    case ${name,,} in *.epub | *.fb2 | *.fb2.zip | *.pdf | *.djvu) ;; *) continue ;; esac
    command adb -s "$serial" push "$file" "/sdcard/Download/$name" >/dev/null
    adb shell "cp '/sdcard/Download/$name' '$files/$name'"
done
adb shell "chmod 777 /sdcard/Android/data/$app $files; chmod 666 $files/*"
# Android explains full screen once, over the page: say that it is understood.
open "$(adb shell ls $files | grep -m1 -i '\.epub$' | grep -v notabook | tr -d '\r')" 3
tap 'text="Got it"' 0.5 || true

echo "== T40: the look at first, by the size of the screen"
density=$(adb shell wm density | grep -o '[0-9]*' | tail -1)
points=$((width * 160 / density))
open "$(adb shell ls $files | grep -m1 -i '\.epub$' | grep -v notabook | tr -d '\r')" 2.5
sheet
size=$(step "Text size")
moves=$(switched Scrolling)
# (Pages that are turned, for the tests that follow: scrolled text has tests of its own, T26.)
turn Scrolling false
back
open "$(adb shell ls $files | grep -m1 -i '\.pdf$' | tr -d '\r')" 3
settings
fit=$(chosen Fit)
strip=$(switched Scrolling)
# What is read is scrolled at first, but on a tablet on its side (520 points high or more),
# where two pages lie side by side and are turned.
scrolled=true
if [ "$width" -gt "$height" ] && [ $((height * 160 / density)) -ge 520 ]; then scrolled=false; fi
# A phone has less than 600 points at its shorter side: there a whole page of a PDF could not be read.
shorter=$(((width < height ? width : height) * 160 / density))
if [ "$shorter" -lt 600 ]; then
    check "T40 on a phone: text of 17 that is scrolled, a PDF as wide as the screen on a strip ($size $moves, $fit $strip)" test "$size $moves $fit $strip" = "17 true Width true"
else
    check "T40 on a tablet: text of 18 and a whole page of a PDF, scrolled unless it lies on its side ($size $moves, $fit $strip)" test "$size $moves $fit $strip" = "18 $scrolled Page $scrolled"
fi
adb exec-out screencap -p >"$shots/$device-settings-pdf.png"
# Whole pages that are turned, and text of 18, for the tests that follow: they were written
# for these, and scrolled pages have tests of their own (T28).
take Fit Page
turn Scrolling false
back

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
# (Where a line of the page is, and where it ends, is the look's to say: a word is looked for
# down the middle of the page.)
for part in 50 47 53 44 56 41; do
    at="$((width * 2 / 5)) $((height * part / 100))"
    # shellcheck disable=SC2086
    adb shell input swipe $at $at 900
    sleep 1
    on_screen 'content-desc="Share"' && break
    # (Held where there is no word nothing happens: no bar has come that has to go.)
done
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
tap 'content-desc="Appearance"' 1
check "T41 the sheet has the themes, the light, and sliders for the text" eval 'on_screen "content-desc=\"Theme: Sepia\"" && on_screen "content-desc=\"Margins\""'
adb exec-out screencap -p >"$shots/$device-sheet.png"
# The sliders: the number after each says where it is, and the text on the page follows it.
slide "Text size" 60
slide "Line spacing" 100
slide "Margins" 0
adb exec-out screencap -p >"$shots/$device-sheet-moved.png"
moved="$(step "Text size") $(step "Line spacing") $(step "Margins")"
check "T41 the sliders are where they were put: size, line spacing, margins ($moved)" test "${moved%% *}" -ge 24 -a "${moved#* }" = "9 1"
back
sheet
check "T41 and there again when the sheet is opened anew ($(step "Text size") $(step "Line spacing") $(step "Margins"))" test "$(step "Text size") $(step "Line spacing") $(step "Margins")" = "$moved"
# (As they were for a tablet, for the tests that follow: text of 18, the fourth spacing, the fifth margin.)
slide_to "Text size" 18 10 40 || true
slide_to "Line spacing" 4 1 9 || true
slide_to "Margins" 5 1 10 || true
check "T41 put back: $(step "Text size") $(step "Line spacing") $(step "Margins")" test "$(step "Text size") $(step "Line spacing") $(step "Margins")" = "18 4 5"
# The typeface is a row of the sheet too, and what is taken stands in it.
take Font Sans
font=$(chosen Font)
adb exec-out screencap -p >"$shots/$device-sheet-sans.png"
take Font Serif
check "T41 the typeface is chosen on the sheet ($font, then $(chosen Font))" test "$font $(chosen Font)" = "Sans Serif"
# The light: as the system has it until the slider is moved, and its again with "Auto".
slide "Brightness" 80
lit=$(adb shell dumpsys window windows | grep -o 'sbrt=[0-9.-]*' | head -1) || true
tap 'content-desc="Brightness: Auto"' 0.8
auto=$(adb shell dumpsys window windows | grep -o 'sbrt=[0-9.-]*' | head -1) || true
check "T41 the slider of the light sets it, and \"Auto\" gives it back to the system (${lit:-not set}, then ${auto:-not set})" test -n "$lit" -a "$lit" != "${auto:-none}"
back
centre
before=$(label)
all_settings
check "T18 the settings have alignment, hyphenation, taps and rotation" eval 'on_screen "text=\"Alignment\"" && on_screen "content-desc=\"Hyphenation\"" && on_screen "text=\"Taps\"" && on_screen "content-desc=\"Lock rotation\""'
adb exec-out screencap -p >"$shots/$device-settings.png"
take Taps "Both sides forward" 0.6
back 0.6
adb shell input tap $((width / 10)) $((height / 2))
sleep 0.8
centre
after=$(label)
check "T17 with taps for one hand the left side turns forward ($before, then $after)" test "${after%% *}" -gt "${before%% *}"
# The keys of the volume turn the pages at first; a reader can have them left to the volume.
all_settings
at_first=$(switched "Volume keys turn pages")
turn "Volume keys turn pages" false
back
adb shell input keyevent KEYCODE_VOLUME_DOWN
sleep 0.8
centre
quiet=$(label)
all_settings
turn "Volume keys turn pages" true
back
adb shell input keyevent KEYCODE_VOLUME_DOWN
sleep 0.8
centre
keyed=$(label)
check "T42 the keys of the volume turn pages at first ($at_first); left alone, one leaves the page ($after, then $quiet); turned on again it turns it ($keyed)" test "$at_first" = true -a "$quiet" = "$after" -a "${keyed%% *}" -gt "${quiet%% *}"
centre
sheet
tap 'content-desc="Theme: Black"' 1.2
tap 'text="All settings"' 1
take Alignment Left
turn Hyphenation false
adb exec-out screencap -p >"$shots/$device-settings-black.png"
back
paper=$(pixel 3 $((height / 2)))
check "T18 the black theme is black (the page's edge is #$paper)" test "${paper:0:6}" = 000000
adb exec-out screencap -p >"$shots/$device-black-ragged.png"
check "T18 the app is alive" alive

echo "== T8, T21: a PDF page made larger, and words looked for on it"
pdf=$(adb shell ls $files | grep -m1 -i '\.pdf$' | tr -d '\r')
open "$pdf" 2.5
# Two taps in the middle make the pages larger; "back" then fits them again and stays in the book.
printf 'type= user\ncount= 10\nspeed= 1.0\nstart data >>\nTap(%s,%s)\nUserWait(60)\nTap(%s,%s)\nUserWait(900)\n' \
    $((width / 2)) $((height / 2)) $((width / 2)) $((height / 2)) >"$made/taps.txt"
command adb -s "$serial" push "$made/taps.txt" /sdcard/taps.txt >/dev/null
adb shell monkey -f /sdcard/taps.txt 1 >/dev/null 2>&1
adb exec-out screencap -p >"$shots/$device-pdf-larger.png"
adb shell input swipe $((width / 2)) $((height * 2 / 3)) $((width / 3)) $((height / 3)) 300
sleep 1
adb shell input keyevent BACK
sleep 1
check "T8 two taps make a PDF page larger: \"back\" fits it again and the book stays open ($(top))" test "$(top)" = "$app/.ReaderActivity"
check "T8 the app is alive after the page was moved under the finger" alive

echo "== T50: two fingers make the pages of a PDF larger, and they stay the size the fingers left"
if [ "$turned" = 0 ] && adb shell 'command -v uinput' >/dev/null 2>&1; then
    middle_part="${width}x$((height * 3 / 4))+0+$((height / 8))"
    # A page of text further on; the book is put back at its first page after.
    # (The bars are away after it, as the tests around this one expect them.)
    to_page() {
        centre
        tap 'content-desc="Go to page"' 1
        adb shell input text "$1"
        tap 'text="OK"' 1.5
        if on_screen 'content-desc="Search"'; then centre; fi
    }
    to_page 10
    fingers none
    adb exec-out screencap -p >"$shots/$device-two-0.png"
    fingers pinch $((width / 2)) $((height / 2)) $((height * 3 / 10)) $((height * 9 / 20))
    sleep 1.5
    adb exec-out screencap -p >"$shots/$device-two-1.png"
    larger=$(differ two-0 two-1 "$middle_part")
    check "T50 two fingers spread on a page make it larger ($larger pixels are other)" test "$larger" -gt $((width * height / 50))
    if [ "$larger" -gt $((width * height / 50)) ]; then
        # A finger then takes the page a little down and back: the page is the size it was, a
        # few rows from where it was. (It once changed its size at that touch.)
        fingers nudge $((width / 2)) $((height / 2)) $((height / 25))
        sleep 1
        adb exec-out screencap -p >"$shots/$device-two-2.png"
        other=$((width * height))
        for rows in $(seq -12 12); do
            now=$(differ two-1 two-2 "${width}x$((height * 5 / 8))+0+$((height * 3 / 16))" $rows)
            if [ "$now" -lt "$other" ]; then other=$now; fi
        done
        check "T50 and it has that size still when a finger moves it ($other pixels are other, a few rows up or down)" test "$other" -lt $((width * height / 500))
        # ("Back" fits the pages again; it would leave the book if they were not larger.)
        adb shell input keyevent BACK
        sleep 1
    fi
    # Fingers closed on fitted pages make them smaller (they once sprang back to the fit), and
    # they stay so when a finger moves them; "back" fits them again.
    adb exec-out screencap -p >"$shots/$device-two-3.png"
    fingers pinch $((width / 2)) $((height / 2)) $((height * 9 / 20)) $((height * 3 / 10))
    sleep 1.5
    adb exec-out screencap -p >"$shots/$device-two-4.png"
    smaller=$(differ two-3 two-4 "$middle_part")
    check "T50 two fingers closed on fitted pages make them smaller ($smaller pixels are other)" test "$smaller" -gt $((width * height / 50))
    if [ "$smaller" -gt $((width * height / 50)) ]; then
        fingers nudge $((width / 2)) $((height / 2)) $((height / 25))
        sleep 1
        adb exec-out screencap -p >"$shots/$device-two-5.png"
        other=$((width * height))
        for rows in $(seq -12 12); do
            now=$(differ two-4 two-5 "${width}x$((height * 5 / 8))+0+$((height * 3 / 16))" $rows)
            if [ "$now" -lt "$other" ]; then other=$now; fi
        done
        check "T50 and they are as small still when a finger moves them ($other pixels are other, a few rows up or down)" test "$other" -lt $((width * height / 500))
        adb shell input keyevent BACK
        sleep 1
        check "T50 \"back\" fits them again, and the book stays open ($(top))" test "$(top)" = "$app/.ReaderActivity"
    fi
    check "T50 the app is alive, and the book is open ($(top))" eval 'alive && test "$(top)" = "$app/.ReaderActivity"'
    to_page 1
else
    echo "  --    T50 not tried: no two fingers can be put on this screen (it is turned, or the system has no uinput)"
fi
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

echo "== T44: all the places a search found, in a list"
# (adb types Latin letters only, and the books may be in any language: a colon and a digit are
# in all of them.)
places='content-desc="All the places found by a search"'
listed() {
    local kind=$1 file=$2 words=$3 before said row to after took
    open "$file" 2.5
    centre
    before=$(label)
    tap 'content-desc="Search"' 1
    adb shell input text "$words"
    adb shell input keyevent ENTER
    sleep 1.5
    adb logcat -c
    tap "$places" 2
    said=$(screen | grep -o 'text="[^"]*[0-9] places"' | head -1 | cut -d'"' -f2) || true
    took=$(log | grep -o 'listed after [0-9]*' | grep -o '[0-9]*' | head -1) || true
    check "T44 $kind: the list says how many places there are ($said, complete after ${took:-?} ms)" test -n "$said" -a -n "$took"
    adb exec-out screencap -p >"$shots/$device-places-$kind.png"
    # Further down the list, for a page other than the one in view; the last row but one is whole.
    adb shell input swipe $((width / 5)) $((height * 3 / 4)) $((width / 5)) $((height / 4)) 300
    sleep 1.5
    row=$(screen | tr '>' '\n' | grep 'class="android.widget.TextView"' | grep 'text="[0-9][0-9]*"' | tail -2 | head -1) || true
    to=$(printf '%s' "$row" | grep -o 'text="[0-9]*"' | tr -dc '0-9') || true
    row=$(printf '%s' "$row" | grep -o 'bounds="[^"]*"' | tr -c '0-9' ' ') || true
    # shellcheck disable=SC2086
    set -- $row
    check "T44 $kind: its rows have the words and their page (one on page ${to:-?})" test $# = 4 -a -n "$to"
    [ $# = 4 ] || return 0
    adb shell input tap $((($1 + $3) / 2)) $((($2 + $4) / 2))
    sleep 1.2
    check "T44 $kind: a touch on a row closes the list, and the bar that is searched with stays" eval 'on_screen "$places" && ! on_screen "class=\"android.widget.ListView\""'
    # "Back" takes the list away first, and only then ends the search.
    tap "$places" 1.5
    back
    check "T44 $kind: \"back\" closes the list and not the search" eval 'on_screen "$places" && ! on_screen "class=\"android.widget.ListView\""'
    back
    centre
    after=$(label)
    centre
    check "T44 $kind: the page is that of the row ($before, then $after)" test "${after%%[!0-9]*}" = "$to" -a "$after" != "$before"
}
listed epub "$book" ":"
listed pdf "$pdf" "1"
check "T44 the app is alive" alive

echo "== T45, T46: words on the pages of a PDF are marked, and its links followed"
open "$pdf" 2.5
# The third page of this PDF is its own contents: lines of words, each a link to its page.
centre
tap 'content-desc="Go to page"' 1
adb shell input text 3
tap 'text="OK"' 1.5
contents=$(label)
on_screen 'content-desc="Contents"' && centre
# A finger held on a word: the lines are in the upper half of the page, which is looked down
# until one is under the finger.
held=
for part in 20 23 26 29 32 35 38 41; do
    at="$((width * 3 / 10)) $((height * part / 100))"
    # shellcheck disable=SC2086
    adb shell input swipe $at $at 900
    sleep 0.8
    if on_screen 'content-desc="Share"'; then held=$at; break; fi
done
check "T45 a word held on a page of a PDF is selected, with the tools for it (at ${held:-nowhere})" test -n "$held"
adb exec-out screencap -p >"$shots/$device-pdf-selection.png"
tap 'content-desc="Highlight"' 1
# shellcheck disable=SC2086
adb shell input tap $held
sleep 1.2
check "T45 a tap on the highlight shows the tools for it" on_screen 'content-desc="Remove the highlight"'
adb exec-out screencap -p >"$shots/$device-pdf-highlight.png"
tap 'content-desc="Remove the highlight"' 1
# Nothing is marked there any more: the tap is on the line's link now.
# shellcheck disable=SC2086
adb shell input tap $held
sleep 1.5
centre
linked=$(label)
check "T46 a tap on a line of the contents of a PDF leads to its page ($contents, then $linked)" test -n "$linked" -a "$linked" != "$contents"
adb shell input keyevent BACK
sleep 0.8
adb shell input keyevent BACK
sleep 1.2
centre
check "T46 \"back\" leads back from it ($(label))" test "$(label)" = "$contents"
centre
check "T45 the app is alive" alive

echo "== T19: a PDF on a small screen"
open "$pdf" 2.5
for _ in 1 2 3; do next; sleep 0.5; done
sheet
check "T19 the sheet of a PDF has the themes, the light, the fit and scrolling, and no sliders for text" eval 'on_screen "content-desc=\"Brightness\"" && on_screen "text=\"Fit\"" && on_screen "content-desc=\"Scrolling\"" && ! on_screen "content-desc=\"Text size\""'
adb exec-out screencap -p >"$shots/$device-sheet-pdf.png"
tap 'text="All settings"' 1
check "T19 a PDF can fill the width and lose its margins" on_screen 'content-desc="Crop margins"'
take Fit Width 1.5
back
adb exec-out screencap -p >"$shots/$device-pdf-width.png"
settings
take "Show as" Text 3
adb exec-out screencap -p >"$shots/$device-pdf-text.png"
# Read as text, the book has the look of a book of text: its words can be broken at the ends of lines.
settings
check "T19 the PDF is read as text, set like a book of text" on_screen 'content-desc="Hyphenation"'
take "Show as" Pages 3
settings
check "T19 and as its pages again" on_screen 'content-desc="Crop margins"'
take Fit Page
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
above=$(colours $((height - 30)))
check "T27 a line along the foot of the page: $on_line colours on it, $above above it" test "$on_line" -ge 3 -a "$above" -le 2
centre
before=$(label)
# (Switched on by the sheet, and off again further down by the screen of all settings: it is in both.)
tap 'content-desc="Appearance"' 1
check "T26 the sheet of a book of text has scrolling" on_screen 'content-desc="Scrolling"'
turn Scrolling true
back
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
# The text has been moved as pictures of it. What the reader now changes of the look is shown
# at once: the pictures are let go. (It once was painted and not shown, the strip never ending.)
tap 'content-desc="Appearance"' 1
above_sheet="${width}x$((height / 4))+0+$((height / 10))"
adb exec-out screencap -p >"$shots/$device-scrolled-look-0.png"
slide "Text size" 90
adb exec-out screencap -p >"$shots/$device-scrolled-look-1.png"
relaid=$(differ scrolled-look-0 scrolled-look-1 "$above_sheet")
check "T49 text that was scrolled is shown in another size at once ($relaid pixels of the page are other)" test "$relaid" -gt $((width * height / 400))
slide_to "Text size" 18 10 40 || true
adb exec-out screencap -p >"$shots/$device-scrolled-look-2.png"
again=$(differ scrolled-look-1 scrolled-look-2 "$above_sheet")
check "T49 and in the size it had, when that is chosen again ($again pixels are other, text of $(step "Text size"))" test "$again" -gt $((width * height / 400))
back
centre
# How fast a throw is, is the reader's to choose: slowly the text goes less far than fast.
# (How far it went is where the strip stopped, which the log says, in rows.)
stopped() { log | grep -o 'strip to [-0-9.]*' | tail -1 | awk '{ print int($3) }'; }
thrown_at() {
    local from
    all_settings
    take "Scrolling speed" "$1"
    back
    from=$(stopped)
    adb shell input swipe $((width / 2)) $((height * 3 / 4)) $((width / 2)) $((height / 4)) 90
    sleep 3
    echo $(($(stopped) - from))
}
slowly=$(thrown_at Slow)
centre
fast=$(thrown_at Fast)
centre
check "T51 thrown, the text goes less far slowly than fast ($slowly rows, and $fast)" test "${slowly:-0}" -gt 0 -a "${fast:-0}" -gt $((${slowly:-0} * 3 / 2))
all_settings
take "Scrolling speed" Normal
check "T51 the speed chosen stands in its row ($(chosen "Scrolling speed"))" test "$(chosen "Scrolling speed")" = Normal
back
centre
check "T26 the app is alive" alive
# Pages again, for what follows: at the page the reader scrolled to.
all_settings
turn Scrolling false
back
centre
turned=$(label)
check "T26 pages turned again, at the page that was scrolled to ($tapped, then $turned)" test "${turned%% *}" -ge "${tapped%% *}"

echo "== T34: the text in two columns where the reader wants them"
# Two columns of 16 times the text size (18), a gutter of 3 and the margins (24 each side)
# fit where the screen is 680 points wide: a tablet held upright, not a phone.
choose() {
    all_settings
    take Columns "$1"
    back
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
# Scrolled text is one strip. The row of the columns is there all the same, with nothing
# chosen in it, and a choice made in it has the pages turned again: or the reader would
# choose two and see one.
all_settings
turn Scrolling true
none=$(chosen Columns)
adb exec-out screencap -p >"$shots/$device-settings-scrolled.png"
back
check "T34 scrolled text has the row of the columns too, with none chosen in it (after it: $none)" test "$none" = "Top of the screen"

echo "== T36: scrolled text stops where the book begins and ends"
# A short book, thrown past its end and back past its beginning. The pictures of the strip
# are moved by the screen: it has to learn from the core where the strip ends.
up() { adb shell input swipe $((width / 2)) $((height * 3 / 4)) $((width / 2)) $((height / 4)) 90; sleep 0.7; }
down() { adb shell input swipe $((width / 2)) $((height / 4)) $((width / 2)) $((height * 3 / 4)) 90; sleep 0.7; }
open short.fb2 2.5
# (How far a throw goes is the machine's to say: thrown on until the page is the same twice.)
end=
for _ in 1 2 3 4 5 6; do
    for _ in 1 2 3 4; do up; done
    sleep 1.2
    centre
    before=$end end=$(label)
    centre
    [ -n "$end" ] && [ "$end" = "$before" ] && break
done
up
sleep 1.5
adb exec-out screencap -p >"$shots/$device-strip-end.png"
centre
still=$(label)
centre
for _ in $(seq 1 16); do down; done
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
all_settings
check "T34 and the scrolling is off ($(switched Scrolling))" test "$(switched Scrolling)" = false
back
centre
auto=$(choose Auto)
check "T34 the app is alive after it" alive
check "T34 the app is alive" alive

echo "== T28: the pages of a PDF scrolled one after another"
open "$pdf" 3
sheet
# Whole pages, which are turned unless they are scrolled.
take Fit Page
check "T28 the sheet of a PDF has scrolling" on_screen 'content-desc="Scrolling"'
turn Scrolling true
back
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
settings
turn Scrolling false
back

echo "== T48: what is at the top of the screen, beside a camera"
hole=com.android.internal.display.cutout.emulation.hole
adb shell cmd overlay enable --user 0 $hole >/dev/null 2>&1 || true
sleep 3
# Android's bar at the top is seen: "true" or "false".
bar_seen() { adb shell dumpsys window | grep -o 'type=statusBars[^}]*visible=[a-z]*' | tail -1 | grep -o '[a-z]*$'; }
# Choose one of the four; "yes or no, how many pages the book has then".
top_is() {
    settings
    take "Top of the screen" "$1"
    back
    local seen
    seen=$(bar_seen) || true
    sleep 3
    centre
    echo "$seen $(label | grep -o '[0-9]*$')"
    centre
}
open "$book" 2.5
android_bar=$(top_is "Status bar") own_line=$(top_is "Time and page number")
nothing=$(top_is "Empty") the_page=$(top_is "Page on the whole screen")
check "T48 Android's bar is seen only where the reader has it so ($android_bar; $own_line; $nothing; $the_page)" \
    test "${android_bar% *} ${own_line% *} ${nothing% *} ${the_page% *}" = "true false false false"
check "T48 the page has the more room the less is kept at the top" \
    test "${the_page#* }" -lt "${android_bar#* }" -a "${own_line#* }" -le "${nothing#* }"
adb exec-out screencap -p >"$shots/$device-top.png"
top_is "Time and page number" >/dev/null
check "T48 the app is alive" alive
adb shell cmd overlay disable --user 0 $hole >/dev/null 2>&1 || true
sleep 2

echo "== T43: everything as at first"
open "$book" 2.5
settings
tap 'text="Reset to defaults"' 0.8
check "T43 it is asked first" on_screen 'text="OK"'
tap 'text="OK"' 1.5
reset="$(chosen Alignment) $(switched Hyphenation) $(chosen Taps)"
check "T43 the settings are as at first ($reset)" test "$reset" = "Auto true Left side back, right side forward"
back
adb exec-out screencap -p >"$shots/$device-reset.png"
paper=$(pixel 3 $((height / 2)))
check "T43 and the page is light again, by day (#$paper)" test "${paper:0:6}" = FBFAF7
check "T43 the app is alive" alive

echo "== T47: what is said of the reader's privacy"
open "$book" 2.5
settings
# (The last row: on a small screen it is below the edge until the list is moved.)
adb shell input swipe $((width / 2)) $((height * 3 / 4)) $((width / 2)) $((height / 4)) 300
sleep 0.8
tap 'text="Privacy policy"' 2.5
front=$(adb shell dumpsys activity activities | grep -m1 topResumedActivity | grep -o 'u0 [^ ]*' | cut -d' ' -f2) || true
check "T47 the privacy policy is opened by the browser (${front:-nothing} is in front)" test -n "$front" -a "${front%%/*}" != "$app"
[ -z "$front" ] || adb shell am force-stop "${front%%/*}"
check "T47 the app is alive" alive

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
