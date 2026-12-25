"""Recompute pacing and seek comparisons from archived and current captures."""

import csv
import json
import math
import statistics
import sys
from pathlib import Path

from analyze import analyze

ARCHIVE = Path(__file__).resolve().parents[1] / "benchmarks"
CASES = ["720p24", "1080p30", "2160p24", "paused"]
TITLES = dict(
    zip(CASES, ["720p · 24 fps", "1080p · 30 fps", "4K · 24 fps", "Paused · 720p"])
)


def read_csv(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def p99(values):
    return round(sorted(values)[math.ceil(len(values) * 0.99) - 1], 3)


def profile(case):
    stats = analyze(case)
    trace = read_csv(case / "frames.csv")
    dt = [float(row["submit_ms"]) for row in trace]
    after = [float(row["after_wait_ms"]) for row in trace]
    # end[i] - end[i-1] - (after[i] - after[i-1]) = wake[i] - wake[i-1]
    # Only the first wake interval cannot be reconstructed.
    wakes = [dt[i] - after[i] + after[i - 1] for i in range(1, len(dt))]
    stats.update(
        first_3600_p99_ms=p99(dt[:3600]),
        second_3600_p99_ms=p99(dt[3600:]) if len(dt) == 7200 else None,
        wake_p99_ms=p99(wakes),
        draw_p99_ms=p99([float(r["draw_ms"]) for r in trace]),
    )
    return stats


def seeking(path):
    rows = [r for r in read_csv(path / "timings.csv") if r["action"] == "seek"]
    times = [int(row["elapsed_us"]) / 1000 for row in rows]
    errors = [abs(int(r["target_us"]) - int(r["video_pts_us"])) for r in rows]
    assert len(times) == 15 and min(times) > 0
    assert sum(r["paused"] == "true" for r in rows) == 9
    assert max(errors) <= (41667 if path.name.startswith("controls-4k") else 33334)
    return {
        "trials": len(times),
        "median_ms": statistics.median(times),
        "peak_ms": max(times),
        "timestamp_error_ms": max(errors) / 1000,
        "paused_median_ms": statistics.median(
            t for t, r in zip(times, rows) if r["paused"] == "true"
        ),
        "playing_median_ms": statistics.median(
            t for t, r in zip(times, rows) if r["paused"] == "false"
        ),
    }


def compare(root):
    frames, seeks = [], []
    fingerprints = {}
    for version, folder in [
        ("0.3.0", ARCHIVE / "pico-0.3.0"),
        ("0.4.0", ARCHIVE / "pico-0.4.0"),
        ("0.4.1", root),
    ]:
        hashes = set()
        for scene in CASES:
            if version == "0.3.0" and scene == "2160p24":
                continue
            case = folder / scene
            device = json.loads((case / "device.json").read_text())
            hashes.add(device["apk_sha256"])
            fingerprint = tuple(
                device[k]
                for k in ("file_sha256", "os", "model", "abi", "api", "cores", "cli")
            )
            if fingerprints.setdefault(scene, fingerprint) != fingerprint:
                raise ValueError(
                    f"{version} {scene} differs in device or clip. Check before comparing."
                )
            stats = profile(case)
            assert stats["intervals"] == (7200 if version == "0.4.1" else 3600)
            frames.append({"version": version, **stats})
        assert len(hashes) == 1
        for name in ["controls", "controls-4k"]:
            if name == "controls-4k" and version == "0.3.0":
                continue
            seeks.append(
                {
                    "version": version,
                    "scene": "1080p30" if name == "controls" else "2160p24",
                    **seeking(folder / name),
                }
            )
    return frames, seeks


def repeats(root):
    """Report every independent 4K launch, keeping trial 1 as the historical comparison."""
    paths = [root / "controls-4k", *sorted(root.glob("controls-4k-*"))]
    return [
        {"run": path.name, **seeking(path)}
        for path in paths
        if (path / "timings.csv").is_file()
    ]


def spikes(root):
    for scene in CASES:
        for r in read_csv(root / scene / "frames.csv"):
            if float(r["submit_ms"]) > 25:
                yield {
                    "scene": scene,
                    **{
                        k: r[k]
                        for k in [
                            "interval",
                            "submit_ms",
                            "wait_ms",
                            "pace_ms",
                            "after_wait_ms",
                            "draw_ms",
                            "prior_gpu_ms",
                        ]
                    },
                }


if __name__ == "__main__":
    root = Path(sys.argv[1])
    for name, rows in zip(["comparison", "seeks"], compare(root)):
        with (root / (name + ".csv")).open("w") as f:
            columns = list(dict.fromkeys(k for row in rows for k in row))
            writer = csv.DictWriter(f, fieldnames=columns, lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
        print(name, len(rows))
    with (root / "spikes.csv").open("w") as f:
        writer = csv.DictWriter(
            f,
            fieldnames=[
                "scene",
                "interval",
                "submit_ms",
                "wait_ms",
                "pace_ms",
                "after_wait_ms",
                "draw_ms",
                "prior_gpu_ms",
            ],
            lineterminator="\n",
        )
        writer.writeheader()
        writer.writerows(spikes(root))

    trials = repeats(root)
    with (root / "seek-repeats.csv").open("w") as f:
        writer = csv.DictWriter(f, fieldnames=list(trials[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(trials)
