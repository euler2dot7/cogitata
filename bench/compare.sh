#!/bin/bash
# bench/compare.sh [BOOK...] : cogitata and mupdf open the same books, and the figures of both
# are printed side by side as a Markdown table (progress goes to stderr).
#
#   bench/compare.sh                       # the books in bench/samples (not in the repository)
#   bench/compare.sh a.pdf b.epub          # these books
#   RUNS=5 bench/compare.sh                # 5 measured launches of each instead of 3
#   COGITATA=/path/to/cogitata bench/compare.sh   # this program instead of a fresh release build
#
# Each launch has a virtual display of its own (Xvfb, 1000 x 800) and an empty home directory, so
# it touches neither the screen nor the reader's own places and settings. One launch of each
# program warms the caches, then RUNS launches are measured in turn; the table shows medians.
#
#   Window            ms until the program's window is there
#   Page on screen    ms until the picture in the window stops changing (this way of looking
#                     adds 50 to 100 ms to every program alike; a first page that is blank
#                     counts from when it was first seen)
#   CPU to start      user and system time of the process tree, one second after the page
#   Memory            PSS of the process tree, after the open and after 30 times "Page Down"
#   CPU for 30 pages  user and system time the 30 pages took
#
# It cannot hang: every wait has a limit, a launch that takes longer than LIMIT seconds is
# stopped, and only the processes started here are stopped (by their numbers, never by name).
# Needs: Xvfb, xdotool, xwd, magick (ImageMagick), mupdf; unzip for a .fb2.zip, which mupdf
# does not read packed.

set -u
RUNS=${RUNS:-3}     # measured launches of each program with each book
LIMIT=${LIMIT:-60}  # seconds one launch may take before it is stopped

