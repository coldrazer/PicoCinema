#!/bin/sh
# Same source as 720p, higher decode load. No additional image detail.
set -eu
cd "$(dirname "$0")/.."
mkdir -p build
ffmpeg -v error -y -i app/src/main/assets/orbit.mp4 -vf scale=3840:2160 \
    -color_primaries bt709 -color_trc bt709 -colorspace bt709 -c:v libx264 \
    -pix_fmt yuv420p -preset veryfast -crf 20 -g 96 -c:a copy -movflags +faststart build/uhd.mp4
