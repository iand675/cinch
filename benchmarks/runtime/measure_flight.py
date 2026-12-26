"""Interleave Stage 3 executables linked to the reference and candidate archives."""

import argparse
import json
import os
import random
import statistics
import subprocess
import tempfile
from pathlib import Path

# Two tasks, two events per cooperative yield, plus setup and completion.
EVENTS = {"mixed": 5018, "dense": 500018, "switch": 2000018}
CAPACITY = 8192


def check_history(output, workload):
    capture = json.loads(next(Path(output).glob("*.exit.flight.json")).read_bytes())
    (lane,) = capture["lanes"]
    events = lane["events"]
    count = EVENTS[workload]
    if (
        lane["overwritten"] + len(events) != count
        or len(events) != min(CAPACITY, count)
        or capture["lost"]
    ):
        raise ValueError(f"{workload}: missing scheduler events")
    stamps = [event[0] for event in events]
    if stamps != sorted(stamps):
        raise ValueError(f"{workload}: timestamps went backwards")
    if events[-1][0] <= events[0][0]:
        raise ValueError(f"{workload}: no elapsed time")
    # Require exactly the same order, task IDs, names, wakers and worker
    # slots. Elapsed times and native thread IDs vary across executions.
    return [event[1:] for event in events]


def run(args, workload):
    modes = ["reference", "disabled", "flight", "armed"]
    executables = {"reference": args.reference}
    if args.previous:
        modes.append("previous")
        executables["previous"] = args.previous
    times = {key: [] for key in modes}
    checksum = None
    history = None
    for i in range(args.runs + 1):
        random.Random(i).shuffle(modes)
        for mode in modes:
            exe = executables.get(mode, args.candidate)
            recording = mode in ("flight", "armed", "previous")
            with tempfile.TemporaryDirectory() as output:
                env = dict(
                    os.environ,
                    CINCH_THREADS="1",
                    CINCH_OTEL_HEAP="off",
                    CINCH_OTEL_DIR=output if recording else "",
                    CINCH_OTEL_FLIGHT="1",
                    CINCH_FLIGHT_EVENTS=str(CAPACITY),
                    CINCH_FLIGHT_TRIGGER_MS="20" if mode == "armed" else "0",
                    CINCH_FLIGHT_TRIGGER_BYTES="0",
                )
                result = subprocess.check_output(
                    [exe.resolve(), workload], env=env, text=True
                )
                ns, value = result.split()
                if checksum is not None and checksum != value:
                    raise ValueError(f"{mode} changed the program result")
                checksum = value
                if recording:
                    actual = check_history(output, workload)
                    if history is not None and actual != history:
                        raise ValueError(f"{mode} changed the retained event sequence")
                    history = actual
                if i:
                    times[mode].append(int(ns))
    return {
        "events": EVENTS[workload],
        "retained": len(history),
        "checksum": checksum,
        "medians_ms": {k: statistics.median(v) / 1e6 for k, v in times.items()},
        "ns": times,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--previous", type=Path, help="previous flight recorder binary")
    parser.add_argument("--runs", type=int, default=11)
    options = parser.parse_args()
    print(json.dumps({w: run(options, w) for w in EVENTS}, indent=2))
