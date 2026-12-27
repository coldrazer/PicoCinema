# PicoCinema benchmarks

**[4K Web Theater · v0.6.0 vs v0.5.0](pico-0.6.0/README.md)** · [Interactive comparison](https://coldrazer.github.io/PicoCinema/web-theater.html) · [4K trace](pico-0.6.0/web/frames.csv) · [720p trace](pico-0.6.0/baseline/web/frames.csv)

[Original v0.5.0 measurements and compatibility](pico-0.5.0/README.md)

## Local playback · 0.4.1 · Frame pacing and 4K seeking

[Interactive report](https://coldrazer.github.io/PicoCinema/benchmarks.html) · [Phase 3](pico-0.3.0/summary.csv) · [Phase 4](pico-0.4.0/summary.csv) · [0.4.1](pico-0.4.1/summary.csv) · [Comparison CSV](pico-0.4.1/comparison.csv)

P99 submission intervals fell below the Phase 3 result in every shared scene. At 4K, P99 fell from 18.395 to 17.447 ms compared with Phase 4. The PICO Emulator recorded **28,800 intervals** across four two-minute runs, with **3 over 25 ms** (all while paused), 0 skipped video serials and 0 audio xruns at 15 completed loop boundaries.

| Scene | Metric | Phase 3 | Phase 4 | **4.1** |
|:---|:---|---:|---:|---:|
| 720p · 24 fps | P99 · ms | 17.453 | 18.590 | 17.321 |
| 1080p · 30 fps | P99 · ms | 17.506 | 18.570 | 17.433 |
| 4K · 24 fps | P99 · ms | — | 18.395 | 17.447 |
| Paused | P99 · ms | 17.723 | 19.077 | 17.601 |

### Full run and matched windows

| Measurement | 720p · 24 fps | 1080p · 30 fps | 4K · 24 fps | Paused |
|:---|---:|---:|---:|---:|
| Minute 1 P99 · ms | 17.142 | 17.433 | 17.501 | 17.646 |
| Minute 2 P99 · ms | 17.398 | 17.433 | 17.411 | 17.547 |
| Full P99 · ms | 17.321 | 17.433 | 17.447 | 17.601 |
| Peak · ms | 17.915 | 18.427 | 22.441 | 32.111 |
| Intervals over 25 ms | 0 | 0 | 0 | 3 |

Phase 3 and Phase 4 are the original archived traces, each 3,600 intervals long. The new capture takes 7,200 intervals on the same ARM64 PICO Emulator, guest 6.3.2, Android API 36, six vCPUs and a 60 Hz display. Each column above uses nearest-rank percentiles calculated directly from its own intervals. The two halves overlap the full trace and are not independent trials. The scripts check guest settings and MP4 hashes for the shared workloads. The Phase 3 camera angle differs slightly. The 4K input exceeds the Phase 3 limit.

## Investigation

**Wake timing.** At 1080p, P99 between returns from `xrWaitFrame` rose from 17.460 to 18.364 ms between Phase 3 and Phase 4. To reconstruct that interval, subtract the current `after_wait_ms` from `submit_ms` and add the preceding `after_wait_ms`. Only the first row lacks a predecessor. These values capture runtime and scheduling variation. They cannot identify an individual system thread as the cause.

**Vulkan work.** The Phase 4 renderer rebuilt descriptors and recorded both eyes for each surface submission. A diagnostic 4K run observed 22 distinct buffers in the first 65 decoded frames, exceeding the previous 12-entry import cache. The new [renderer](../src/gpu.rs) retains up to 32 imports and caches commands per swapchain image and texture. The [binding cache](../src/import.rs) uses weak keys and replaces descriptors after the image fence retires. Reusing commands still updates the camera, panel geometry and indirect draw count.

**Timing tradeoff.** At 60 Hz, the player briefly waits before reading head pose to smooth out early wakeups. This used 2.56–2.64 ms on average across the runs. The wait is included in the measured intervals. Higher refresh modes above 66.7 Hz bypass this step. The [pacer](../src/pacing.rs) tracks the runtime period, limits the requested sleep to a quarter of a period, and resets after a large timing discontinuity, refresh change or heavy frame. Scheduler oversleep is possible. Additional CPU time before view location reduces the remaining frame budget. End-to-end headset latency was not measured.

| Scene | Metric | Phase 3 | Phase 4 | **4.1** |
|:---|:---|---:|---:|---:|
| 720p · 24 fps | Wake P99 · ms | 17.416 | 18.409 | 17.820 |
| 720p · 24 fps | CPU draw P99 · ms | 0.112 | 0.675 | 0.085 |
| 720p · 24 fps | Stereo GPU mean · ms | 0.781 | 0.717 | 0.714 |
| 720p · 24 fps | App CPU · % | 16.240 | 13.350 | 12.140 |
| 720p · 24 fps | App PSS · MiB | 75.290 | 56.150 | 57.460 |
| 1080p · 30 fps | Wake P99 · ms | 17.460 | 18.364 | 18.071 |
| 1080p · 30 fps | CPU draw P99 · ms | 0.199 | 0.572 | 0.095 |
| 1080p · 30 fps | Stereo GPU mean · ms | 0.791 | 0.711 | 0.722 |
| 1080p · 30 fps | App CPU · % | 18.800 | 13.180 | 12.390 |
| 1080p · 30 fps | App PSS · MiB | 100.410 | 56.620 | 57.780 |
| 4K · 24 fps | Wake P99 · ms | — | 18.269 | 17.966 |
| 4K · 24 fps | CPU draw P99 · ms | — | 0.708 | 0.088 |
| 4K · 24 fps | Stereo GPU mean · ms | — | 0.710 | 0.715 |
| 4K · 24 fps | App CPU · % | — | 12.460 | 11.900 |
| 4K · 24 fps | App PSS · MiB | — | 56.610 | 54.430 |
| Paused | Wake P99 · ms | 17.684 | 19.035 | 18.629 |
| Paused | CPU draw P99 · ms | 0.096 | 0.405 | 0.116 |
| Paused | Stereo GPU mean · ms | 0.795 | 0.737 | 0.726 |
| Paused | App CPU · % | 8.570 | 10.030 | 8.940 |
| Paused | App PSS · MiB | 74.530 | 55.540 | 56.550 |

P99 values for separate portions of a frame cannot be added. This is a comparison of complete builds with one run per configuration. The changes shipped together, so the data cannot attribute the improvement to a single optimization.

### Phase 4.1 measurements

| Measurement | 720p · 24 fps | 1080p · 30 fps | 4K · 24 fps | Paused |
|:---|---:|---:|---:|---:|
| OpenXR submissions per second | 60.000 | 60.000 | 59.999 | 59.974 |
| Movie frame changes per second | 23.845 | 29.787 | 23.770 | 0.000 |
| Skipped video serials | 0 | 0 | 0 | 0 |
| Median interval · ms | 16.669 | 16.666 | 16.671 | 16.666 |
| P95 interval · ms | 17.013 | 17.100 | 17.111 | 17.244 |
| Mean pacing delay · ms | 2.557 | 2.602 | 2.597 | 2.641 |
| P99 pacing delay · ms | 3.359 | 3.467 | 3.567 | 3.994 |
| P99 work after pacing · ms | 0.541 | 0.533 | 0.536 | 0.942 |
| Vulkan command recordings | 30 | 30 | 30 | 0 |
| Hardware buffer intervals | 7200 | 7200 | 7200 | 7200 |
| Peak CPU video bytes per frame | 0 | 0 | 0 | 0 |
| Completed loops | 5 | 5 | 5 | 0 |
| PCM frames in complete loops | 5760000 | 5760000 | 5760000 | 0 |
| AAudio xruns in complete loops | 0 | 0 | 0 | 0 |

[720p24](pico-0.4.1/720p24/frames.csv) · [Paused](pico-0.4.1/paused/frames.csv) · [1080p30](pico-0.4.1/1080p30/frames.csv) · [2160p24](pico-0.4.1/2160p24/frames.csv)

The recording count covers only the measured intervals after warmup. `pace_ms` includes actual elapsed time through the pacing step. Work after pacing is `after_wait_ms` minus `pace_ms`. The app uses the same capture boundaries in all versions.

**APK** · 15.80 MiB · SHA-256 `81bbbd83ad77142b381a020e1cac032b81f9c7ede38a40e883ea35e12473bc67`

## Hardware buffer verification

All four logs show MediaCodec surface output and Vulkan import. Each sampled submission has `ahb=true` and `host_video_bytes=0`. These fields record ownership of a surface image and the length of the app’s decoded video byte vector. Repeated frames count once per submission. This verifies the application path. Memory traffic inside the emulator, compositor or driver is unmeasured.

For a separate troubleshooting run, create an empty `force-yuv` file in the app’s external files directory and restart. This selects copied YUV and disables the dynamic light spill. Remove that file and restart before collecting the benchmark. The analyzer checks every Phase 4 row for direct import.

## Remaining spikes

Every interval above 25 ms is included below and in the [outlier CSV](pico-0.4.1/spikes.csv). The three paused outliers spent 29.69–31.59 ms inside `xrWaitFrame`. Pacing took less than 0.003 ms in each. CPU drawing took at most 0.083 ms in those three intervals. This locates the wait within the frame, but does not identify the underlying scheduler or runtime cause.

| Scene | Interval | Total · ms | XR wait · ms | Pacing · ms | CPU draw · ms |
|:---|---:|---:|---:|---:|---:|
| Paused | 6 | 30.092 | 29.687 | 0.003 | 0.034 |
| Paused | 14 | 32.019 | 31.588 | 0.001 | 0.030 |
| Paused | 5313 | 32.111 | 29.876 | 0.002 | 0.083 |

## Seeking

Median 4K seek time fell **13.1%**, from 383.7 to **333.4 ms**. Each seek test used nine paused and six playing requests. Timing ends at the first OpenXR submission with the replacement frame. **Two playing 4K seeks took about a second**, raising the longest wait from 484.45 to 1,067.39 ms.

| Scene | Metric | Phase 3 | Phase 4 | **4.1** |
|:---|:---|---:|---:|---:|
| 1080p · 30 fps | Median seek · ms | 333.674 | 233.308 | 183.149 |
| 1080p · 30 fps | Longest seek · ms | 467.731 | 334.033 | 867.452 |
| 4K · 24 fps | Median seek · ms | — | 383.655 | 333.434 |
| 4K · 24 fps | Longest seek · ms | — | 484.450 | 1067.388 |

| Scene | Metric | Phase 3 | Phase 4 | **4.1** |
|:---|:---|---:|---:|---:|
| 1080p · 30 fps | Paused median · ms | 333.461 | 232.999 | 166.078 |
| 1080p · 30 fps | Playing median · ms | 376.048 | 254.928 | 775.680 |
| 1080p · 30 fps | Max PTS error · ms | 27.272 | 28.543 | 31.313 |
| 4K · 24 fps | Paused median · ms | — | 482.844 | 333.434 |
| 4K · 24 fps | Playing median · ms | — | 350.319 | 350.048 |
| 4K · 24 fps | Max PTS error · ms | — | 32.355 | 39.167 |

[1080p requests](pico-0.4.1/controls/timings.csv) · [4K requests](pico-0.4.1/controls-4k/timings.csv) · [All releases](pico-0.4.1/seeks.csv)

Both trials start at the previous sync sample. The decoder now skips pre-target access units containing only non-reference H.264 slices. It preserves reference pictures, unknown framing, metadata and target frames. See the [parser and tests](../src/playback.rs) and [H.264 section 7.4.1](https://www.itu.int/rec/T-REC-H.264). The media log records skipped preroll samples as `disposable`. These deliberate omissions during seeking are separate from skipped serials during steady playback.

### 4K repeatability

In the first run, requests 10 and 12 took 1,000.347 and 1,067.388 ms. The [media log](pico-0.4.1/controls-4k/session.txt) shows 981 and 1,057 ms from the decoder reset log to the first decoded preview. The OpenXR submission followed 12 and 6 ms later. The new parser omitted 33 and 39 pre-target pictures, respectively. These logs locate the delay on the media path but cannot separate codec, scheduling or buffer availability costs.

The primary comparison uses the first 15-request trial. Two additional app launches repeated the same sequence. [All three runs](pico-0.4.1/seek-repeats.csv) retain their original order.

| 4K launch | Median · ms | Longest · ms | Maximum error · ms |
|:---|---:|---:|---:|
| [1](pico-0.4.1/controls-4k/timings.csv) | 333.434 | 1067.388 | 39.167 |
| [2](pico-0.4.1/controls-4k-2/timings.csv) | 333.99 | 1168.712 | 39.459 |
| [3](pico-0.4.1/controls-4k-3/timings.csv) | 283.127 | 934.025 | 36.813 |

### Same-session retest

After the main trials, the original signed 0.4.0 APK was reinstalled, followed by the 0.4.1 APK. Each ran 15 seeks on the 4K clip and then 15 on the 1080p clip with process restarts. The harness checks the installed APK against the supplied binary and its archived hash. [Retest data](pico-0.4.1/recheck/results.csv) include the SHA-256 values. The original baselines remain unchanged.

| Release | Input | Median · ms | Playing median · ms | Longest · ms |
|:---|:---|---:|---:|---:|
| 0.4.0 | [4K](pico-0.4.1/recheck/0.4.0/controls-4k/timings.csv) | 400.013 | 350.481 | 517.683 |
| 0.4.0 | [1080p](pico-0.4.1/recheck/0.4.0/controls/timings.csv) | 234.126 | 292.663 | 1017.416 |
| 0.4.1 | [4K](pico-0.4.1/recheck/0.4.1/controls-4k/timings.csv) | 316.853 | 300.023 | 1050.024 |
| 0.4.1 | [1080p](pico-0.4.1/recheck/0.4.1/controls/timings.csv) | 166.665 | 708.470 | 851.306 |

On the original 0.4.0 build one 1080p request also exceeded one second in this retest. The primary 0.4.1 test had a higher 1080p playing median than the archive. This variation limits conclusions about worst-case performance.

The controller selected a local 1080p30 movie with SRT subtitles, toggled captions, paused, adjusted volume, muted and resumed. The 4K run used a local 2160p24 startup file. Both tests used a timeline selection followed by ten-second jumps. Each logged 15 decoder reuses. The summary excludes movie opens, input delivery, audio restart time and display latency. Targets differ slightly with input timing. The 4K encode allows up to 96 frames between keyframes. Results depend on keyframe spacing and the number of disposable pictures.

## Interpretation

- The app discarded 180 warmup intervals and measured the next 7,200 consecutive intervals between completed xrEndFrame calls. All long intervals are retained. Percentiles use nearest rank. All three active tests include film restarts. The app fetches timestamps from the previous use of each swapchain image. Stereo GPU timing spans the two eye passes and excludes composition.
- The included 720p24 short is 24 seconds long. FFmpeg upscaled it to 1080p30 and 3840 × 2160 at 24 fps to increase decode load without adding source detail. All three use stereo AAC at 48 kHz. The emulator selected c2.goldfish.h264.decoder and c2.android.aac.decoder. Physical headset hardware acceleration is unverified.
- Movie rate counts changes in the video frame serial between submissions, including loop overhead. The same video frame normally appears in two or three headset submissions. Skipped serials count decoded frames missed by the app’s sampled submissions. These data cannot measure physical display drops or photon timing.
- The media clock is sampled after submission. The optional timestamp difference column in the summary measures video frame age relative to this clock, excluding cross-loop timestamp discontinuities. It does not measure lip sync. AAudio counters cover complete film loops from process start. The pause test holds a decoded frame and pauses the audio stream.
- App CPU uses process user and system ticks over elapsed guest uptime bracketing the separate 120-second profiler process. App PSS comes from dumpsys meminfo after sampling. The launch field is Android TotalTime for a process restart with warm caches. Run-to-run variability is unknown.
- PICO CLI 1.0.0 reported no application FPS samples and marked the runtime-only SPR check FAIL against a 90 FPS fallback. Raw profiler reports are included. The emulator does not establish headset thermals, physical audio latency or display performance.

## Reproduce

Use a dedicated PICO AVD with the default centered camera, no local startup file and an empty library, the installed matching APK, Python 3.12+, ADB, PICO CLI 1.0.0 and FFmpeg with libx264. Run from the project root. The movie loader keeps the prior file as a timestamped backup on the device. The output directory must be new. The interaction script uses right controller ray positions calibrated for this emulator and leaves the imported sample in the Movies folder. Leave the theater focused.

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
python3 tools/interaction.py "$serial" "$out" --uhd --trial 2
python3 tools/interaction.py "$serial" "$out" --uhd --trial 3
./tools/load-movie.sh "$serial" --demo
python3 tools/analyze.py "$out"
cp build/hd.mp4 "build/Orbit - Full HD.mp4"
ffmpeg -i assets/orbit.vtt build/Orbit.srt
./tools/add-movie.sh "$serial" "build/Orbit - Full HD.mp4" build/Orbit.srt
sleep 1
python3 tools/interaction.py "$serial" "$out"
python3 tools/compare.py "$out"
python3 tools/report.py "$out" build/report.html
```

The comparison checks exact file hashes against the archived inputs. FFmpeg builds can produce different bitstreams. If those checks fail, use the individual summary from `analyze.py` and document the new fixture before making comparisons.

For just the report, run `python3 tools/report.py benchmarks/pico-0.4.1 build/report.html` after creating the build directory. Manual capture restarts with T. Watch for CAPTURE_READY in logcat, then use `adb -s emulator-5554 exec-out run-as dev.coldrazer.picocinema cat files/cinema.csv >frames.csv`.
