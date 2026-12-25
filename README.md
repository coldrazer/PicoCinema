<p align="center">
  <a href="https://coldrazer.github.io/PicoCinema/"><img src="docs/media/picocinema.webp" width="100%" alt="PicoCinema"></a>
</p>

<p align="center">
  <strong>A private movie theater for PICO</strong><br>
  Browse local movies, jump to a scene and turn on subtitles in VR.<br>Native Rust · OpenXR · Vulkan
</p>

<p align="center">
  <strong><a href="https://github.com/coldrazer/PicoCinema/releases/download/v0.3.0/PicoCinema-0.3.0-debug.apk">Download APK</a></strong>
  &nbsp; · &nbsp; <a href="https://coldrazer.github.io/PicoCinema/#preview">Watch preview</a>
  &nbsp; · &nbsp; <a href="#quick-start">Quick start</a>
  &nbsp; · &nbsp; <a href="https://coldrazer.github.io/PicoCinema/benchmarks.html">Benchmarks</a>
  &nbsp; · &nbsp; <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <sub><a href="https://github.com/coldrazer/PicoCinema/releases/tag/v0.3.0">v0.3.0</a> &nbsp; / &nbsp; Android ARM64 &nbsp; / &nbsp; 15.62 MiB &nbsp; / &nbsp; Debug build &nbsp; / &nbsp; <a href="LICENSE">Apache 2.0</a></sub>
</p>

## Inside the theater

Take a seat 10 meters from a 13.4-meter screen. Turn your head to look down the aisles, then turn back to the film. The screen stays in place as the two eye views follow your head. Playback runs entirely on the device, without an account, network connection or streaming PC.

[![PICO Emulator capture showing the timeline, captions and volume controls for Orbit](benchmarks/pico-0.3.0/controls/playback.png)](https://coldrazer.github.io/PicoCinema/#preview)

*Actual PICO Emulator capture · [Orbit](app/src/main/assets/orbit.mp4), the 24-second short included in the APK · [Silent controls preview](https://coldrazer.github.io/PicoCinema/#preview)*

## Quick start

Download the [debug-signed APK](https://github.com/coldrazer/PicoCinema/releases/download/v0.3.0/PicoCinema-0.3.0-debug.apk) and [SHA-256 checksum](https://github.com/coldrazer/PicoCinema/releases/download/v0.3.0/PicoCinema-0.3.0-debug.apk.sha256). Use an ARM64 PICO environment with OpenXR and Vulkan 1.1. This build has been tested in the PICO Emulator. Physical headset testing is pending.

From the download folder, run these commands with Android Platform Tools installed. Replace `emulator-5554` with the serial shown by `adb devices`.

```sh
adb devices
adb -s emulator-5554 install -r PicoCinema-0.3.0-debug.apk
```

Open **PicoCinema** from the launcher. The included short *Orbit* starts automatically on a fresh install. The controls appear for five seconds and stay open when paused. Pull the trigger over the picture to pause and show them again.

## Add a movie

Use a **2D H.264 MP4** up to **1920 × 1080** with mono or stereo AAC, or no audio. From a computer with ADB, copy each title into the library. The subtitle argument is optional.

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

![Movie selection inside the PICO Emulator](benchmarks/pico-0.3.0/controls/library.png)

<details>
<summary><strong>Storage, subtitles and format limits</strong></summary>

- The app scans its own `Movies` directories at launch. For manual import use `/sdcard/Android/data/dev.coldrazer.picocinema/files/Movies/` and put `Example.srt` or `Example.vtt` beside `Example.mp4`. Restart the app after copying. Preserve your originals because uninstalling removes app data.
- The optional legacy [single-file loader](tools/load-movie.sh) puts `movie.mp4` in the parent directory as the startup title. Use `./tools/load-movie.sh emulator-5554 --demo` to return to *Orbit*. This keeps a timestamped backup and leaves the library intact.
- Captions start enabled. Use a plain UTF-8 SRT or WebVTT sidecar up to 2 MiB. SRT takes priority. The renderer supports up to three lines, basic Latin and Latin-1 characters. Other glyphs may show as question marks. Embedded tracks, positioning and styling are unsupported.
- Use unencrypted, unrotated 8-bit SDR video with even dimensions, square pixels and continuous timestamps. The decoder must provide I420 or NV12. The player uses the first video and audio tracks and preserves aspect ratio. HDR, protected streaming and 3D movies are unsupported.
- The film loops after a short decoder reset. A seek decodes forward from the preceding keyframe. Longer keyframe intervals can increase the wait. If a file fails, choose another movie and inspect `adb -s emulator-5554 logcat -s PicoCinema:I`.

</details>

## PICO Emulator benchmarks

Across the two playback tests, the app skipped **0 decoded frames** and AAudio reported **0 underruns** at the four completed loop boundaries. A separate test measured **333.7 ms median** and **467.7 ms worst case** from a seek request to the first replacement OpenXR submission across 15 seeks.

| Measurement | 720p · 24 fps | 1080p · 30 fps | Paused |
|:---|---:|---:|---:|
| OpenXR submissions per second | 60.00 | 60.00 | 60.00 |
| P99 interval | 17.45 ms | 17.51 ms | 17.72 ms |
| Longest interval | 19.67 ms | 22.06 ms | 21.09 ms |
| Intervals over 25 ms | 0 | 0 | 0 |
| Mean GPU time for both eyes | 0.781 ms | 0.791 ms | 0.795 ms |
| App memory (PSS) | 75.29 MiB | 100.41 MiB | 74.53 MiB |

Each test captured 3,600 OpenXR submission intervals on a 60 Hz emulator. The 1080p load test used an upscaled copy of *Orbit*. PICO CLI supplied no app FPS and returned **FAIL** against its 90 FPS fallback. Submission rates cannot establish displayed FPS or physical headset performance.

**[Interactive report](https://coldrazer.github.io/PicoCinema/benchmarks.html)** · [Methods and comparison with 0.2.0](benchmarks/README.md) · [Frame summary](benchmarks/pico-0.3.0/summary.csv) · [Seek timings](benchmarks/pico-0.3.0/controls/timings.csv)

## Under the hood

| Component | Implementation |
|:---|:---|
| [Theater](src/theater.rs) | Rust builds the auditorium in meters. [OpenXR](src/view.rs) supplies separate eye poses and projections. |
| [Controls](src/panel.rs) | A world-space panel uses OpenXR aim poses for hit testing and per-image Vulkan buffers for UI geometry. [Library and captions](src/library.rs) use app storage and the media clock. |
| [Video and audio](src/media.rs) | A dedicated thread drives Android NDK media extractors and MediaCodec decoders. AAudio timestamps pace video, with a monotonic clock for silent files. |
| [Vulkan renderer](src/gpu.rs) | The renderer copies YUV frames through CPU memory into per-image buffers. A [fragment shader](shaders/cinema.frag) handles color conversion, filtering and aspect fit. |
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
