"""Interleave two archives and two opt-in ownership builds of the same program."""

import argparse
import json
import os
import random
import statistics
import subprocess
import tempfile
from pathlib import Path


def measure(cases, runs):
    modes = list(cases)
    values = {name: [] for name in modes}
    checksum = None
    for i in range(runs + 1):
        random.Random(i).shuffle(modes)
        for name in modes:
            exe, args, heap = cases[name]
            with tempfile.TemporaryDirectory() as output:
                env = dict(
                    os.environ,
                    CINCH_THREADS="1",
                    CINCH_OTEL_DIR=output if heap else "",
                    CINCH_OTEL_HEAP=heap or "off",
                    CINCH_OTEL_FLIGHT="0",
                    CINCH_PROFILE_SITES=output + "/ownership.json",
                )
                raw = subprocess.check_output(
                    [exe.resolve(), *args], env=env, text=True
                )
                ns, *rest = raw.split()
                if checksum is not None and checksum != rest:
                    raise ValueError(f"{name} produced a different checksum")
                checksum = rest
                if name in ("reuse", "all"):
                    data = json.loads(Path(output, "ownership.json").read_bytes())
                    hits = [
                        data["counts"][2 * j : 2 * j + 2]
                        for j, site in enumerate(data["sites"])
                        if site[3] == "Cell reused"
                    ]
                    expected = (
                        [0, 3_000_000] if args == ["copies"] else [99_999_000, 1000]
                    )
                    if hits != [expected]:
                        raise ValueError(
                            f"{name} has unexpected guarded decisions: {hits}"
                        )
                if i:
                    values[name].append(int(ns))
    return {
        name: {"median_ms": statistics.median(v) / 1e6, "ns": v}
        for name, v in values.items()
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["previous", "candidate", "plain", "reuse", "all"]:
        parser.add_argument(name, type=Path)
    parser.add_argument("--runs", type=int, default=13)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        cases = {}
        for name in ["previous", "candidate"]:
            exe = Path(tmp) / name
            subprocess.run(
                [
                    "clang",
                    "-O3",
                    "-fno-omit-frame-pointer",
                    Path(__file__).with_name("profile.c"),
                    getattr(args, name),
                    "-o",
                    exe,
                ],
                check=True,
            )
            for mode in ("", "65536"):
                cases[name + ("_sampled" if mode else "")] = (
                    exe,
                    ["1", "6000000"],
                    mode,
                )
        allocation = measure(cases, args.runs)

        def profile(mode):
            return measure(
                {
                    m: (getattr(args, m), [mode], "off")
                    for m in ["plain", "reuse", "all"]
                },
                args.runs,
            )

        print(
            json.dumps(
                {
                    "allocation": allocation,
                    "probes": profile("stress"),
                    "copies": profile("copies"),
                },
                indent=2,
            )
        )


if __name__ == "__main__":
    main()
