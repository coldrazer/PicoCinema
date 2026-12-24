#!/bin/sh
# A local-file stress fixture using the same frames as the movie in the APK.
set -eu
cd "$(dirname "$0")/.."
mkdir -p build
ffmpeg -v error -y -i app/src/main/assets/orbit.mp4 -vf 'scale=1920:1080,fps=30' \
    -color_primaries bt709 -color_trc bt709 -colorspace bt709 -c:v libx264 \
    -crf 19 -preset fast -pix_fmt yuv420p -c:a copy -movflags +faststart build/hd.mp4
