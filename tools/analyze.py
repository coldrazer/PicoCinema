"""Derive all summary statistics directly from the recorded traces."""

import csv
import json
import math
import re
import statistics
import sys
from pathlib import Path


def snapshot(file):
    lines = file.read_text().splitlines()
    stat = lines[1].rsplit(")", 1)[1].split()
    return (
        float(lines[0].split()[0]),
        int(stat[11]) + int(stat[12]),
        int(lines[1].split()[0]),
    )


def analyze(folder):
    def load(name):
        return (folder / name).read_text()

    with (folder / "frames.csv").open() as f:
        rows = list(csv.DictReader(f))
    count = 7200 if "pace_ms" in rows[0] else 3600
    assert [int(r["interval"]) for r in rows] == list(range(1, count + 1))
    paused = folder.name == "paused"
    assert all((r["paused"] == "true") == paused for r in rows)

    def values(key):
        return [float(r[key]) for r in rows if r[key]]

    dt = values("submit_ms")

    def pct(seq, n):
        return sorted(seq)[math.ceil(len(seq) * n / 100) - 1]

    assert min(dt) > 0 and len(dt) == len(rows)
    sec = sum(dt) * 0.001
    serials = [int(r["video_serial"]) for r in rows]
    jumps = [b - a for a, b in zip(serials, serials[1:])]
    assert min(jumps) >= 0
    fresh = sum(v > 0 for v in jumps)
    missed = sum(max(0, v - 1) for v in jumps)
    assert (fresh == 0) == paused
    stages = values("prior_gpu_ms")
    assert stages and min(stages) > 0
    session = load("session.txt")
    assert f"CAPTURE_READY n={count}" in session and "Playback error" not in session
    dev = json.loads(load("device.json"))
    t0, a, pid = snapshot(folder / "start.txt")
    t1, b, pid2 = snapshot(folder / "end.txt")
    assert (
        pid == pid2
        and -2 < t1 - t0 - count / 60 < 5
        and f"MEMINFO in pid {pid}" in load("memory.txt")
    )
    cli = json.loads(load("pico.json"))
    assert cli["metadata"]["package"] == "dev.coldrazer.picocinema"
    epochs = re.findall(r"AUDIO_END written=(\d+) xruns=(\d+)", session)
    loops = re.findall(r"LOOP count=\d+ frames=(\d+)", session)
    frames = 720 if folder.name == "1080p30" else 576
    assert paused or (
        len(loops) >= count // 1800 and all(int(x) == frames for x in loops)
    )
    assert len(epochs) == len(loops)
    assert all(int(samples) == 24 * 48000 for samples, _ in epochs)
    width, height = (1920, 1080) if folder.name == "1080p30" else (1280, 720)
    video_path = {}
    if folder.name == "2160p24":
        width, height = 3840, 2160
    if "ahb" in rows[0]:
        assert (
            "Retrying" not in session
            and f"VIDEO {width}x{height} surface=true" in session
        )
        assert "AHB [" in session
        assert all(r["ahb"] == "true" and int(r["host_video_bytes"]) == 0 for r in rows)
        video_path = {
            "ahb_intervals": len(rows),
            "max_host_video_bytes": max(map(int, values("host_video_bytes"))),
        }
    if "pace_ms" in rows[0]:
        video_path.update(
            recordings=sum(r["recorded"] == "true" for r in rows),
            pace_mean_ms=round(statistics.mean(values("pace_ms")), 3),
            pace_p99_ms=round(pct(values("pace_ms"), 99), 3),
            draw_p99_ms=round(pct(values("draw_ms"), 99), 3),
            busy_p99_ms=round(
                pct(
                    [a - b for a, b in zip(values("after_wait_ms"), values("pace_ms"))],
                    99,
                ),
                3,
            ),
        )
    assert f"width: int32({width}), height: int32({height})" in session
    assert "AAudio rate=48000 channels=2" in session
    # Skip the clock discontinuity on the film's loop boundary for the
    # timestamp diagnostic only. Retain all intervals in the timing summary.
    offsets = [(int(r["media_clock_us"]) - int(r["video_pts_us"])) / 1000 for r in rows]
    return dict(
        scene=folder.name,
        seconds=round(sec, 4),
        intervals=len(rows),
        submission_hz=round(len(rows) / sec, 3),
        p50_ms=round(pct(dt, 50), 3),
        p95_ms=round(pct(dt, 95), 3),
        p99_ms=round(pct(dt, 99), 3),
        peak_ms=round(max(dt), 3),
        over25=sum(v > 25 for v in dt),
        mean_draw_ms=round(statistics.mean(values("draw_ms")), 3),
        mean_after_wait_ms=round(statistics.mean(values("after_wait_ms")), 3),
        mean_gpu_ms=round(statistics.mean(stages), 3),
        video_changes=fresh,
        video_changes_hz=round(fresh / (sec - dt[0] * 0.001), 3),
        skipped_serials=missed,
        loops=len(loops),
        audio_frames_complete=sum(int(e[0]) for e in epochs),
        end_xruns=sum(int(e[1]) for e in epochs),
        media_tick_p95_ms=None
        if paused
        else round(pct([abs(v) for v in offsets if abs(v) < 12000], 95), 2),
        app_cpu_pct=round((b - a) * 100 / (t1 - t0) / dev["tick"], 2),
        app_pss_mib=round(
            int(re.search(r"TOTAL PSS:\s+(\d+)", load("memory.txt"))[1]) / 1024, 2
        ),
        startup_ms=int(re.search(r"TotalTime: (\d+)", load("launch.txt"))[1]),
        cli_app_fps_samples=sum(e["appFps"] is not None for e in cli["rawData"]),
        cli_verdict=cli["diagnosis"]["result"],
        **video_path,
    )


if __name__ == "__main__":
    root = Path(sys.argv[1])
    cases = [root / x for x in ("paused", "720p24", "1080p30")]
    if (root / "2160p24").is_dir():
        cases.append(root / "2160p24")
    assert (
        len({json.loads((c / "device.json").read_text())["apk_sha256"] for c in cases})
        == 1
    )
    data = [analyze(c) for c in cases]
    with (root / "summary.csv").open("w") as f:
        w = csv.DictWriter(f, fieldnames=list(data[0]), lineterminator="\n")
        w.writeheader()
        w.writerows(data)
    print((root / "summary.csv").read_text())
