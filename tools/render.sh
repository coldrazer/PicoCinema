#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build
rustc --edition=2021 -O tools/orbit.rs -o build/orbit
build/orbit | ffmpeg -v error -y -f rawvideo -pix_fmt rgb24 -s 1280x720 -r 24 -i - -i "${1:?24-second WAV}" -c:v libx264 -crf 17 -preset fast -g 48 -pix_fmt yuv420p -colorspace bt709 -vf scale=out_color_matrix=bt709 -af 'volume=7dB,afade=t=in:d=0.25,afade=t=out:st=23.75:d=0.25' -ar 48000 -ac 2 -c:a aac -b:a 160k -movflags +faststart -t 24 app/src/main/assets/orbit.mp4
