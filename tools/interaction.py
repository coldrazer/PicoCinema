"""Exercise the player panel on a centered PICO Emulator with two known titles."""

import argparse
import csv
import hashlib
import json
import re
import statistics
import subprocess as sp
import time
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("serial")
parser.add_argument("output", type=Path)
parser.add_argument(
    "--uhd", action="store_true", help="Exercise the local 4K startup clip"
)
parser.add_argument(
    "--trial",
    type=int,
    default=1,
    help="Repeat number for independent launches of the 4K trial",
)
parser.add_argument(
    "--apk",
    type=Path,
    default=Path("app/build/outputs/apk/debug/app-debug.apk"),
    help="Verify against a specific installed build",
)
args = parser.parse_args()
if args.trial < 1 or (args.trial != 1 and not args.uhd):
    parser.error("Use a positive trial number with --uhd")
serial = args.serial
out = args.output / ("controls-4k" if args.uhd else "controls")
if args.trial > 1:
    out = out.with_name(f"controls-4k-{args.trial}")
pkg = "dev.coldrazer.picocinema"
out.mkdir(exist_ok=False, parents=True)


def adb(*cmd):
    return sp.check_output(["adb", "-s", serial, *cmd], text=True).strip()


def pico(*cmd):
    return sp.check_output(["pico-cli", *cmd], text=True)


assert adb("shell", "getprop ro.boot.qemu") == "1"
assert adb("shell", "pm path com.pico.xr.openxr_runtime").startswith("package:")
apk = args.apk
digest = hashlib.sha256(apk.read_bytes()).hexdigest()
assert (
    adb("shell", f"pm path {pkg} | cut -d: -f2 | xargs sha256sum").split()[0] == digest
)
assert (
    json.loads((args.output / "720p24/device.json").read_text())["apk_sha256"] == digest
)
if args.uhd:
    device = json.loads((args.output / "2160p24/device.json").read_text())
    assert device["apk_sha256"] == digest
    local = f"/sdcard/Android/data/{pkg}/files/movie.mp4"
    assert adb("shell", "sha256sum", local).split()[0] == device["file_sha256"]
adb(
    "shell",
    "am",
    "start",
    "-S",
    "-W",
    "-a",
    "android.intent.action.MAIN",
    "-c",
    "android.intent.category.LAUNCHER",
    "-n",
    f"{pkg}/android.app.NativeActivity",
)
pid = adb("shell", "pidof", pkg)
assert pid.isdigit()


def log():
    s = adb("logcat", "-d", "--pid=" + pid, "-s", "PicoCinema:I")
    (out / "session.txt").write_text(s + "\n")
    assert "Playback error" not in s
    return s


def wait_for(start, pattern):
    end = time.monotonic() + 6
    while time.monotonic() < end:
        trace = log()[start:]
        if re.search(pattern, trace):
            time.sleep(0.17)
            return
        time.sleep(0.06)
    raise RuntimeError((pattern, trace[-500:]))


def step(action, check):
    start = len(log())
    if isinstance(action, str):
        adb("shell", "input", "keyevent", "KEYCODE_" + action)
    else:
        # Coordinates are derived from Panel's world-space target centers
        # and the calibrated controller projection for this AVD.
        x, y = action
        pico(
            "emulator",
            "input",
            "tap",
            "--source",
            "controller",
            "--hand",
            "right",
            "--x",
            str(x),
            "--y",
            str(y),
        )
    wait_for(start, check)
    print(action, check, flush=True)


def shot(name):
    pico(
        "capture",
        "screenshot",
        "--spatial",
        "--size",
        "1920x1080",
        "-d",
        serial,
        "--out",
        str((out / (name + ".png")).resolve()),
        "--replace",
    )


wait_for(0, "AAudio rate=48000")
if args.uhd:
    assert "VIDEO 3840x2160 surface=true" in log()
    step("SPACE", "UI Toggle.*paused=true")
else:
    assert "Library titles=2" in log()
    step("SPACE", "UI Toggle.*paused=true")
    step((0.19, 0.69), "UI Browser.*browser=true")
    shot("library")
    step((0.5, 0.422), "FIRST_SUBMIT index=1")
    assert "LOAD index=1 target=0 cues=5" in log()
    step((0.385, 0.69), "UI Toggle.*paused=true")
    step((0.67, 0.69), "UI Volume.*volume=90")
    step((0.75, 0.69), "UI Mute.*volume=0 ")
    step((0.75, 0.69), "UI Mute.*volume=90")
    step((0.834, 0.69), "UI Volume.*volume=100")
    step((0.585, 0.69), "UI Subtitles.*cc=false")
    step((0.585, 0.69), "UI Subtitles.*cc=true")
step("DPAD_DOWN", "UI Volume.*volume=90")
step((0.50, 0.646), "FIRST_SUBMIT .*paused=true")
if args.trial == 1:
    shot("transport")
else:
    time.sleep(1)
step((0.284, 0.69), "FIRST_SUBMIT .*paused=true")
step((0.49, 0.69), "FIRST_SUBMIT .*paused=true")
for _ in range(3):
    step("DPAD_LEFT", "FIRST_SUBMIT .*paused=true")
    step("DPAD_RIGHT", "FIRST_SUBMIT .*paused=true")
step("SPACE", "Playing true")
step("M", "UI Mute.*volume=0 ")
step("M", "UI Mute.*volume=90")
for _ in range(3):
    step("DPAD_LEFT", "FIRST_SUBMIT .*paused=false")
    step("DPAD_RIGHT", "FIRST_SUBMIT .*paused=false")
if args.uhd:
    time.sleep(1)
    assert "Retrying" not in log()
else:
    step("B", "UI Browser.*browser=true")
    step("DPAD_UP", "UI Move")
    step("ENTER", "FIRST_SUBMIT index=0")
assert adb("shell", "pidof", pkg) == pid
rows = re.findall(
    r"FIRST_SUBMIT index=(\d+) target=(\d+) pts=(\d+) elapsed_us=(\d+) paused=(\w+)",
    log(),
)
assert len(rows) == (15 if args.uhd else 17)
assert log().count("SEEK reuse=true") == 15 and "Retrying" not in log()
with (out / "timings.csv").open("w") as f:
    w = csv.writer(f, lineterminator="\n")
    w.writerow(["action", "index", "target_us", "video_pts_us", "elapsed_us", "paused"])
    for i, row in enumerate(rows):
        w.writerow(["open" if not args.uhd and i in (0, 16) else "seek", *row])
seeks = rows if args.uhd else rows[1:-1]
limit = 41667 if args.uhd else 33334
assert sum(r[4] == "true" for r in seeks) == 9
assert all(abs(int(r[1]) - int(r[2])) <= limit for r in seeks)
assert len({int(r[0]) for r in seeks}) == 1
values = [int(r[3]) / 1000 for r in seeks]
print(
    f"{len(values)} seeks, median {statistics.median(values)} ms, max {max(values)} ms"
)
