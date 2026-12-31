#!/usr/bin/env bash
# The emulators the app is tested on: a phone and a tablet (Android 14), a phone with the
# newest Android the app is built for (16), and a tablet of Android 4.3 - without a window
# (WINDOW=1 android/emulator.sh start phone shows one).
# They live in android/build/avd, apart from any other emulator of this machine.
set -eu

here=$(cd "$(dirname "$0")" && pwd -P)
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
sdk=${sdk%/}
export ANDROID_HOME="$sdk" ANDROID_SDK_ROOT="$sdk"
export ANDROID_AVD_HOME="$here/build/avd"
out="$here/build/emu"
emulator="$sdk/emulator/emulator"
adb=$(command -v adb || echo "$sdk/platform-tools/adb")
boot_seconds=300
stop_seconds=60

usage() {
    cat <<'TEXT'
usage: emulator.sh start  DEVICE            start it and wait until it is ready
       emulator.sh stop   DEVICE            stop it
       emulator.sh serial DEVICE            print its adb serial
       emulator.sh shot   DEVICE FILE.png   save a picture of its screen
       emulator.sh rotate DEVICE 0|1        0 portrait, 1 landscape
       emulator.sh status                   say which of the two run
DEVICE is phone, tablet, new (Android 16) or old (Android 4.3).
TEXT
}

die() { echo "emulator.sh: $*" >&2; exit 1; }
bad_usage() { usage >&2; exit 2; }

# Sets device, avd, port, serial, log and pid_file.
choose() {
    device=$1
    case "$device" in
        phone) port=5570 ;;
        tablet) port=5572 ;;
        # Android 4.3 on a small tablet of its time, 800 by 1280: the oldest the app is built for.
        old) port=5574 ;;
        # A phone with Android 16, which the app is built for: what that system does
        # otherwise than those before it (its bars, its "back") is tried here.
        new) port=5576 ;;
        *) die "unknown device '$device' (phone, tablet, new or old)" ;;
    esac
    avd="cogitata_$device"
    serial="emulator-$port"
    log="$out/$device.log"
    pid_file="$out/$device.pid"
}

# Every question to the device is bounded: one that is starting may never answer.
ask() { timeout 10 "$adb" -s "$serial" "$@" </dev/null 2>/dev/null; }
shell() { timeout 30 "$adb" -s "$serial" shell "$@" </dev/null; }

# Prints the process id if the process we started still runs. The command line is
# checked as well, because the number may since have gone to another program.
running_pid() {
    local pid
    [ -r "$pid_file" ] || return 1
    pid=$(cat "$pid_file")
    case "$pid" in ''|*[!0-9]*) return 1 ;; esac
    [ -r "/proc/$pid/cmdline" ] || return 1
    tr '\0' ' ' <"/proc/$pid/cmdline" 2>/dev/null | grep -qF -- "-avd $avd " || return 1
    echo "$pid"
}

# Whether the serial answers, and as our device rather than some other emulator.
is_ours() { [ "$(ask emu avd name | head -n 1 | tr -d '\r')" = "$avd" ]; }

is_ready() {
    [ "$(ask shell getprop sys.boot_completed | tr -d '\r')" = 1 ] &&
        ask shell pm path android | grep -q '^package:'
}

need_running() {
    running_pid >/dev/null || die "$device is not running (emulator.sh start $device)"
}

wait_ready() {
    local end=$((SECONDS + boot_seconds))
    until is_ready; do
        # (Looked at twice: an emulator of an old system starts itself anew once, and for a
        # moment there is no process to be found.)
        if ! running_pid >/dev/null && sleep 3 && ! running_pid >/dev/null; then
            tail -n 15 "$log" >&2 || true
            die "$device ended while starting; its log is $log"
        fi
        [ "$SECONDS" -lt "$end" ] ||
            die "$device was not ready after $boot_seconds s (it still runs); its log is $log"
        sleep 1
    done
}

prepare() {
    local scale
    for scale in window_animation_scale transition_animation_scale animator_duration_scale; do
        shell settings put global "$scale" 0
    done
    shell settings put system accelerometer_rotation 0
    shell settings put system user_rotation 0
    shell svc power stayon true
    # The emulator tries this itself, and fails when two of them run.
    shell settings put system screen_off_timeout 2147483647
    shell input keyevent KEYCODE_WAKEUP
    # (Android 4.3 does not know the one, and is unlocked by the other.)
    shell wm dismiss-keyguard >/dev/null 2>&1 || true
    if [ "$device" = old ]; then shell input keyevent 82; fi
}

start() {
    if running_pid >/dev/null; then
        wait_ready
        echo "$device is already running: $serial"
        return 0
    fi
    [ -x "$emulator" ] || die "no emulator at $emulator"
    [ -f "$ANDROID_AVD_HOME/$avd.ini" ] || die "no device $avd in $ANDROID_AVD_HOME"
    if "$adb" devices | grep -q "^$serial[[:space:]]"; then
        die "$serial is taken by an emulator this script did not start"
    fi
    mkdir -p "$out"
    # Without a window, for tests; WINDOW=1 shows it, to try the app by hand.
    window=-no-window
    [ "${WINDOW:-0}" = 1 ] && window=
    # A session of its own, so that it outlives the terminal it was started from.
    setsid "$emulator" -avd "$avd" -port "$port" \
        $window -no-audio -no-boot-anim -gpu swiftshader_indirect -no-snapshot \
        -no-metrics -camera-back none -camera-front none \
        </dev/null >"$log" 2>&1 &
    echo $! >"$pid_file"
    echo "starting $device ..."
    wait_ready
    prepare
    echo "$device is ready: $serial"
}

stop() {
    local pid end
    if ! pid=$(running_pid); then
        rm -f "$pid_file"
        echo "$device is not running"
        return 0
    fi
    # Before its console answers there is only the process to talk to.
    if is_ours; then
        ask emu kill >/dev/null || true
    else
        kill "$pid"
    fi
    end=$((SECONDS + stop_seconds))
    while running_pid >/dev/null; do
        [ "$SECONDS" -lt "$end" ] || die "$device (process $pid) did not end in $stop_seconds s"
        sleep 1
    done
    rm -f "$pid_file"
    echo "$device is stopped"
}

shot() {
    need_running
    # Through a second file, so that a failure leaves no broken picture behind.
    if ! timeout 60 "$adb" -s "$serial" exec-out screencap -p >"$1.part" || [ ! -s "$1.part" ]; then
        rm -f "$1.part"
        die "no picture from $device"
    fi
    mv -f "$1.part" "$1"
}

rotate() {
    case "$1" in 0|1) ;; *) die "rotation is 0 (portrait) or 1 (landscape)" ;; esac
    need_running
    shell settings put system accelerometer_rotation 0
    shell settings put system user_rotation "$1"
}

status() {
    local pid
    for device in phone tablet; do
        choose "$device"
        if ! pid=$(running_pid); then
            echo "$device: not running"
        elif is_ready; then
            echo "$device: running, $serial, process $pid"
        else
            echo "$device: starting, $serial, process $pid"
        fi
    done
}

command=${1:-}
case "$command" in
    start|stop|serial) [ $# -eq 2 ] || bad_usage ;;
    shot|rotate) [ $# -eq 3 ] || bad_usage ;;
    status) [ $# -eq 1 ] || bad_usage; status; exit 0 ;;
    help|-h|--help) usage; exit 0 ;;
    *) bad_usage ;;
esac
choose "$2"
case "$command" in
    serial) echo "$serial" ;;
    shot|rotate) "$command" "$3" ;;
    *) "$command" ;;
esac
