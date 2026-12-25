# PicoCinema 0.4.0 · PICO Emulator results

[Overview](../README.md) · [Summary CSV](pico-0.4.0/summary.csv) · [720p trace](pico-0.4.0/720p24/frames.csv) · [1080p trace](pico-0.4.0/1080p30/frames.csv) · [4K trace](pico-0.4.0/2160p24/frames.csv) · [Paused trace](pico-0.4.0/paused/frames.csv)

One run per scenario on the ARM64 PICO Emulator, guest 6.3.2, API 36, six CPU cores, 60 Hz, 1920 × 1920 per eye. The order was 720p24 with bundled WebVTT, paused with the transport panel visible, then local 1080p30 and 2160p24 files without captions. The controller test ran separately.

The median 1080p seek took **233.3 ms**, down **30.1%** from 333.7 ms in Phase 3. The longest of 15 seeks went from 467.7 to 334.0 ms. Timing ends at the first OpenXR submission with the replacement frame. The separate 4K trial took **383.7 ms median** and **484.4 ms maximum** over 15 seeks. The largest timestamp error was 32.355 ms.

All **14,400 sampled intervals** used imported hardware buffers. The app recorded **0 intervals over 25 ms**, **0 skipped video serials** and **0 audio xruns** across 6 completed loops.

| Measurement | 720p · 24 fps | 1080p · 30 fps | 4K · 24 fps | Paused |
|:---|---:|---:|---:|---:|
| OpenXR submissions per second | 60.00 | 60.00 | 60.00 | 60.00 |
| P99 interval | 18.590 ms | 18.570 ms | 18.395 ms | 19.077 ms |
| Longest interval | 21.452 ms | 21.998 ms | 22.149 ms | 24.772 ms |
| Intervals over 25 ms | 0 | 0 | 0 | 0 |
| Movie frame changes per second | 23.873 | 29.842 | 23.807 | 0.000 |
| Skipped video serials | 0 | 0 | 0 | 0 |
| Mean GPU time for both eyes | 0.717 ms | 0.711 ms | 0.710 ms | 0.737 ms |
| App CPU, one core = 100% | 13.35% | 13.18% | 12.46% | 10.03% |
| App memory (PSS) | 56.15 MiB | 56.62 MiB | 56.61 MiB | 55.54 MiB |
| Median interval | 16.664 ms | 16.663 ms | 16.665 ms | 16.681 ms |
| P95 interval | 17.736 ms | 17.768 ms | 17.695 ms | 18.260 ms |
| Mean CPU draw | 0.188 ms | 0.199 ms | 0.165 ms | 0.113 ms |
| Activity launch | 85 ms | 78 ms | 91 ms | 90 ms |
| Completed loops | 2 | 2 | 2 | 0 |
| PCM frames in complete loops | 2,304,000 | 2,304,000 | 2,304,000 | 0 |
| AAudio xruns in complete loops | 0 | 0 | 0 | 0 |
| Intervals using hardware buffers | 3600 | 3600 | 3600 | 3600 |
| Peak CPU video bytes per frame | 0 | 0 | 0 | 0 |

**APK** · 15.80 MiB · SHA-256 `961065a116bc7fc3436bcd02e97d78a8fe463edb20847fd04ac9954587f21204`

## Hardware buffer verification

All four logs show MediaCodec surface output and Vulkan import. Each sampled submission has `ahb=true` and `host_video_bytes=0`. These fields record ownership of a surface image and the length of the app’s decoded video byte vector. Repeated frames count once per submission. This verifies the application path. Memory traffic inside the emulator, compositor or driver is unmeasured.

For a separate troubleshooting run, create an empty `force-yuv` file in the app’s external files directory and restart. This selects copied YUV and disables the dynamic light spill. Remove that file and restart before collecting the benchmark. The analyzer checks every Phase 4 row for direct import.

## Interaction test

[Timeline screenshot](pico-0.4.0/controls/transport.png) · [Individual timings](pico-0.4.0/controls/timings.csv) · [App log](pico-0.4.0/controls/session.txt) · [Controller script](../tools/interaction.py)

Selected a local 1080p30 movie with SRT via controller ray. Tested pause, volume down and up, mute and restore, CC off and on, a timeline selection, and relative jumps. Switched back to the bundled film via the keyboard. The two movie opens are excluded from the seek summary.

Nine seeks while paused and six while playing used the same short test file. Timing starts in the app when it dispatches a decoder request and ends after the first OpenXR submission containing that request’s frame. The largest absolute timestamp difference was 28.543 ms. These measurements exclude input delivery and cannot measure display or audio latency. Clip length and keyframe placement affect seek cost.

[4K timings](pico-0.4.0/controls-4k/timings.csv) · [4K interaction log](pico-0.4.0/controls-4k/session.txt)

The 4K trial used the same timeline and jump sequence on the local 2160p24 startup file. Both 15-seek trials logged decoder reuse on every request. The 4K encode has up to 96 frames between keyframes. Differences in frame rate and keyframe spacing affect the amount of decoding required.