# When a process started: with its number it names the process, even if the number is used again.
started() {
    local s
    [ -r "/proc/$1/stat" ] && read -r s <"/proc/$1/stat" 2>/dev/null || return 1
    s=${s##*) }
    set -- $s
    echo "${20}"
}

# Stops what is written in a file of "number started" lines, if it is still the same process.
stop_listed() {
    local p t
    [ -f "$1" ] || return 0
    while read -r p t; do
        [ "$(started "$p")" = "$t" ] && kill "$2" "$p" 2>/dev/null
    done <"$1"
}

# ------------------------------------------------------------------------------------------
# One launch: bench/compare.sh --one WORK PROGRAM BOOK
# Prints "ok|window ms|page ms|start CPU ms|kB|30-page CPU ms|kB|turned" or "fail|why".
# ------------------------------------------------------------------------------------------
if [ "${1:-}" = "--one" ]; then
    work=$2 program=$3 book=$4
    hz=$(getconf CLK_TCK)
    pid=""

    export HOME="$work/home"
    unset XDG_STATE_HOME XDG_DATA_HOME XDG_CACHE_HOME XDG_CONFIG_HOME
    rm -rf "$HOME/.local/state" "$HOME/.local/share"   # every launch begins at the first page
    mkdir -p "$HOME"

    note() { echo "$1 $(started "$1")" >>"$work/pids"; }
    finish() {
        stop_listed "$work/pids" -TERM
        local i
        for i in 1 2 3 4 5 6 7 8 9 10; do
            [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null || break
            sleep 0.1
        done
        stop_listed "$work/pids" -KILL
    }
    trap finish EXIT
    trap 'exit 143' TERM INT

    # A display for this launch alone: the second launch on one Xvfb is slower than the first.
    rm -f "$work/display"
    Xvfb -displayfd 3 -screen 0 1000x800x24 -nolisten tcp 3>"$work/display" >/dev/null 2>&1 &
    note $!
    for _ in $(seq 100); do [ -s "$work/display" ] && break; sleep 0.1; done
    [ -s "$work/display" ] || { echo "fail|no display"; exit 0; }
    export DISPLAY=":$(head -n 1 "$work/display")"

    now() { local n=${EPOCHREALTIME/[.,]/}; ms=$(((n - t0) / 1000)); }
    tree() { local c; echo "$1"; for c in $(pgrep -P "$1" 2>/dev/null); do tree "$c"; done; }
    cpu() {
        local total=0 p s
        for p in $(tree "$pid"); do
            [ -r "/proc/$p/stat" ] && read -r s <"/proc/$p/stat" 2>/dev/null || continue
            s=${s##*) }
            set -- $s
            total=$((total + ${12} + ${13}))
        done
        echo $((total * 1000 / hz))
    }
    mem() {
        local total=0 p v
        for p in $(tree "$pid"); do
            v=$(awk '/^Pss:/{print $2}' "/proc/$p/smaps_rollup" 2>/dev/null)
            total=$((total + ${v:-0}))
        done
        echo "$total"
    }
    # "1 <hash>" for a picture that is not one flat colour, "0 <hash>" for one that is.
    shot() {
        timeout 5 xwd -id "$win" -silent 2>/dev/null |
            timeout 5 magick xwd:- -resize 200x200 -format '%[fx:standard_deviation>0.01] %#' info: 2>/dev/null
    }

    # The windows that are there before the program (the display's own background is one).
    before=" $(timeout 5 xdotool search --onlyvisible --name '' 2>/dev/null | tr '\n' ' ') "

    t0=${EPOCHREALTIME/[.,]/}
    "$program" "$book" >/dev/null 2>&1 &
    pid=$!
    note "$pid"

    win=""
    while [ -z "$win" ]; do
        kill -0 "$pid" 2>/dev/null || { echo "fail|cannot open"; exit 0; }
        now
        [ "$ms" -gt 15000 ] && { echo "fail|no window in 15 s"; exit 0; }
        for w in $(timeout 5 xdotool search --onlyvisible --name '' 2>/dev/null); do
            case "$before" in *" $w "*) ;; *) win=$w; break ;; esac
        done
    done
    now
    t_window=$ms

    # The page is there when the picture is not flat and was the same three times. A first page
    # that is blank is one flat colour for ever: it is there when nothing changed and the
    # program did no work for a second and a half.
    previous="" same=0 t_page=$ms worked="" t_quiet=$ms
    while :; do
        kill -0 "$pid" 2>/dev/null || { echo "fail|closed before a page"; exit 0; }
        now
        [ "$ms" -gt 35000 ] && { echo "fail|no page in 20 s"; exit 0; }
        picture=$(shot)
        now
        if [ -n "$picture" ] && [ "${picture#* }" = "$previous" ]; then
            same=$((same + 1))
        else
            same=0 t_page=$ms
        fi
        previous=${picture#* }
        [ "$same" -ge 2 ] || continue
        [ "${picture%% *}" = 1 ] && break
        work_now=$(cpu)
        [ "$work_now" = "$worked" ] || { worked=$work_now t_quiet=$ms; }
        [ $((ms - t_page)) -ge 1500 ] && [ $((ms - t_quiet)) -ge 1500 ] && break
    done

    sleep 1
    cpu_open=$(cpu) mem_open=$(mem)
    timeout 5 xdotool windowfocus "$win" 2>/dev/null
    sleep 0.3
    for _ in $(seq 30); do
        timeout 5 xdotool key --window "$win" Next 2>/dev/null
        sleep 0.15
    done
    sleep 1.5
    cpu_read=$(cpu) mem_read=$(mem)
    picture=$(shot)
    [ "${picture#* }" != "$previous" ] && turned=yes || turned=no

    echo "ok|$t_window|$t_page|$cpu_open|$mem_open|$((cpu_read - cpu_open))|$mem_read|$turned"
    exit 0
fi

# ------------------------------------------------------------------------------------------
# The whole comparison.
# ------------------------------------------------------------------------------------------
here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")

for tool in Xvfb xdotool xwd magick mupdf timeout pgrep; do
    command -v "$tool" >/dev/null || { echo "bench/compare.sh: $tool is not installed" >&2; exit 2; }
done

if [ $# -gt 0 ]; then
    books=("$@")
else
    shopt -s nullglob
    books=("$here"/samples/*)
    shopt -u nullglob
fi
[ ${#books[@]} -gt 0 ] || { echo "usage: bench/compare.sh BOOK... (or put books into bench/samples)" >&2; exit 2; }
for book in "${books[@]}"; do
    [ -f "$book" ] || { echo "bench/compare.sh: no file $book" >&2; exit 2; }
done

if [ -z "${COGITATA:-}" ]; then
    echo "building cogitata..." >&2
    (cd "$root" && timeout 1800 cargo build --release -p cogitata --color never >&2) ||
        { echo "bench/compare.sh: the build failed" >&2; exit 2; }
    COGITATA="$root/target/release/cogitata"
fi
[ -x "$COGITATA" ] || { echo "bench/compare.sh: no program $COGITATA" >&2; exit 2; }

names=(cogitata mupdf)
programs=("$COGITATA" "$(command -v mupdf)")

work=$(mktemp -d)
runner=""
cleanup() {
    [ -n "$runner" ] && kill "$runner" 2>/dev/null
    stop_listed "$work/pids" -KILL
    rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# One launch with its limit; the answer is in $answer.
launch() {
    : >"$work/pids"
    timeout -k 5 "$LIMIT" bash "$0" --one "$work" "$1" "$2" >"$work/answer" 2>/dev/null &
    runner=$!
    wait "$runner"
    local status=$?
    runner=""
    stop_listed "$work/pids" -KILL
    answer=$(head -n 1 "$work/answer")
    [ "$status" -ge 124 ] && answer="fail|stopped after $LIMIT s"
    [ -n "$answer" ] || answer="fail|no answer"
}

median() { printf '%s\n' "$@" | sort -n | sed -n "$((($# + 1) / 2))p"; }
seconds() { printf '%d.%02d s' $(($1 / 1000)) $(($1 % 1000 / 10)); }
megabytes() { echo "$((($1 + 512) / 1024)) MB"; }

declare -A failed values
mkdir -p "$work/unpacked"

for book in "${books[@]}"; do
    label=$(basename "$book")
    for run in $(seq 0 "$RUNS"); do
        for i in "${!names[@]}"; do
            name=${names[$i]} key="$book|${names[$i]}"
            [ -n "${failed[$key]:-}" ] && continue
            file=$book
            # mupdf does not read an FB2 book that is packed.
            if [ "$name" = mupdf ] && [[ "$book" == *.fb2.zip ]]; then
                file="$work/unpacked/$(basename "${book%.zip}")"
                [ -f "$file" ] || timeout 60 unzip -p "$book" >"$file" 2>/dev/null || failed[$key]="cannot unpack"
                [ -n "${failed[$key]:-}" ] && continue
            fi
            launch "${programs[$i]}" "$file"
            [ "$run" = 0 ] && what="warm-up" || what="run $run of $RUNS"
            echo "$label, $name, $what: $answer" >&2
            IFS='|' read -r state a b c d e f turned <<<"$answer"
            if [ "$state" != ok ]; then
                failed[$key]=$a
            elif [ "$run" != 0 ]; then
                for column in window:$a page:$b cpu_open:$c mem_open:$d cpu_read:$e mem_read:$f; do
                    values["$key|${column%%:*}"]+=" ${column#*:}"
                done
                [ "$turned" = yes ] || values["$key|still"]=1
            fi
        done
    done
done

echo "Measured on $(date +%F): $("$COGITATA" --version 2>/dev/null | head -n 1)" \
    "($(cd "$root" && git rev-parse --short HEAD 2>/dev/null)) and" \
    "$(timeout 5 mupdf -v 2>&1 | head -n 1). Medians of $RUNS launches after one warm-up."
echo
echo "| File | Program | Window | Page on screen | CPU to start | Memory after open | Memory after 30 pages | CPU for 30 pages |"
echo "|---|---|---|---|---|---|---|---|"
for book in "${books[@]}"; do
    label=$(basename "$book")
    label=${label%.zip}
    label=${label%.*}
    for name in "${names[@]}"; do
        key="$book|$name"
        if [ -n "${failed[$key]:-}" ]; then
            echo "| $label | $name | ${failed[$key]} | | | | | |"
            label=""
            continue
        fi
        if [ -n "${values[$key|still]:-}" ]; then
            read_memory="pages did not turn" read_cpu=""
        else
            read_memory=$(megabytes "$(median ${values[$key|mem_read]})")
            read_cpu=$(seconds "$(median ${values[$key|cpu_read]})")
        fi
        echo "| $label | $name | $(median ${values[$key|window]}) ms | $(median ${values[$key|page]}) ms |" \
            "$(seconds "$(median ${values[$key|cpu_open]})") | $(megabytes "$(median ${values[$key|mem_open]})") |" \
            "$read_memory | $read_cpu |"
        label=""
    done
done
