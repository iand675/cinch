"""Interleave builds and modes. Print raw loop timings in nanoseconds as JSON."""

import argparse
import json
import os
import random
import statistics
import subprocess
import tempfile
from pathlib import Path


def bench(binaries, allocate, iterations, runs):
    modes = ["reference", "disabled", "tasks", "sampled", "exact", "cpu"]
    data = {key: [] for key in modes}
    checksum = None
    with tempfile.TemporaryDirectory() as output:
        for i in range(runs + 1):
            random.Random(i).shuffle(modes)
            for mode in modes:
                env = dict(
                    os.environ,
                    CINCH_THREADS="1",
                    CINCH_OTEL_DIR="",
                    CINCH_OTEL_HEAP="off",
                )
                if mode not in ("reference", "disabled"):
                    env["CINCH_OTEL_DIR"] = output
                    env["CINCH_OTEL_HEAP"] = {"sampled": "65536", "exact": "exact"}.get(
                        mode, "off"
                    )
                cmd = [binaries[mode != "reference"], str(allocate), str(iterations)]
                if mode == "cpu":
                    cmd = [
                        "samply",
                        "record",
                        "-s",
                        "-r",
                        "250",
                        "-o",
                        output + "/native.json",
                        "--",
                        *cmd,
                    ]
                result = subprocess.check_output(cmd, env=env, text=True)
                ns, value = result.split()
                if checksum is not None and checksum != value:
                    raise ValueError(f"{mode} changed the program result")
                checksum = value
                if i:
                    data[mode].append(int(ns))
    return {
        key: {"median_ms": statistics.median(values) / 1e6, "ns": values}
        for key, values in data.items()
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--runs", type=int, default=11)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as build:
        bins = []
        for i, archive in enumerate((args.reference, args.candidate)):
            binary = Path(build) / str(i)
            subprocess.run(
                [
                    "clang",
                    "-O3",
                    "-fno-omit-frame-pointer",
                    Path(__file__).with_name("profile.c"),
                    archive,
                    "-o",
                    binary,
                ],
                check=True,
            )
            bins.append(binary)
        print(
            json.dumps(
                {
                    "allocation": bench(bins, 1, 6000000, args.runs),
                    "arithmetic": bench(bins, 0, 100000000, args.runs),
                },
                indent=2,
            )
        )
