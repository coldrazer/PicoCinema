#!/bin/sh
# Import without overwriting an existing title. No shared-storage access needed.
set -eu
serial=${1:?Usage: tools/add-movie.sh SERIAL video.mp4 [subtitles.srt or subtitles.vtt]}
file=${2:?Choose an MP4}
pkg=dev.coldrazer.picocinema
dir=/sdcard/Android/data/$pkg/files/Movies
name=${file##*/}
case "$name" in *.[mM][pP]4) ;; *) echo 'Choose an MP4 file.' >&2; exit 1;; esac
case "$name" in *[!a-zA-Z0-9._\ -]*|.*) echo "Use letters A-Z, digits, spaces, hyphens, underscores or dots in the movie filename." >&2; exit 1;; esac
test -s "$file" && test -f "$file" || exit 1
device() { adb -s "$serial" "$@"; }
device shell pm path "$pkg" | grep -q '^package:' || { echo "Install PicoCinema first." >&2; exit 1; }
device shell mkdir -p "$dir"
stem=${name%.*}
for ext in mp4 srt vtt; do
    device shell "test ! -e '$dir/$stem.$ext'" || { echo "Title already exists. Choose a new name." >&2; exit 1; }
done
if [ "$#" -gt 2 ]; then
    case "$3" in *.srt|*.SRT) sub=srt;; *.vtt|*.VTT) sub=vtt;; *) echo 'Use SRT or WebVTT.' >&2; exit 1;; esac
    test -s "$3" && test -f "$3" || exit 1
    device push "$3" "$dir/$stem.$sub.incoming"
fi
device push "$file" "$dir/$stem.mp4.incoming"
if [ "$#" -gt 2 ]; then
    device shell "mv '$dir/$stem.$sub.incoming' '$dir/$stem.$sub'"
fi
device shell "mv '$dir/$stem.mp4.incoming' '$dir/$stem.mp4'"
device shell am start -S -W -n "$pkg/android.app.NativeActivity" -a android.intent.action.MAIN -c android.intent.category.LAUNCHER
