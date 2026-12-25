<p align="center">
  <a href="https://coldrazer.github.io/PicoCinema/"><img src="docs/media/picocinema.webp" width="100%" alt="PicoCinema"></a>
</p>

<p align="center">
  <strong>A private movie theater for PICO</strong><br>
  Watch local movies up to 4K in a head-tracked VR auditorium.<br>Native Rust · OpenXR · Vulkan
</p>

<p align="center">
  <strong><a href="https://github.com/coldrazer/PicoCinema/releases/download/v0.4.1/PicoCinema-0.4.1-debug.apk">Download APK</a></strong>
  &nbsp; · &nbsp; <a href="https://coldrazer.github.io/PicoCinema/#preview">Watch preview</a>
  &nbsp; · &nbsp; <a href="#quick-start">Quick start</a>
  &nbsp; · &nbsp; <a href="https://coldrazer.github.io/PicoCinema/benchmarks.html">Benchmarks</a>
  &nbsp; · &nbsp; <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <sub><a href="https://github.com/coldrazer/PicoCinema/releases/tag/v0.4.1">v0.4.1</a> &nbsp; / &nbsp; Android ARM64 &nbsp; / &nbsp; 15.80 MiB &nbsp; / &nbsp; Debug build &nbsp; / &nbsp; <a href="LICENSE">Apache 2.0</a></sub>
</p>

## Inside the theater

Take a seat ten meters from a 13.4-meter screen. Light from the film spills across the velvet seats and gathered curtains. Brass sconces and aisle lights lead down to the stage. The room stays fixed as you look around, with a separate view for each eye.

