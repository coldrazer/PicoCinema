# Web Theater · 720p vs 4K

[Interactive comparison](https://coldrazer.github.io/PicoCinema/web-theater.html) · [v0.6.0 APK](https://github.com/coldrazer/PicoCinema/releases/tag/v0.6.0) · [Controller checks](web-controls/session.txt)

The [v0.6.0 log](web/session.txt) confirms a 3840 × 2160 WebView, a CSS pixel ratio of three and a matching RGBA hardware buffer imported by Vulkan. The [v0.5.0 log](baseline/web/session.txt) records a 1280 × 720 import. The controller test covered typing, demo playback, back and forward navigation, display teardown and both paused and playing local movie restoration.

## Results

| Web surface | Rate | Median | P95 | P99 | Longest | Over 25 ms |
|:---|---:|---:|---:|---:|---:|---:|
| v0.5.0 · 720p | 59.999 Hz | 16.667 ms | 17.135 ms | 17.539 ms | 20.248 ms | 0 |
| v0.6.0 · 4K | 59.999 Hz | 16.669 ms | 17.432 ms | 17.968 ms | 26.007 ms | 1 |

With nine times as many web pixels, the P99 submission interval changed from 17.539 to 17.968 ms (+2.4%). Both runs used the same 720p source. These are single runs per build after the emulator warmed up. Small differences may reflect ordinary run-to-run variation.

| Additional evidence | v0.5.0 | v0.6.0 |
|:---|---:|---:|
| Measured time | 120.002 s | 120.003 s |
| Completed loops in session | 5 | 5 |
| Web image changes | 4,295 | 4,300 |
| Main process PSS | [190.6 MiB](baseline/web/memory.txt) | [190.8 MiB](web/memory.txt) |
| PICO CLI system FPS | [59.98](baseline/web/pico.json) | [59.98](web/pico.json) |
| Submission traces | [720p CSV](baseline/web/frames.csv) | [4K CSV](web/frames.csv) |
| Run summaries | [720p](baseline/web/summary.json) | [4K](web/summary.json) |
| APK and device | [v0.5.0](baseline/web/device.json) | [v0.6.0](web/device.json) |
| Video quality counters | [v0.5.0](baseline/uhd-source.json) | [v0.6.0](uhd-source.json) |

Over a separate 20-second 4K H.264 test, WebView reported 0 dropped frames out of 481 on v0.5.0 and 0 out of 480 on v0.6.0.

**PICO CLI returned FAIL (SPR)** on both builds and provided no app FPS samples. OpenXR submission timing cannot establish displayed FPS or physical headset performance.

The 4K run crossed 25 ms once. [Interval 5,047](web/frames.csv#L5048) took 26.007 ms at 84.128 seconds. The app spent 23.898 ms in the OpenXR frame wait and 1.865 ms between returning from the wait and completing submission. The following interval took 9.419 ms. The trace does not identify the cause of the longer wait.

The [first baseline](baseline/startup-web/summary.json) began shortly after emulator boot. It had a 21.778 ms P99 and 44 intervals above 25 ms, 39 in the final 600 samples. We repeated the baseline before installing v0.6.0 and used that warm run for the comparison. The [original published v0.5.0 result](../pico-0.5.0/web/summary.json) was 17.583 ms P99 with one interval over 25 ms.

## What changed

Rust supplies the physical display size and density scale to the [Android bridge](../../app/src/main/java/dev/coldrazer/picocinema/WebBridge.java). The virtual display, [image reader](../../src/web.rs) and [Vulkan import](../../src/import.rs) use the same dimensions. The dashboard keeps a 1280 × 720 CSS layout at three physical pixels per CSS pixel on each axis. [Controller hits](../../src/panel.rs) address physical pixels. A single RGBA buffer now contains 31.64 MiB of pixels, up from 3.52 MiB, before alignment or buffering.

The OpenXR runtime still supplies 1920 × 1920 views per eye. The 4K texture covers only the cinema screen in that scene. Network conditions, player controls, the origin bar, aspect ratio and provider policies can all affect actual movie resolution. These tests do not verify paid services, DRM, physical headset clarity or performance.

## Test method

We used the same PICO Emulator AVD, ARM64 Android 36, system build 6.3.2, WebView version and bundled file. Both debug APKs contain release-optimized Rust. The runner compares the installed package hash against the APK on disk before launch. The APK hashes, system properties and clip digest are in each run's device file.

1. Launch the local player, open Web Theater and play the same muted 1280 × 720 H.264 *Orbit* clip. This keeps the source workload constant while changing the web render target.
2. Reset the app capture. Skip 180 intervals, then record 7,200 consecutive intervals between completed OpenXR submissions while PICO CLI runs for 120 seconds. Use nearest-rank percentiles. Intervals above 25 ms are counted strictly.
3. Check for playback midpoints and loops, changing WebView serials in each block of 120 submissions, Android hardware buffers on every sample and zero app-side CPU video upload bytes. A serial change identifies a different WebView image. It does not measure decoded movie frames.
4. Record the main app process PSS with Android dumpsys after capture. It is a point-in-time reading and excludes the separate browser renderer. The screenshot is a 1920 × 1080 spatial preview. Inspect the dimensions logged by WebView and Vulkan for render target evidence.

### Separate 4K source check

The [fixture](../../tools/uhd.sh) scales *Orbit* to 3840 × 2160 at 24 fps to increase decode load without adding detail. The [probe](../../tools/web_uhd.mjs) connects only to the debuggable app's bundled demo page via a temporary ADB forward. It replaces the video Blob in memory, starts muted playback, waits 1.8 seconds and samples the change in WebView's video quality counters over 20 seconds. The probe runs outside the submission capture. It does not require a test endpoint in the APK.

## Reproduce

Use a centered PICO emulator with no movie.mp4 override, PICO CLI, ADB, Python 3, Node.js 22 or later and FFmpeg with libx264. Use a new output directory for every run. Start with the older APK so the next install is an upgrade. Run the source probe with the bundled demo still open after each benchmark.

```sh
sh tools/uhd.sh
serial=emulator-5554
suite=build/web-comparison
old=build/PicoCinema-0.5.0-debug.apk
gh release download v0.5.0 --pattern '*.apk' --dir build
adb -s "$serial" install -r "$old"
python3 tools/benchmark.py "$serial" web "$suite/baseline" --apk "$old" --web-size 720p
node tools/web_uhd.mjs "$serial" > "$suite/baseline/uhd-source.json"

./gradlew :app:assembleDebug
adb -s "$serial" install -r app/build/outputs/apk/debug/app-debug.apk
python3 tools/benchmark.py "$serial" web "$suite"
node tools/web_uhd.mjs "$serial" > "$suite/uhd-source.json"
python3 tools/web_interaction.py "$serial" "$suite"
```

Run `python3 tools/web_report.py` to regenerate the Pages data from the checked-in traces. The [v0.5.0 notes](../pico-0.5.0/README.md) describe browser handoffs and controls.
