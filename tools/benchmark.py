"""Run a single two-minute PICO Emulator test. Requires an installed matching APK."""

import argparse
import csv
import hashlib
import json
import subprocess as sp
import time
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("serial")
parser.add_argument("case", choices=["2160p24", "1080p30", "720p24", "paused", "web"])
parser.add_argument("out", type=Path)
parser.add_argument("--apk", type=Path, default=Path("app/build/outputs/apk/debug/app-debug.apk"))
parser.add_argument("--web-size", choices=["720p", "2160p"], default="2160p",
                    help="Expected display buffer, use 720p for v0.5.0")
args = parser.parse_args()
out = args.out / args.case
out.mkdir(exist_ok=False, parents=True)
serial = args.serial
pkg = "dev.coldrazer.picocinema"


def adb(*args):
    return sp.check_output(["adb", "-s", serial, *args], text=True).strip()


def shell(*args):
    return adb("shell", *args)


def save(name, text):
    (out / name).write_text(text + "\n")


def pico(*args):
    return sp.check_output(["pico-cli", *args], text=True)


assert shell("getprop ro.boot.qemu") == "1"
assert shell("pm path com.pico.xr.openxr_runtime").startswith("package:")
apk = args.apk
digest = hashlib.sha256(apk.read_bytes()).hexdigest()
assert shell("pm path " + pkg + " | cut -d: -f2 | xargs sha256sum").split()[0] == digest
clip = f"/sdcard/Android/data/{pkg}/files/movie.mp4"
if args.case in ("1080p30", "2160p24"):
    movie = shell("sha256sum", clip).split()[0]
else:
    assert shell("if test -f " + clip + "; then echo local; fi") != "local"
    movie = hashlib.sha256(
        Path("app/src/main/assets/orbit.mp4").read_bytes()
    ).hexdigest()
save(
    "device.json",
    json.dumps(
        {
            "model": shell("getprop ro.product.model"),
            "os": shell("getprop ro.build.display.id"),
            "api": shell("getprop ro.build.version.sdk"),
            "abi": shell("getprop ro.product.cpu.abi"),
            "cores": int(shell("getconf _NPROCESSORS_ONLN")),
            "tick": int(shell("getconf CLK_TCK")),
            "cli": pico("--version").strip(),
            "apk_sha256": digest,
            "apk_bytes": apk.stat().st_size,
            "file_sha256": movie,
        },
        indent=2,
    ),
)
save(
    "display.txt",
    shell("dumpsys display | grep 'DisplayDeviceInfo.*Built-in Screen' | head -1"),
)
launch = shell(
    "am",
    "start",
    "-W",
    "-S",
    "-n",
    pkg + "/android.app.NativeActivity",
    "-a",
    "android.intent.action.MAIN",
    "-c",
    "android.intent.category.LAUNCHER",
)
save("launch.txt", launch)
assert "Status: ok" in launch
time.sleep(4)
pid = shell("pidof", pkg)
assert pid.isdigit()


def logs():
    return adb("logcat", "-d", "--pid=" + pid, "-s", "PicoCinema:I")


log = logs()
expected = "Source local" if args.case in ("1080p30", "2160p24") else "Source bundled"
assert all(
    x in log
    for x in (expected, "AAudio rate=48000", "Session FOCUSED", "Decoder video/avc")
), log[-500:]
if args.case == "web":
    save("webview.txt", shell("dumpsys webviewupdate | grep 'Current WebView package'"))
    shell("input keyevent KEYCODE_W")
    for _ in range(40):
        if "Web home ready" in logs():
            break
        time.sleep(0.25)
    assert "Web home ready" in logs()
    shell("input keyevent KEYCODE_D")
    for _ in range(40):
        if "Web demo playing" in logs():
            break
        time.sleep(0.25)
    assert "Web demo playing" in logs() and "Playing false" in logs()
if args.case == "paused":
    shell("input keyevent KEYCODE_SPACE")
    time.sleep(0.5)
    assert "Playing false" in logs()
shell("input keyevent KEYCODE_T")
time.sleep(2.9)


def cpu():
    return shell("cat /proc/uptime; cat /proc/" + pid + "/stat")


save("start.txt", cpu())
print("Profiling", args.case, flush=True)
pico(
    "perf",
    "live",
    "run",
    "--device",
    serial,
    "--package",
    pkg,
    "--duration",
    "120",
    "--save",
    "-o",
    str((out / "pico.json").resolve()),
)
save("end.txt", cpu())
for _ in range(26):
    log = logs()
    if "CAPTURE_READY" in log:
        break
    time.sleep(0.5)
save("session.txt", log)
assert "CAPTURE_READY" in log and "Playback error" not in log and "Capture reset" in log
save("memory.txt", shell("dumpsys meminfo " + pid))
name = "web" if args.case == "web" else "cinema"
save("frames.csv", adb("exec-out", "run-as", pkg, "cat", f"files/{name}.csv"))
with (out / "frames.csv").open() as f:
    rows = list(csv.DictReader(f))
assert len(rows) == 7200 and all(
    (r["paused"] == "true") == (args.case == "paused") for r in rows
)
if args.case == "web":
    assert "CAPTURE_READY n=7200 web=true" in log
    assert "Web Theater closed" not in log and "Web display:" not in log
    assert log.count("Web demo midpoint") >= 4 and log.count("Web demo loop") >= 4
    width, height = (3840, 2160) if args.web_size == "2160p" else (1280, 720)
    assert f"AHB [{width}, {height}] R8G8B8A8_UNORM" in log, "Wrong WebView Vulkan import"
    if args.web_size == "2160p":
        assert "Web demo view=3840x2160 cssWidthHeightDpr=[1280,720,3]" in log
    assert "Web demo error" not in log
    assert all(r["ahb"] == "true" and r["host_video_bytes"] == "0" for r in rows)
    # Serials represent WebView display images, not decoded movie frames.
    serials = [int(r["video_serial"]) for r in rows]
    assert all(a <= b for a, b in zip(serials, serials[1:]))
    assert all(len(set(serials[i:i+120])) > 1 for i in range(0, len(rows), 120))
    dt = sorted(float(r["submit_ms"]) for r in rows)
    assert dt[0] > 0
    perf = json.loads((out / "pico.json").read_text())
    summary = {
        "scene": f"WebView / Orbit / muted / {width}x{height}",
        "apk_sha256": digest,
        "intervals": len(dt),
        "seconds": round(sum(dt) / 1000, 3),
        "submission_hz": round(len(dt) * 1000 / sum(dt), 3),
        **{f"p{p}_ms": round(dt[(len(dt)*p-1)//100], 3) for p in (50, 95, 99)},
        "peak_ms": round(dt[-1], 3),
        "over25": sum(d > 25 for d in dt),
        "web_image_changes": sum(a != b for a, b in zip(serials, serials[1:])),
        "cli_app_fps_samples": sum(d["appFps"] is not None for d in perf["rawData"]),
        "cli_verdict": perf["diagnosis"]["result"],
    }
    print(json.dumps(summary, indent=2))
    save("summary.json", json.dumps(summary, indent=2))
assert shell("pidof", pkg) == pid
pico(
    "capture",
    "screenshot",
    "--spatial",
    "--size",
    "1920x1080",
    "-d",
    serial,
    "--out",
    str((out / "theater.png").resolve()),
    "--replace",
)
print("Finished", args.case, flush=True)
