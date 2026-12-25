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
alive() { ! adb logcat -d | grep -q 'FATAL EXCEPTION' && adb shell pidof $app >/dev/null; }
label() { screen | grep -o 'content-desc="Go to page"[^>]*' | head -1 >/dev/null; screen | grep -o 'text="[~0-9][^"]* / [0-9]*"' | head -1 | cut -d'"' -f2; }

echo "== $device ($serial, ${width}x$height): install"
adb install -r "$here/build/out/cogitata-x86_64.apk" >/dev/null
adb shell setprop log.tag.cogitata DEBUG
adb shell cmd locale set-app-locales $app --locales en-US
adb shell pm clear $app >/dev/null
adb shell "mkdir -p $files"
printf 'These are not the bytes of a book.\n' >"$shots/notabook.epub"
for file in "$books"/* "$shots/notabook.epub"; do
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
    book=$(adb shell ls $files | grep -v notabook | grep -m1 -i "\.$kind" | tr -d '\r') || true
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
