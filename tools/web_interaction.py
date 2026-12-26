"""Exercise Web Theater with a centered PICO Emulator controller, offline."""

import argparse
import hashlib
import subprocess
import time
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("serial")
parser.add_argument("output", type=Path)
args = parser.parse_args()
pkg = "dev.coldrazer.picocinema"
out = args.output / "web-controls"
out.mkdir(parents=True, exist_ok=False)


def adb(*cmd):
    return subprocess.check_output(["adb", "-s", args.serial, *cmd], text=True).strip()


def pico(*cmd):
    subprocess.run(["pico-cli", *cmd], check=True, stdout=subprocess.DEVNULL)


def tap(x, y):
    pico(
        "emulator", "input", "tap", "--source", "controller",
        "--hand", "right", "--x", str(x), "--y", str(y),
    )
    time.sleep(0.22)


def shot(name):
    pico(
        "capture", "screenshot", "--spatial", "--size", "1920x1080",
        "-d", args.serial, "--out", str((out / (name + ".png")).resolve()),
    )


def logs():
    return adb("logcat", "-d", "--pid=" + pid, "-s", "PicoCinema:I")


def expect(event, action=None):
    offset = len(logs()) if action else 0
    if action:
        action()
    end = time.monotonic() + 10
    while time.monotonic() < end:
        trace = logs()
        (out / "session.txt").write_text(trace + "\n")
        assert "Playback error" not in trace and "Web display:" not in trace
        if event in trace[offset:]:
            print(event, flush=True)
            return
        time.sleep(0.2)
    raise RuntimeError((event, trace[-600:]))


assert adb("shell", "getprop ro.boot.qemu") == "1"
assert adb("shell", "pm path com.pico.xr.openxr_runtime").startswith("package:")
apk = Path("app/build/outputs/apk/debug/app-debug.apk")
digest = hashlib.sha256(apk.read_bytes()).hexdigest()
assert adb("shell", f"pm path {pkg} | cut -d: -f2 | xargs sha256sum").split()[0] == digest
(out / "apk.sha256").write_text(digest + "\n")
adb("shell", "am", "start", "-W", "-S", "-n", pkg + "/android.app.NativeActivity",
    "-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER")
pid = adb("shell", "pidof", pkg)
assert pid.isdigit()
expect("AAudio rate=48000")
expect("Playing false", lambda: adb("shell", "input keyevent KEYCODE_SPACE"))
expect("Web home ready", lambda: tap(0.809, 0.617))
time.sleep(0.5)
shot("home")
tap(0.57, 0.30)   # address field
tap(0.675, 0.726)  # keyboard
tap(0.24, 0.55)    # Q
shot("keyboard")
tap(0.73, 0.67)    # done
expect("Web demo playing", lambda: tap(0.24, 0.47))
time.sleep(4.5)
shot("orbit")
expect("Web home ready", lambda: tap(0.24, 0.725))  # Back
expect("Web demo ready", lambda: tap(0.327, 0.725))  # Forward
expect("Web Theater closed", lambda: tap(0.85, 0.725))
time.sleep(0.5)
assert "Playing true" not in logs().split("Web Theater closed")[-1]
assert "PicoCinema Web" not in adb("shell", "dumpsys display")
shot("restored")
expect("Playing true", lambda: adb("shell", "input keyevent KEYCODE_SPACE"))
expect("Web home ready", lambda: adb("shell", "input keyevent KEYCODE_W"))
expect("Playing true", lambda: tap(0.85, 0.725))
assert "Trigger aim=" not in logs().split("Web Theater opened", 1)[1]
print("Web Theater controller checks passed")
