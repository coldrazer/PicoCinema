# PicoCinema 0.2.0 · PICO Emulator results

[Overview](../README.md) · [Summary CSV](pico-0.2.0/summary.csv) · [720p trace](pico-0.2.0/720p24/frames.csv) · [1080p trace](pico-0.2.0/1080p30/frames.csv) · [Paused trace](pico-0.2.0/paused/frames.csv)

The final debug-signed APK ran on a single ARM64 PICO Emulator with guest 6.3.2, Android API 36, six virtual cores, 60 Hz refresh and two 1920 × 1920 eye views. Each case ran once. The order was 720p, paused, then 1080p. A separate trial found an audio underrun when looping and led to a change in how the player drains the stream. All results below use the rebuilt APK.

| Measurement | Paused | 720p24 | 1080p30 |
|---|---:|---:|---:|
| OpenXR submissions / s | 59.979 | 60.0 | 60.0 |
| Movie frame changes / s | 0.0 | 23.874 | 29.825 |
| Video serials skipped | 0 | 0 | 0 |
| Median interval (ms) | 16.676 | 16.668 | 16.667 |
| P95 interval (ms) | 18.166 | 17.141 | 17.668 |
| P99 interval (ms) | 19.02 | 17.453 | 18.62 |
| Peak interval (ms) | 32.986 | 18.735 | 25.635 |
| Intervals above 25 ms | 1 | 0 | 1 |
| Mean draw call (ms) | 0.052 | 0.067 | 0.103 |
| Mean wait return to submission (ms) | 0.474 | 0.314 | 0.37 |
| Mean stereo GPU timing (ms) | 0.767 | 0.758 | 0.763 |
| App CPU (% of one core) | 9.66 | 16.43 | 19.41 |
| App PSS (MiB) | 73.52 | 74.23 | 99.29 |
| Activity launch (ms) | 91 | 112 | 101 |
| Complete loops logged | 0 | 2 | 2 |
| PCM frames written in complete loops | 0 | 2304000 | 2304000 |
| Audio xruns reported in complete loops | 0 | 0 | 0 |

**APK** · 14.75 MiB · SHA-256 `3408387db119e0a131eb5cfe8f6a237dec334e042bf06525f6bbb9256b61dcbf`

## Interpretation

- The app discarded 180 warmup intervals and measured the next 3,600 consecutive intervals between completed xrEndFrame calls. All long intervals are retained. Percentiles use nearest rank. Both active tests include film restarts. The app fetches timestamps from the previous use of each swapchain image. Stereo GPU timing spans the two eye passes and excludes composition.
- The included 720p24 short is 24 seconds long. The separate local MP4 is the same movie upscaled to 1080p30 by FFmpeg. It tests decoder load and app-specific storage. It adds no source detail. Both use stereo AAC at 48 kHz. The emulator selected c2.goldfish.h264.decoder and c2.android.aac.decoder. Physical headset hardware acceleration is unverified.
- Movie rate counts changes in the video frame serial between submissions, including loop overhead. The same video frame normally appears in two or three headset submissions. Skipped serials count decoded frames missed by the app’s sampled submissions. These data cannot measure physical display drops or photon timing.
- The media clock is sampled after submission. The optional timestamp difference column in the summary measures video frame age relative to this clock, excluding cross-loop timestamp discontinuities. It does not measure lip sync. AAudio counters cover complete film loops from process start. The pause test holds a decoded frame and pauses the audio stream.
- App CPU uses process user and system ticks over elapsed guest uptime bracketing the separate 60-second profiler process. App PSS comes from dumpsys meminfo after sampling. The launch field is Android TotalTime for a process restart with warm caches. Run-to-run variability is unknown.
- PICO CLI 1.0.0 reported no application FPS samples and marked the runtime-only SPR check FAIL against a 90 FPS fallback. Raw profiler reports are included. The emulator does not establish headset thermals, physical audio latency or display performance.

## Reproduce

Use a dedicated PICO AVD, the installed matching APK, Python 3, ADB, PICO CLI 1.0.0 and FFmpeg with libx264. Run from the project root. The movie loader keeps the prior file as a timestamped backup on the device. The output directory must be new. Leave the theater focused.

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
python3 tools/report.py "$out" build/report.html
```

For just the report, run `python3 tools/report.py benchmarks/pico-0.2.0 build/report.html` after creating the build directory. Manual capture restarts with T. Watch for CAPTURE_READY in logcat, then use `adb -s emulator-5554 exec-out run-as dev.coldrazer.picocinema cat files/cinema.csv >frames.csv`.