## Phase 3 → Phase 4

| Scene | P99 interval | Peak interval | CPU draw | Stereo GPU | App CPU | App PSS |
|:---|---:|---:|---:|---:|---:|---:|
| 720p24 | 17.453 → 18.59 ms | 19.673 → 21.452 ms | 0.068 → 0.188 ms | 0.781 → 0.717 ms | 16.24 → 13.35% | 75.29 → 56.15 MiB |
| 1080p30 | 17.506 → 18.57 ms | 22.06 → 21.998 ms | 0.11 → 0.199 ms | 0.791 → 0.711 ms | 18.8 → 13.18% | 100.41 → 56.62 MiB |
| paused | 17.723 → 19.077 ms | 21.094 → 24.772 ms | 0.038 → 0.113 ms | 0.795 → 0.737 ms | 8.57 → 10.03% | 74.53 → 55.54 MiB |

[Phase 3 frames](pico-0.3.0/summary.csv) · [Phase 3 seeks](pico-0.3.0/controls/timings.csv) · [Phase 2 archive](pico-0.2.0/summary.csv)

The baseline comes from the previous release. The three common scenes have matching movie hashes, guest version, ABI, virtual core count and CLI version. The neutral camera after the emulator restart changed the view angle slightly, so the control coordinates were recalibrated. Seek targets vary slightly with input timing. Phase 3 could not open 4K files. One run per build cannot establish a trend or separate the impact of the room from the change in playback path.

## Interpretation

- The app discarded 180 warmup intervals and measured the next 3,600 consecutive intervals between completed xrEndFrame calls. All long intervals are retained. Percentiles use nearest rank. All three active tests include film restarts. The app fetches timestamps from the previous use of each swapchain image. Stereo GPU timing spans the two eye passes and excludes composition.
- The included 720p24 short is 24 seconds long. FFmpeg upscaled it to 1080p30 and 3840 × 2160 at 24 fps to increase decode load without adding source detail. All three use stereo AAC at 48 kHz. The emulator selected c2.goldfish.h264.decoder and c2.android.aac.decoder. Physical headset hardware acceleration is unverified.
- Movie rate counts changes in the video frame serial between submissions, including loop overhead. The same video frame normally appears in two or three headset submissions. Skipped serials count decoded frames missed by the app’s sampled submissions. These data cannot measure physical display drops or photon timing.
- The media clock is sampled after submission. The optional timestamp difference column in the summary measures video frame age relative to this clock, excluding cross-loop timestamp discontinuities. It does not measure lip sync. AAudio counters cover complete film loops from process start. The pause test holds a decoded frame and pauses the audio stream.
- App CPU uses process user and system ticks over elapsed guest uptime bracketing the separate 60-second profiler process. App PSS comes from dumpsys meminfo after sampling. The launch field is Android TotalTime for a process restart with warm caches. Run-to-run variability is unknown.
- PICO CLI 1.0.0 reported no application FPS samples and marked the runtime-only SPR check FAIL against a 90 FPS fallback. Raw profiler reports are included. The emulator does not establish headset thermals, physical audio latency or display performance.

## Reproduce

Use a dedicated PICO AVD with the default centered camera, no local startup file and an empty library, the installed matching APK, Python 3, ADB, PICO CLI 1.0.0 and FFmpeg with libx264. Run from the project root. The movie loader keeps the prior file as a timestamped backup on the device. The output directory must be new. The interaction script uses right controller ray positions calibrated for this emulator and leaves the imported sample in the Movies folder. Leave the theater focused.

```sh
pico-cli emulator status
serial=emulator-5554
out=build/repeat
./tools/load-movie.sh "$serial" --demo
python3 tools/benchmark.py "$serial" 720p24 "$out"
python3 tools/benchmark.py "$serial" paused "$out"
./tools/fixture.sh
./tools/load-movie.sh "$serial" build/hd.mp4
python3 tools/benchmark.py "$serial" 1080p30 "$out"
./tools/uhd.sh
./tools/load-movie.sh "$serial" build/uhd.mp4
python3 tools/benchmark.py "$serial" 2160p24 "$out"
python3 tools/interaction.py "$serial" "$out" --uhd
./tools/load-movie.sh "$serial" --demo
python3 tools/analyze.py "$out"
cp build/hd.mp4 "build/Orbit - Full HD.mp4"
ffmpeg -i assets/orbit.vtt build/Orbit.srt
./tools/add-movie.sh "$serial" "build/Orbit - Full HD.mp4" build/Orbit.srt
sleep 1
python3 tools/interaction.py "$serial" "$out"
python3 tools/report.py "$out" build/report.html
```

For just the report, run `python3 tools/report.py benchmarks/pico-0.4.0 build/report.html` after creating the build directory. Manual capture restarts with T. Watch for CAPTURE_READY in logcat, then use `adb -s emulator-5554 exec-out run-as dev.coldrazer.picocinema cat files/cinema.csv >frames.csv`.
