# Web Theater · 0.5.0

PicoCinema can show a web page on the same 13.4 m screen as a local film. The Rust renderer and controls stay active while Android WebView handles the site. A separate **Browser** button opens the current website in the headset browser.

[New 4K comparison](https://coldrazer.github.io/PicoCinema/web-theater.html) · [Download v0.5.0](https://github.com/coldrazer/PicoCinema/releases/tag/v0.5.0)

## PICO Emulator results

| Orbit in WebView, muted | Measurement |
|:---|---:|
| OpenXR intervals | 7,200 over 120.004 s |
| Submission rate | 59.998 Hz |
| P50 / P95 / P99 | 16.668 / 17.151 / 17.583 ms |
| Longest interval | 25.497 ms |
| Intervals over 25 ms | 1 |
| Video loops observed in the session | 5 |
| PICO CLI system FPS | 59.97 average, 57 minimum |
| PICO CLI verdict | **FAIL** · SPR · 0 app FPS samples |

These times measure completed OpenXR submissions. PICO CLI flagged system resources, with all 119 application FPS readings missing. The available system readings and app timings cannot establish displayed app FPS. The [controller run](web-controls/session.txt) separately checked entry, the keyboard, back and forward navigation, releasing the virtual display, and restoring both paused and playing local video.

The first development run stalled during the first playthrough while using intercepted MP4 byte ranges. It was excluded. The measured build instead buffers the bundled sample locally and checks playback progress throughout the run.

## Compatibility

| Test | PICO Emulator 6.3.2, API 36 |
|:---|:---|
| [Orbit](web-controls/orbit.png) | Bundled 1280 × 720 H.264 clip in an HTML video player. Starts muted. Tap the picture to show playback controls. |
| [MDN video sample](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/video) | Typed the HTTPS address for the flower MP4 with the VR keyboard. The remote video played to the end in the auditorium. |
| YouTube and Plex | Both sites loaded in the auditorium. No account or provider playback tests. |
| Prime Video, Disney+ and Netflix | [Android dispatched each official HTTPS link](web-controls/handoffs.txt) to PICO Browser. These shortcuts leave the embedded player. |
| Protected streaming | Unverified. The emulator lacks Widevine. A browser handoff cannot guarantee playback or resolution. Confirm on the target headset with an authorized account. |
| [Return to local](web-controls/restored.png) | Closing the tab releases its display and restores the previous local play or pause state. |

The emulator uses [Android System WebView](web/webview.txt). Web pages can change, reject embedded browsers, require a different sign-in flow or depend on features unavailable on a device. No paid service is bundled. Physical headset performance is unverified.

## Using the screen

- Aim with either controller. The trigger sends a tap. The pointer hides after four seconds of inactivity. **Up** and **Down** scroll the page. Drag gestures and multiple tabs are unsupported.
- To type, select a field, then **Keyboard**. **Shift** switches between character sets. **Done** hides the keyboard. **Enter** submits a field when the page supports it.
- **Back** exits full-screen web video before navigating history. **Home** returns to the dashboard. **Local** closes the tab. The web player uses the site's controls for audio, captions and seeking.
- On the emulator, **W** toggles Web Theater, **H** goes home, **D** plays the demo, **K** toggles the keyboard, **R** reloads, left and right navigate history, and up and down scroll. **Esc** returns to local playback.
- Use **Browser** for sign-in or when a site is incompatible. WebView and PICO Browser have separate cookies and history. Opening a URL externally shares that URL with the browser. When PICO takes focus away, the app closes the tab and pauses local playback.

## Data and rendering

The APK requests Internet access. The dashboard and Orbit are packaged with the app. WebView enables JavaScript and DOM storage for sites, blocks mixed content, file and content URI access, and third-party cookies. The app exposes no JavaScript interface. It does not log web controller coordinates or typed characters. Websites receive the input you submit. First-party cookies and site data may persist between sessions, so sign out on shared devices. Avoid clearing Android app storage if you keep movies in the app folder.

A [platform bridge](../../app/src/main/java/dev/coldrazer/picocinema/WebBridge.java) creates a private, own-content-only Android display. [Rust](../../src/web.rs) waits for display buffers on a worker and imports the latest ready RGBA image through the existing Vulkan hardware-buffer path. The WebView display is 1280 × 720. Local 4K support is independent. Devices without compatible Vulkan hardware-buffer import can continue using the local player.

## Reproduce

Run these commands from the v0.5.0 tag.

Install the matching debug build on a centered PICO Emulator. Use the bundled Orbit startup title. The benchmark refuses a different installed APK, a physical device or a replacement startup clip. Run from the repository root with ADB and PICO CLI on PATH. Use an empty output directory for each run.

```sh
./gradlew :app:assembleDebug
adb -s emulator-5554 install -r app/build/outputs/apk/debug/app-debug.apk
python3 tools/benchmark.py emulator-5554 web build/web-test
python3 tools/web_interaction.py emulator-5554 build/web-test
```

The benchmark launches the local player, switches to Web Theater, starts Orbit and waits for the HTML video playing event. The app resets the capture, skips 180 warm-up intervals, then times 7,200 consecutive OpenXR submissions. The test verifies repeated midpoints and loops and checks that each two-second block contains changing display images. PICO CLI runs alongside the capture.

[Summary](web/summary.json) · [Raw intervals](web/frames.csv) · [Session](web/session.txt) · [PICO CLI](web/pico.json) · [Installed APK hash](web/device.json)

The serial in the trace counts acquired display images. It cannot measure decoded video FPS. The web trace leaves the local player clock and PTS at zero. The paused field describes the active benchmark scene. Hardware-buffer import avoids an app-side CPU readback of display pixels. WebView, the compositor and the decoder may perform their own copies. The bundled demo buffers the compressed file as a browser Blob so Chromium can seek and loop locally. This test excludes networking, streaming adaptation and provider DRM.
