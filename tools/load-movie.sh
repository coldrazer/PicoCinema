#!/bin/sh
# Pass the PICO device explicitly. Preserve the previous selection for recovery.
set -eu
serial=${1:?Usage: tools/load-movie.sh SERIAL path/to/movie.mp4 or --demo}
file=${2:?Pass a local path or --demo}
pkg=dev.coldrazer.picocinema
remote=/sdcard/Android/data/$pkg/files
device() { adb -s "$serial" "$@"; }
device shell pm path "$pkg" | grep -q '^package:' || { echo "Install PicoCinema first." >&2; exit 1; }
device shell mkdir -p "$remote"
if [ "$file" != --demo ]; then
    test -f "$file" && test -s "$file" || { echo "A nonempty local video file is required." >&2; exit 1; }
    device push "$file" "$remote/movie.incoming"
fi
device shell am force-stop "$pkg"
device shell "if [ -f $remote/movie.mp4 ]; then mv $remote/movie.mp4 $remote/movie-previous-\$(date +%s).mp4; fi"
if [ "$file" != --demo ]; then
    device shell mv "$remote/movie.incoming" "$remote/movie.mp4"
fi
device shell am start -W -n "$pkg/android.app.NativeActivity" -a android.intent.action.MAIN -c android.intent.category.LAUNCHER
