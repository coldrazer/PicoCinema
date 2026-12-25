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
parser.add_argument("case", choices=["2160p24", "1080p30", "720p24", "paused"])
parser.add_argument("out", type=Path)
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
apk = Path("app/build/outputs/apk/debug/app-debug.apk")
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
save("frames.csv", adb("exec-out", "run-as", pkg, "cat", "files/cinema.csv"))
with (out / "frames.csv").open() as f:
    rows = list(csv.DictReader(f))
assert len(rows) == 7200 and all(
    (r["paused"] == "true") == (args.case == "paused") for r in rows
)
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