[![The new auditorium playing Orbit in the PICO Emulator](benchmarks/pico-0.4.1/720p24/theater.png)](https://coldrazer.github.io/PicoCinema/benchmarks.html)

*PICO Emulator capture · [Compare the two auditoriums](https://coldrazer.github.io/PicoCinema/benchmarks.html) · [Watch the controls in action](https://coldrazer.github.io/PicoCinema/#preview)*

### New in 0.4.1

- **4K playback** supports local 3840 × 2160 H.264 movies with AAC audio. Playback stays on the device and works offline.
- **Zero-copy video textures** let Vulkan sample the decoder’s Android hardware buffers directly. The app avoids copying decoded pixels through CPU memory. Driver and emulator internals are outside this guarantee.
- **Smoother frame pacing** reuses Vulkan commands and descriptors for returning decoder buffers. The renderer filters early wakeups before locating the views.
- **Faster seeking** skips disposable H.264 pictures before the target when the player can identify them safely.

## Quick start

Download the [debug-signed APK](https://github.com/coldrazer/PicoCinema/releases/download/v0.4.1/PicoCinema-0.4.1-debug.apk) and [SHA-256 checksum](https://github.com/coldrazer/PicoCinema/releases/download/v0.4.1/PicoCinema-0.4.1-debug.apk.sha256). Use an ARM64 PICO environment with OpenXR and Vulkan 1.1. This build has been tested in the PICO Emulator. Physical headset testing is pending.

From the download folder, run these commands with Android Platform Tools installed. Replace `emulator-5554` with the serial shown by `adb devices`.

```sh
adb devices
adb -s emulator-5554 install -r PicoCinema-0.4.1-debug.apk
```

Open **PicoCinema** from the launcher. The included short *Orbit* starts automatically on a fresh install. The controls appear for five seconds and stay open when paused. Pull the trigger over the picture to pause and show them again.

## Add a movie

Use a **2D H.264 MP4** up to **3840 × 2160** on a compatible decoder with mono or stereo AAC, or no audio. From a computer with ADB, copy each title into the library. The subtitle argument is optional.

```sh
git clone https://github.com/coldrazer/PicoCinema.git
cd PicoCinema
./tools/add-movie.sh emulator-5554 "/path/Example.mp4" "/path/Example.srt"
```

The helper relaunches the theater. Choose **Movies** and select the title. The helper accepts filenames with English letters, numbers, spaces, dots, hyphens and underscores. It refuses to replace an existing title.

### In the headset

Aim either controller at the panel and pull the trigger to select. The gold dot shows the target.

| Action | Controller | Emulator keyboard |
|:---|:---|:---|
| Browse | **Movies**, then select a row. **Close** returns to the previous state. | **B**, ↑ ↓, **Enter**. Use ← → for pages. |
| Pause or resume | **Play**, **Pause** or the picture | **Space** |
| Seek | Select a point on the timeline or jump ten seconds | ← → jump ten seconds. **R** restarts. |
| Subtitles | **CC on** or **CC off** | **C** |
| Volume | **−** or **+** changes app volume by 10%. Select the percentage to mute or restore. | ↓ ↑ and **M** |
| Reveal controls | Trigger while hidden also pauses playback | **H** while playing |

[![The timeline and subtitles in the PICO Emulator](benchmarks/pico-0.4.1/controls/playback.png)](https://coldrazer.github.io/PicoCinema/#preview)

[Movie browser](benchmarks/pico-0.4.1/controls/library.png) · [Paused timeline](benchmarks/pico-0.4.1/controls/transport.png)

<details>
<summary><strong>Storage, subtitles and format limits</strong></summary>

- The app scans its own `Movies` directories at launch. For manual import use `/sdcard/Android/data/dev.coldrazer.picocinema/files/Movies/` and put `Example.srt` or `Example.vtt` beside `Example.mp4`. Restart the app after copying. Preserve your originals because uninstalling removes app data.
- The optional legacy [single-file loader](tools/load-movie.sh) puts `movie.mp4` in the parent directory as the startup title. Use `./tools/load-movie.sh emulator-5554 --demo` to return to *Orbit*. This keeps a timestamped backup and leaves the library intact.
- Captions start enabled. Use a plain UTF-8 SRT or WebVTT sidecar up to 2 MiB. SRT takes priority. The renderer supports up to three lines, basic Latin and Latin-1 characters. Other glyphs may show as question marks. Embedded tracks, positioning and styling are unsupported.
- Use unencrypted, unrotated 8-bit SDR video with even dimensions, square pixels and continuous timestamps. The fallback path requires I420 or NV12. The player uses the first video and audio tracks and preserves aspect ratio. HDR, protected streaming and 3D movies are unsupported.
- The film loops after a short decoder reset. A seek decodes forward from the preceding keyframe. Longer keyframe intervals can increase the wait. If a file fails, choose another movie and inspect `adb -s emulator-5554 logcat -s PicoCinema:I`.

</details>

## PICO Emulator benchmarks

P99 submission intervals fell below the Phase 3 result in every shared scene. At 4K, P99 fell from 18.395 to 17.447 ms compared with Phase 4.

| Scene | Metric | Phase 3 | Phase 4 | **4.1** |
|:---|:---|---:|---:|---:|
| 720p · 24 fps | P99 · ms | 17.453 | 18.590 | 17.321 |
| 1080p · 30 fps | P99 · ms | 17.506 | 18.570 | 17.433 |
| 4K · 24 fps | P99 · ms | — | 18.395 | 17.447 |
| Paused | P99 · ms | 17.723 | 19.077 | 17.601 |

The PICO Emulator recorded **28,800 intervals** across four two-minute runs, with **3 over 25 ms** (all while paused), 0 skipped video serials and 0 audio xruns at 15 completed loop boundaries.

Median 4K seek time fell **13.1%**, from 383.7 to **333.4 ms**. Each seek test used nine paused and six playing requests. Timing ends at the first OpenXR submission with the replacement frame. **Two playing 4K seeks took about a second**, raising the longest wait from 484.45 to 1,067.39 ms.

| Scene | Metric | Phase 3 | Phase 4 | **4.1** |
|:---|:---|---:|---:|---:|
| 1080p · 30 fps | Median seek · ms | 333.674 | 233.308 | 183.149 |
| 1080p · 30 fps | Longest seek · ms | 467.731 | 334.033 | 867.452 |
| 4K · 24 fps | Median seek · ms | — | 383.655 | 333.434 |
| 4K · 24 fps | Longest seek · ms | — | 484.450 | 1067.388 |

In a separate same-session [retest](https://github.com/coldrazer/PicoCinema/tree/main/benchmarks/pico-0.4.1/recheck), the 4K median went from 400.0 ms on 0.4.0 to 316.9 ms on 0.4.1. Seek latency varied across launches. The 1080p playing median rose from 254.9 to 775.7 ms in the main comparison and from 292.7 to 708.5 ms in the retest.

At 60 Hz, the player briefly waits before reading head pose to smooth out early wakeups. This used 2.56–2.64 ms on average across the runs. The wait is included in the measured intervals. Higher refresh modes above 66.7 Hz bypass this step.

The archived runs lasted one minute each. The emulator ran at 60 Hz. Both 1080p and 4K inputs were upscales of *Orbit* to increase decoder load. Each eye rendered at 1920 × 1920. PICO CLI supplied no app FPS samples and returned **FAIL** against its 90 FPS fallback. The timing data measure completed OpenXR submissions. Physical display performance remains unverified.

**[Explore all three releases](https://coldrazer.github.io/PicoCinema/benchmarks.html)** · [Investigation and test method](benchmarks/README.md) · [Frame comparison](benchmarks/pico-0.4.1/comparison.csv) · [Seek comparison](benchmarks/pico-0.4.1/seeks.csv)

## Under the hood

| Component | Implementation |
|:---|:---|
| [Theater](src/theater.rs) | Rust builds the auditorium in meters. [OpenXR](src/view.rs) supplies separate eye poses and projections. |
| [Controls](src/panel.rs) | A world-space panel uses OpenXR aim poses for hit testing and per-image Vulkan buffers for UI geometry. [Library and captions](src/library.rs) use app storage and the media clock. |
| [Video and audio](src/media.rs) | A dedicated thread drives Android NDK media extractors and MediaCodec decoders. AAudio timestamps pace video, with a monotonic clock for silent files. |
| [Vulkan renderer](src/gpu.rs) | An [image reader](src/surface.rs) supplies [imported textures](src/import.rs). Vulkan handles YCbCr conversion and retains each image through its GPU fence. The [shader](shaders/cinema.frag) also supports copied YUV when import is unavailable. |
| [Android integration](src/platform.rs) | NativeActivity loads Rust directly. A JNI call requests display priority. Gradle packages the Khronos loader. The app has no Java or Kotlin source. |

## Build from source

On macOS or Linux, install JDK 21, Android SDK platform 36, Build Tools 36.0.0, an NDK with `glslc` and `spirv-val`, and stable Rust. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` to the SDK and NDK directories. From the repository root, run the following commands.

```sh
rustup target add aarch64-linux-android
cargo test --locked
cargo clippy --locked --target aarch64-linux-android -- -D warnings
./gradlew :app:clean :app:assembleDebug
```

The APK at `app/build/outputs/apk/debug/app-debug.apk` contains a release-optimized Rust library. Your local debug signing key may differ from the published build. Android requires matching keys for in-place updates.

## Credits and license

PicoCinema adapts the OpenXR and Vulkan foundations of [PicoSpace Rust](https://github.com/coldrazer/PicoSpace-Rust/tree/v1.2.0). The [procedural renderer](tools/orbit.rs) created *Orbit* with cabin ambience generated using Sound. The [render script](tools/render.sh) accepts a replacement 24-second WAV and requires FFmpeg with libx264. The illustrated banner is AI-generated. The screenshot and preview come from the running app.

Independent project, unaffiliated with PICO. [Apache License 2.0](LICENSE) · [Third-party notices](NOTICE) · [Report an issue](https://github.com/coldrazer/PicoCinema/issues)
