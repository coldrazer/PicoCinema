"""Exercise the Phase 3 panel on a centered PICO Emulator with two known titles."""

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
args = parser.parse_args()
serial, out = args.serial, args.output / "controls"
pkg = "dev.coldrazer.picocinema"
out.mkdir(exist_ok=False, parents=True)


def adb(*cmd):
    return sp.check_output(["adb", "-s", serial, *cmd], text=True).strip()


def pico(*cmd):
    return sp.check_output(["pico-cli", *cmd], text=True)


assert adb("shell", "getprop ro.boot.qemu") == "1"
assert adb("shell", "pm path com.pico.xr.openxr_runtime").startswith("package:")
apk = Path("app/build/outputs/apk/debug/app-debug.apk")
digest = hashlib.sha256(apk.read_bytes()).hexdigest()
assert (
    adb("shell", f"pm path {pkg} | cut -d: -f2 | xargs sha256sum").split()[0] == digest
)
assert (
    json.loads((args.output / "720p24/device.json").read_text())["apk_sha256"] == digest
)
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
assert "Library titles=2" in log()
step("SPACE", "UI Toggle.*paused=true")
step((0.19, 0.62), "UI Browser.*browser=true")
shot("library")
step((0.5, 0.36), "FIRST_SUBMIT index=1")
assert "LOAD index=1 target=0 cues=5" in log()
step((0.385, 0.62), "UI Toggle.*paused=true")
step((0.67, 0.62), "UI Volume.*volume=90")
step((0.75, 0.62), "UI Mute.*volume=0 ")
step((0.75, 0.62), "UI Mute.*volume=90")
step((0.834, 0.62), "UI Volume.*volume=100")
step((0.585, 0.62), "UI Subtitles.*cc=false")
step((0.585, 0.62), "UI Subtitles.*cc=true")
step("DPAD_DOWN", "UI Volume.*volume=90")
step((0.50, 0.585), "FIRST_SUBMIT .*paused=true")
shot("transport")
step((0.284, 0.62), "FIRST_SUBMIT .*paused=true")
step((0.49, 0.62), "FIRST_SUBMIT .*paused=true")
for _ in range(3):
    step("DPAD_LEFT", "FIRST_SUBMIT .*paused=true")
    step("DPAD_RIGHT", "FIRST_SUBMIT .*paused=true")
step("SPACE", "Playing true")
step("M", "UI Mute.*volume=0 ")
step("M", "UI Mute.*volume=90")
for _ in range(3):
    step("DPAD_LEFT", "FIRST_SUBMIT .*paused=false")
    step("DPAD_RIGHT", "FIRST_SUBMIT .*paused=false")
step("B", "UI Browser.*browser=true")
step("DPAD_UP", "UI Move")
step("ENTER", "FIRST_SUBMIT index=0")
assert adb("shell", "pidof", pkg) == pid
rows = re.findall(
    r"FIRST_SUBMIT index=(\d+) target=(\d+) pts=(\d+) elapsed_us=(\d+) paused=(\w+)",
    log(),
)
assert len(rows) == 17
with (out / "timings.csv").open("w") as f:
    w = csv.writer(f, lineterminator="\n")
    w.writerow(["action", "index", "target_us", "video_pts_us", "elapsed_us", "paused"])
    for i, row in enumerate(rows):
        w.writerow(["open" if i in (0, 16) else "seek", *row])
seeks = rows[1:-1]
assert all(int(r[0]) == 1 and abs(int(r[1]) - int(r[2])) <= 33334 for r in seeks)
values = [int(r[3]) / 1000 for r in seeks]
print(
    f"{len(values)} seeks, median {statistics.median(values)} ms, max {max(values)} ms"
)
