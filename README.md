# PicoCinema

A seated, single-screen movie theater for PICO. The Android app is written in Rust and uses OpenXR, Vulkan, MediaCodec and AAudio. The APK plays the original 24-second short **Orbit** on launch. No account, network or PC video streaming is required.

![Orbit playing in the PicoCinema auditorium on PICO Emulator](benchmarks/pico-0.2.0/720p24/theater.png)

## Watch a movie

Use the debug-signed ARM64 APK on a PICO device or PICO Emulator with OpenXR and Vulkan 1.1. Select your serial from `adb devices`. The launcher entry is **PicoCinema**. From the folder containing the downloaded APK, run the following commands.

```sh
adb -s emulator-5554 install -r PicoCinema-0.2.0-debug.apk
adb -s emulator-5554 shell am start -W -n dev.coldrazer.picocinema/android.app.NativeActivity -a android.intent.action.MAIN -c android.intent.category.LAUNCHER
```

**Pull either controller trigger** to pause or resume. The emulator also accepts Space or the media play/pause key. Looking around changes your view of the room. The cinema screen stays in place. The media clock pauses on focus loss. Films restart at the end, with a short transition while the decoder resets.

To play your own file, run the helper from the source project. It stages the file on the device before closing the player and relaunching it. The second command switches back to the bundled film.

```sh
./tools/load-movie.sh emulator-5554 "/path/to/your movie.mp4"
./tools/load-movie.sh emulator-5554 --demo
```

The player looks for `movie.mp4` in its own files directory on external storage, then internal storage, then falls back to the demo. The helper uses `/sdcard/Android/data/dev.coldrazer.picocinema/files/` and renames the previous selection to a timestamped backup there. Backups use device space. Uninstalling clears app storage, so keep the original file. No shared-storage permission is requested.

**Playback envelope** — use an unencrypted, unrotated 8-bit SDR H.264 MP4 with even dimensions up to 1920 × 1080, square pixels, continuous timestamps and either stereo/mono AAC or no audio. The decoder must expose planar I420 or semiplanar NV12 output. This build plays the first video and audio tracks. A non-widescreen film is letterboxed or pillarboxed. HDR, protected streaming, subtitles, a file browser, seeking and 3D film formats are outside this build. If a file is rejected, switch back to the demo and inspect `adb -s emulator-5554 logcat -s PicoCinema:I`.

## How it works

- **Theater.** A 13.4 m wide 16:9 screen sits 10 m ahead of the seated viewer, framed by brass, curtains, acoustic wall panels, aisle lights and rows of upholstered seats. Rust builds the geometry in metres. Both eyes use separate OpenXR poses and off-axis projections.
- **Playback.** A dedicated Rust thread drives two NDK extractors and decoders. It holds playback until the first picture is ready. AAudio presentation timestamps drive the video schedule with a frames-read fallback. Silent files use the monotonic clock. At audio end the player requests a drain before restarting the clip.
- **Rendering.** The renderer takes the newest complete YUV frame without waiting on the decoder. Each swapchain image has its own mapped movie buffer. The fragment shader applies aspect fit, bilinear sampling and YUV conversion. This path copies decoded data through CPU memory. Vulkan command buffers are reused and fences protect writes to images still in flight.
- **Native boundary.** Android launches the Rust shared library through NativeActivity. There are no app Java or Kotlin sources. Gradle packages the app and the Khronos loader. A small JNI call requests Android display priority.
- **Film.** [Orbit](app/src/main/assets/orbit.mp4) is a procedural short rendered by [tools/orbit.rs](tools/orbit.rs) with nonmusical cabin ambience generated using Sound. The included MP4 is ready to play. The optional offline [render script](tools/render.sh) accepts a replacement 24-second WAV and needs FFmpeg with libx264.

## Build from source

Use JDK 21, Android SDK platform 36, Build Tools 36.0.0, an Android NDK with glslc and spirv-val, and stable Rust with the ARM64 Android target. Set ANDROID_HOME and ANDROID_NDK_HOME to the installed SDK and NDK directories. The build script supports macOS and Linux hosts.

```sh
rustup target add aarch64-linux-android
cargo test --locked
cargo clippy --locked --target aarch64-linux-android -- -D warnings
./gradlew :app:clean :app:assembleDebug
adb -s emulator-5554 install -r app/build/outputs/apk/debug/app-debug.apk
```

The debug APK contains a release-optimized Rust library. Local signing keys differ across machines. Android requires the same signing key for an in-place update.

## PICO Emulator performance

[Recorded results](benchmarks/README.md) · [Raw measurements](benchmarks/pico-0.2.0) · [Method and reproduction](benchmarks/README.md#reproduce)

## Credits

Based on the native rendering and OpenXR scaffolding from [PicoSpace Rust](https://github.com/coldrazer/PicoSpace-Rust/tree/v1.2.0). See [NOTICE](NOTICE) and [LICENSE](LICENSE). Independent project.
