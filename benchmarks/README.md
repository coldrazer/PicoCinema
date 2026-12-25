# PicoCinema 0.3.0 · PICO Emulator results

[Overview](../README.md) · [Summary CSV](pico-0.3.0/summary.csv) · [720p trace](pico-0.3.0/720p24/frames.csv) · [1080p trace](pico-0.3.0/1080p30/frames.csv) · [Paused trace](pico-0.3.0/paused/frames.csv)

One run per scenario on the ARM64 PICO Emulator, guest 6.3.2, API 36, six CPU cores, 60 Hz, 1920 × 1920 per eye. The order was 720p24 with bundled WebVTT, paused with the transport panel visible, then a standalone 1080p30 MP4 without a caption file. The controller test ran separately.

Across the two playback tests, the app skipped **0 decoded frames** and AAudio reported **0 underruns** at the four completed loop boundaries. A separate test measured **333.7 ms median** and **467.7 ms worst case** from a seek request to the first replacement OpenXR submission across 15 seeks.

| Measurement | 720p · 24 fps | 1080p · 30 fps | Paused |
|:---|---:|---:|---:|
| OpenXR submissions per second | 60.00 | 60.00 | 60.00 |
| P99 interval | 17.45 ms | 17.51 ms | 17.72 ms |
| Longest interval | 19.67 ms | 22.06 ms | 21.09 ms |
| Intervals over 25 ms | 0 | 0 | 0 |
| Mean GPU time for both eyes | 0.781 ms | 0.791 ms | 0.795 ms |
| App memory (PSS) | 75.29 MiB | 100.41 MiB | 74.53 MiB |
| Median interval | 16.668 ms | 16.669 ms | 16.672 ms |
| P95 interval | 17.128 ms | 17.126 ms | 17.348 ms |
| App CPU (% of one core) | 16.24% | 18.80% | 8.57% |
| Activity launch | 80 ms | 99 ms | 83 ms |
| Movie frame changes per second | 23.873 | 29.825 | 0.000 |
| Skipped decoded frames | 0 | 0 | 0 |
| Completed loops | 2 | 2 | 0 |
| PCM frames in completed loops | 2304000 | 2304000 | 0 |
| Audio underruns in completed loops | 0 | 0 | 0 |

**APK** · 15.62 MiB · SHA-256 `a9e5d8f73c29045f5897834965822a9b965f5c08a04c8c36716e77882b901d3a`

## Interaction test

[Timeline screenshot](pico-0.3.0/controls/transport.png) · [Individual timings](pico-0.3.0/controls/timings.csv) · [App log](pico-0.3.0/controls/session.txt) · [Controller script](../tools/interaction.py)

Selected a local 1080p30 movie with SRT via controller ray. Tested pause, volume down and up, mute and restore, CC off and on, a timeline selection, and relative jumps. Switched back to the bundled film via the keyboard. The two movie opens are excluded from the seek summary.

Nine seeks while paused and six while playing used the same short test file. Timing starts in the app when it dispatches a decoder request and ends after the first OpenXR submission containing that request’s frame. The largest absolute timestamp difference was 27.272 ms. These measurements exclude input delivery and cannot measure display or audio latency. Clip length and keyframe placement affect seek cost.

## Previous version

| Test | 0.2.0 P99 | 0.3.0 P99 | 0.2.0 over 25 ms | 0.3.0 over 25 ms |
|:---|---:|---:|---:|---:|
| 720p24 | 17.453 ms | 17.453 ms | 0 | 0 |
| 1080p30 | 18.62 ms | 17.506 ms | 1 | 0 |
| paused | 19.02 ms | 17.723 ms | 1 | 0 |

[0.2.0 archive](pico-0.2.0/summary.csv) · The same emulator and source clip were used. Captions and the paused control panel are new workloads. Single runs do not establish a performance trend.

## Interpretation

- The app discarded 180 warmup intervals and measured the next 3,600 consecutive intervals between completed xrEndFrame calls. All long intervals are retained. Percentiles use nearest rank. Both active tests include film restarts. The app fetches timestamps from the previous use of each swapchain image. Stereo GPU timing spans the two eye passes and excludes composition.
- The included 720p24 short is 24 seconds long. The separate local MP4 is the same movie upscaled to 1080p30 by FFmpeg. It tests decoder load and app-specific storage. It adds no source detail. Both use stereo AAC at 48 kHz. The emulator selected c2.goldfish.h264.decoder and c2.android.aac.decoder. Physical headset hardware acceleration is unverified.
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
./tools/load-movie.sh "$serial" --demo
python3 tools/analyze.py "$out"
cp build/hd.mp4 "build/Orbit - Full HD.mp4"
ffmpeg -i assets/orbit.vtt build/Orbit.srt
./tools/add-movie.sh "$serial" "build/Orbit - Full HD.mp4" build/Orbit.srt
sleep 1
python3 tools/interaction.py "$serial" "$out"
python3 tools/report.py "$out" build/report.html
```

For just the report, run `python3 tools/report.py benchmarks/pico-0.3.0 build/report.html` after creating the build directory. Manual capture restarts with T. Watch for CAPTURE_READY in logcat, then use `adb -s emulator-5554 exec-out run-as dev.coldrazer.picocinema cat files/cinema.csv >frames.csv`.
