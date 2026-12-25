<p align="center">
  <a href="https://coldrazer.github.io/PicoCinema/"><img src="docs/media/picocinema.webp" width="100%" alt="PicoCinema"></a>
</p>

<p align="center">
  <strong>A private movie theater for PICO</strong><br>
  Watch local movies up to 4K in a head-tracked VR auditorium.<br>Native Rust · OpenXR · Vulkan
</p>

<p align="center">
  <strong><a href="https://github.com/coldrazer/PicoCinema/releases/download/v0.4.0/PicoCinema-0.4.0-debug.apk">Download APK</a></strong>
  &nbsp; · &nbsp; <a href="https://coldrazer.github.io/PicoCinema/#preview">Watch preview</a>
  &nbsp; · &nbsp; <a href="#quick-start">Quick start</a>
  &nbsp; · &nbsp; <a href="https://coldrazer.github.io/PicoCinema/benchmarks.html">Benchmarks</a>
  &nbsp; · &nbsp; <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <sub><a href="https://github.com/coldrazer/PicoCinema/releases/tag/v0.4.0">v0.4.0</a> &nbsp; / &nbsp; Android ARM64 &nbsp; / &nbsp; 15.80 MiB &nbsp; / &nbsp; Debug build &nbsp; / &nbsp; <a href="LICENSE">Apache 2.0</a></sub>
</p>

## Inside the theater

Take a seat ten meters from a 13.4-meter screen. Light from the film spills across the velvet seats and gathered curtains. Brass sconces and aisle lights lead down to the stage. The room stays fixed as you look around, with a separate view for each eye.

[![The new auditorium playing Orbit in the PICO Emulator](benchmarks/pico-0.4.0/720p24/theater.png)](https://coldrazer.github.io/PicoCinema/benchmarks.html)

*PICO Emulator capture · [Compare the two auditoriums](https://coldrazer.github.io/PicoCinema/benchmarks.html) · [Watch the controls in action](https://coldrazer.github.io/PicoCinema/#preview)*

### Phase 4

- **4K playback** supports local 3840 × 2160 H.264 movies with AAC audio. Playback stays on the device and works offline.
- **Zero-copy video textures** let Vulkan sample the decoder’s Android hardware buffers directly. The app avoids copying decoded pixels through CPU memory. Driver and emulator internals are outside this guarantee.
- **Faster seeking** keeps the video decoder open, decodes from the previous keyframe and defers audio setup until after the preview frame is ready.

## Quick start

Download the [debug-signed APK](https://github.com/coldrazer/PicoCinema/releases/download/v0.4.0/PicoCinema-0.4.0-debug.apk) and [SHA-256 checksum](https://github.com/coldrazer/PicoCinema/releases/download/v0.4.0/PicoCinema-0.4.0-debug.apk.sha256). Use an ARM64 PICO environment with OpenXR and Vulkan 1.1. This build has been tested in the PICO Emulator. Physical headset testing is pending.

From the download folder, run these commands with Android Platform Tools installed. Replace `emulator-5554` with the serial shown by `adb devices`.

```sh
adb devices
adb -s emulator-5554 install -r PicoCinema-0.4.0-debug.apk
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

[![The timeline and subtitles in the PICO Emulator](benchmarks/pico-0.4.0/controls/playback.png)](https://coldrazer.github.io/PicoCinema/#preview)

[Movie browser](benchmarks/pico-0.4.0/controls/library.png) · [Paused timeline](benchmarks/pico-0.4.0/controls/transport.png)

<details>
<summary><strong>Storage, subtitles and format limits</strong></summary>

- The app scans its own `Movies` directories at launch. For manual import use `/sdcard/Android/data/dev.coldrazer.picocinema/files/Movies/` and put `Example.srt` or `Example.vtt` beside `Example.mp4`. Restart the app after copying. Preserve your originals because uninstalling removes app data.
- The optional legacy [single-file loader](tools/load-movie.sh) puts `movie.mp4` in the parent directory as the startup title. Use `./tools/load-movie.sh emulator-5554 --demo` to return to *Orbit*. This keeps a timestamped backup and leaves the library intact.
- Captions start enabled. Use a plain UTF-8 SRT or WebVTT sidecar up to 2 MiB. SRT takes priority. The renderer supports up to three lines, basic Latin and Latin-1 characters. Other glyphs may show as question marks. Embedded tracks, positioning and styling are unsupported.
- Use unencrypted, unrotated 8-bit SDR video with even dimensions, square pixels and continuous timestamps. The fallback path requires I420 or NV12. The player uses the first video and audio tracks and preserves aspect ratio. HDR, protected streaming and 3D movies are unsupported.
- The film loops after a short decoder reset. A seek decodes forward from the preceding keyframe. Longer keyframe intervals can increase the wait. If a file fails, choose another movie and inspect `adb -s emulator-5554 logcat -s PicoCinema:I`.

</details>

## PICO Emulator benchmarks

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

Each run measured 3,600 intervals on a 60 Hz PICO Emulator. The 1080p and 4K files are upscales of *Orbit* for decoder testing. Eye targets remained 1920 × 1920. PICO CLI returned **FAIL** against its 90 FPS fallback and supplied no app FPS samples. These rates measure OpenXR submissions. Displayed FPS and physical headset performance remain unverified.

### Phase 3 → Phase 4

| Scene | P99 interval | Peak interval | CPU draw | Stereo GPU | App CPU | App PSS |
|:---|---:|---:|---:|---:|---:|---:|
| 720p24 | 17.453 → 18.59 ms | 19.673 → 21.452 ms | 0.068 → 0.188 ms | 0.781 → 0.717 ms | 16.24 → 13.35% | 75.29 → 56.15 MiB |
| 1080p30 | 17.506 → 18.57 ms | 22.06 → 21.998 ms | 0.11 → 0.199 ms | 0.791 → 0.711 ms | 18.8 → 13.18% | 100.41 → 56.62 MiB |
| paused | 17.723 → 19.077 ms | 21.094 → 24.772 ms | 0.038 → 0.113 ms | 0.795 → 0.737 ms | 8.57 → 10.03% | 74.53 → 55.54 MiB |

At 1080p, app memory fell **43.6%** and CPU use fell **5.62 percentage points**. P99 intervals rose in all three shared scenes.

The comparison uses [archived Phase 3 traces](benchmarks/pico-0.3.0/summary.csv) and matching input files. The view angle changed slightly. Each build ran once per scene. The renderer and video path changed together, so these results cannot isolate either change. Phase 3 capped playback at 1080p.

**[Interactive report](https://coldrazer.github.io/PicoCinema/benchmarks.html)** · [Test method](benchmarks/README.md) · [Frame summary](benchmarks/pico-0.4.0/summary.csv) · [1080p seeks](benchmarks/pico-0.4.0/controls/timings.csv) · [4K seeks](benchmarks/pico-0.4.0/controls-4k/timings.csv)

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
