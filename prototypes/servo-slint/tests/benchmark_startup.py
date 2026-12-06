"""Measure fresh ROUTE processes under one display server."""

import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import sys
import tempfile


def main(executable, destination):
    pattern = re.compile(r"ROUTE_STARTUP shell_ms=(\d+) engine_ms=(\d+) first_frame_ms=(\d+)")
    names = ("shell_ms", "engine_ms", "first_frame_ms")
    samples = []
    with tempfile.TemporaryDirectory(prefix="route-startup-") as directory:
        env = os.environ.copy()
        env.update(
            ROUTE_BENCH_STARTUP="1",
            ROUTE_SMOKE_EVENT_DRIVEN="1",
            XDG_DATA_HOME=directory,
        )
        for _ in range(5):
            run = subprocess.run(
                [str(Path(executable).resolve()), "--smoke"],
                env=env, capture_output=True, text=True, timeout=45,
            )
            match = pattern.search(run.stderr)
            if run.returncode or match is None:
                raise RuntimeError(f"Startup measurement failed:\n{run.stderr}")
            samples.append(dict(zip(names, map(int, match.groups()))))
    result = {
        "samples": samples,
        "medians": {key: statistics.median(sample[key] for sample in samples) for key in names},
    }
    output = json.dumps(result, indent=2)
    Path(destination).write_text(output + "\n", encoding="utf-8")
    print(output)


if __name__ == "__main__":
    main(*sys.argv[1:])
