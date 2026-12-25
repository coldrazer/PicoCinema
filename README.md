<p align="center">
  <a href="https://coldrazer.github.io/PicoCinema/"><img src="docs/media/picocinema.webp" width="100%" alt="PicoCinema"></a>
</p>

<p align="center">
  <strong>A private movie theater for PICO</strong><br>
  Watch local movies in VR with a native Rust player built on OpenXR and Vulkan.
</p>

<p align="center">
  <strong><a href="https://github.com/coldrazer/PicoCinema/releases/download/v0.2.0/PicoCinema-0.2.0-debug.apk">Download APK</a></strong>
  &nbsp; · &nbsp; <a href="https://coldrazer.github.io/PicoCinema/#preview">Watch preview</a>
  &nbsp; · &nbsp; <a href="#quick-start">Quick start</a>
  &nbsp; · &nbsp; <a href="https://coldrazer.github.io/PicoCinema/benchmarks.html">Benchmarks</a>
  &nbsp; · &nbsp; <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <sub><a href="https://github.com/coldrazer/PicoCinema/releases/tag/v0.2.0">v0.2.0</a> &nbsp; / &nbsp; Android ARM64 &nbsp; / &nbsp; 14.75 MiB &nbsp; / &nbsp; Debug build &nbsp; / &nbsp; <a href="LICENSE">Apache 2.0</a></sub>
</p>

## Inside the theater

Take a seat 10 meters from a 13.4-meter screen. Turn your head to look down the aisles, then turn back to the film. The screen stays in place as the two eye views follow your head. Playback runs entirely on the device, without an account, network connection or streaming PC.

[![PICO Emulator capture showing Orbit on the screen between red curtains and rows of seats](benchmarks/pico-0.2.0/720p24/theater.png)](https://coldrazer.github.io/PicoCinema/#preview)

*Actual PICO Emulator capture · [Orbit](app/src/main/assets/orbit.mp4), the 24-second short included in the APK · [10-second silent preview](https://coldrazer.github.io/PicoCinema/#preview)*

## Quick start

Download the [debug-signed APK](https://github.com/coldrazer/PicoCinema/releases/download/v0.2.0/PicoCinema-0.2.0-debug.apk) and [SHA-256 checksum](https://github.com/coldrazer/PicoCinema/releases/download/v0.2.0/PicoCinema-0.2.0-debug.apk.sha256). Use an ARM64 PICO environment with OpenXR and Vulkan 1.1. This build has been tested in the PICO Emulator. Physical headset testing is pending.

From the download folder, run these commands with Android Platform Tools installed. Replace `emulator-5554` with the serial shown by `adb devices`.

```sh
adb devices
adb -s emulator-5554 install -r PicoCinema-0.2.0-debug.apk
```

Open **PicoCinema** from the launcher. *Orbit* starts automatically on first launch. Pull either controller trigger to pause or resume. In the emulator, press **Space** or the media play/pause key. Playback pauses when the app loses focus and loops at the end of the film.

### Play your own movie

Use a **2D H.264 MP4** up to **1920 × 1080** with mono or stereo AAC audio, or no audio. The included helper copies one movie to app storage and relaunches the player.

```sh
git clone https://github.com/coldrazer/PicoCinema.git
cd PicoCinema
./tools/load-movie.sh emulator-5554 "/path/to/your movie.mp4"
```

To switch back to *Orbit*, run `./tools/load-movie.sh emulator-5554 --demo`.

<details>
<summary><strong>File compatibility, storage and troubleshooting</strong></summary>

- Use unencrypted, unrotated 8-bit SDR video with even dimensions, square pixels and continuous timestamps. The decoder must provide I420 or NV12 output. PicoCinema uses the first video and audio tracks and preserves the picture's aspect ratio.
- The player checks for `movie.mp4` in external app storage, then internal storage, then opens the bundled film. The helper uses `/sdcard/Android/data/dev.coldrazer.picocinema/files/` and keeps timestamped backups of previous selections. These consume device space. Keep your originals because uninstalling removes app data.
- This version has no file browser, seeking, subtitles, HDR, protected streaming or stereoscopic movie playback. There is a short pause when the decoder restarts a film.
- If a file fails, restore the demo and check `adb -s emulator-5554 logcat -s PicoCinema:I`.

</details>

## PICO Emulator benchmarks

Each test recorded 3,600 consecutive OpenXR submission intervals after warmup on a 60 Hz emulator. Both playback runs completed two full loops with **zero skipped decoded frames and zero reported audio underruns**.

| Measurement | 720p · 24 fps | 1080p · 30 fps | Paused |
|:---|---:|---:|---:|
| OpenXR submissions per second | 60.00 | 60.00 | 59.98 |
| P99 interval | 17.45 ms | 18.62 ms | 19.02 ms |
| Longest interval | 18.74 ms | 25.64 ms | 32.99 ms |
| Intervals over 25 ms | 0 | 1 | 1 |
| Mean GPU time for both eyes | 0.76 ms | 0.76 ms | 0.77 ms |
| App memory (PSS) | 74.23 MiB | 99.29 MiB | 73.52 MiB |

The 1080p test used an upscaled copy of *Orbit*. The timings measure completed `xrEndFrame` calls. Displayed FPS remains unknown because PICO CLI returned no app FPS samples and marked its 90 FPS fallback check **FAIL**. These three single runs cannot establish headset performance.

**[Explore the frame traces](https://coldrazer.github.io/PicoCinema/benchmarks.html)** · [Full results and method](benchmarks/README.md) · [Raw CSV](benchmarks/pico-0.2.0/summary.csv) · [Reproduce the tests](benchmarks/README.md#reproduce)

## Under the hood

| Component | Implementation |
|:---|:---|
| [Theater](src/theater.rs) | Rust builds the auditorium in meters. [OpenXR](src/view.rs) supplies separate eye poses and projections. |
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
