"""Measure Servo page load, frame timings and peak browser RSS."""

import argparse
import ctypes
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time


def working_set(process):
    if os.name == "nt":
        from ctypes import wintypes

        class Counters(ctypes.Structure):
            _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
                (name, ctypes.c_size_t) for name in (
                    "peak", "current", "peak_paged", "paged", "peak_nonpaged",
                    "nonpaged", "pagefile", "peak_pagefile",
                )
            ]

        counters = Counters()
        counters.cb = ctypes.sizeof(counters)
        ok = ctypes.windll.psapi.GetProcessMemoryInfo(
            wintypes.HANDLE(int(process._handle)), ctypes.byref(counters), counters.cb
        )
        return counters.peak if ok else 0
    try:
        status = Path(f"/proc/{process.pid}/status").read_text(encoding="ascii")
    except (OSError, UnicodeError):
        return 0
    match = re.search(r"^VmHWM:\s+(\d+) kB", status, re.MULTILINE)
    return int(match[1]) * 1024 if match else 0


def sample(browser, url, directory):
    timings = directory / "frames.txt"
    diagnostics = directory / "browser.stderr"
    peak = 0
    with diagnostics.open("w+", encoding="utf-8") as stderr:
        with subprocess.Popen(
            [browser, "--benchmark-page", url],
            env=os.environ | {"ROUTE_PERF_LOG": str(timings)},
            stdout=subprocess.DEVNULL, stderr=stderr,
        ) as process:
            deadline = time.monotonic() + 50
            while process.poll() is None:
                peak = max(peak, working_set(process))
                if time.monotonic() >= deadline:
                    process.kill()
                    raise RuntimeError("Browser benchmark exceeded 50 seconds")
                time.sleep(0.1)
            stderr.seek(0)
            report = stderr.read()
            exit_code = process.returncode
    line = re.search(r"^ROUTE_PAGE_BENCH (.+)$", report, re.MULTILINE)
    if not line:
        raise RuntimeError(f"Browser did not report page timings (exit {exit_code})\n{report}")
    metrics = dict(re.findall(r"(\w+)=(-?\d+)", line[1]))
    return dict(
        completed=metrics.pop("completed") == "1" and exit_code == 0,
        timings_ms={name: int(value) if int(value) >= 0 else None for name, value in metrics.items()},
        peak_working_set_bytes=peak or None,
        frame_timings=timings.read_text(encoding="utf-8").splitlines(),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("browser", type=Path)
    parser.add_argument("url")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="route-page-bench-") as directory:
        result = sample(args.browser.resolve(strict=True), args.url, Path(directory))
    print(json.dumps(result, indent=2))
    if not result["completed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
