#!/usr/bin/env python3
"""Measure the self-hosted parser in isolation with a bootstrapped compiler.

Run python3 tooling/bench_compiler_parsing.py --workers 1 2 4 --samples 3
after bootstrap. To compare revisions, save the first probe with --save-probe
and pass that executable to --baseline on the second run. Each pair reads
the same input. Times include process startup, file I/O and AST teardown.
"""
import argparse
import csv
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
import time

import bootstrap


def build_probe(stage, directory, files):
    modules = {"Cinch." + name for name in
               ("Parallel", "Ast", "Parse", "Document", "PackedBody", "Report")}
    modules.update(bootstrap.COMPILER_PRELUDE)
    sources = {name: data for name, data in files.items()
               if name.startswith("Text.") or Path(name).stem in modules}
    sources["Main.cinch"] = Path(__file__).with_name("data").joinpath("parser-benchmark.cinch").read_bytes()
    source = directory / "probe.cinch"
    ir = directory / "probe.ll"
    exe = directory / "probe"
    source.write_bytes(bootstrap.bundle(sources))
    objects = stage / "base-objects.json"
    library = Path(json.loads(objects.read_text())["object"])
    runtime = library.with_name("libcinchruntime.a")
    try:
        subprocess.run([stage / "cinch", "--emit-ir-only", "--interfaces", stage / "base.cpk",
                        "--objects", objects, source, ir], check=True)
    except subprocess.CalledProcessError:
        diagnostics = ir.with_suffix(".ll.diagnostics")
        if diagnostics.exists():
            print(diagnostics.read_text(), file=sys.stderr)
        raise
    link = ["-no-pie", "-ldl", "-lpthread", "-lm"] if sys.platform == "linux" else []
    subprocess.run([os.environ.get("CINCH_CLANG", "clang"), "-O2", "-Wno-override-module",
                    ir, library, runtime, "-o", exe, *link], check=True)
    return exe


def generated(count, size):
    prefix = "worker" if count == 1 else "f"
    body = "".join(f"  {prefix}{i} :: Int -> Int\n  {prefix}{i} x = if x == 0 then x else x + 1\n"
                   for i in range(size))
    names = ["Single"] if count == 1 else [f"Bench{i}" for i in range(count)]
    return "".join(f"module {name} where\n{body}" for name in names).encode()


def measure(directory, args, probes, case, data, writer):
    (directory / "input.cinch").write_bytes(data)
    report = directory / "result.txt"
    expected = None
    env = os.environ.copy()
    for key in ("CINCH_ALLOC_STATS", "CINCH_LEAK_CHECK"):
        env.pop(key, None)
    for trial in range(args.samples):
        counts = reversed(args.workers) if trial % 2 else args.workers
        for i, workers in enumerate(counts):
            env["CINCH_THREADS"] = str(workers)
            order = reversed(probes) if (trial + i) % 2 else probes
            for label, probe in order:
                report.unlink(missing_ok=True)
                start = time.monotonic()
                subprocess.run([probe], cwd=directory, env=env, check=True)
                elapsed = time.monotonic() - start
                result = report.read_bytes()
                if not result or (expected is not None and result != expected):
                    raise RuntimeError(f"{case} module names or spans differ with {label} at {workers} workers")
                expected = result
                writer.writerow([case, len(data), len(result.splitlines()), label, workers,
                                 trial + 1, f"{elapsed:.6f}"])
                sys.stdout.flush()


def positive(value):
    if int(value) <= 0:
        raise argparse.ArgumentTypeError("must be positive")
    return int(value)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", type=Path, default=bootstrap.BUILD / "stage3")
    parser.add_argument("--workers", type=positive, nargs="+", default=[1, 2, 4])
    parser.add_argument("--samples", type=positive, default=3)
    parser.add_argument("--baseline", type=Path, help="previously built parser probe")
    parser.add_argument("--save-probe", type=Path, help="keep the executable for later comparisons")
    parser.add_argument("--source", type=Path, help="measure only this source file")
    args = parser.parse_args()
    soft, hard = resource.getrlimit(resource.RLIMIT_STACK)
    stack = 256 << 20
    if soft != resource.RLIM_INFINITY and soft < stack:
        limit = stack if hard == resource.RLIM_INFINITY else min(hard, stack)
        resource.setrlimit(resource.RLIMIT_STACK, (limit, hard))
    files = bootstrap.collect_compiler_sources()
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        probe = build_probe(args.stage, directory, files)
        probes = [("current", probe)]
        if args.baseline:
            probes.insert(0, ("baseline", args.baseline.resolve()))
        if args.save_probe:
            with args.save_probe.open("xb") as out:
                out.write(probe.read_bytes())
            args.save_probe.chmod(0o755)
        writer = csv.writer(sys.stdout)
        writer.writerow(["case", "bytes", "modules", "revision", "workers", "trial", "seconds"])
        if args.source:
            measure(directory, args, probes, args.source.name, args.source.read_bytes(), writer)
        else:
            measure(directory, args, probes, "balanced", generated(128, 120), writer)
            measure(directory, args, probes, "single", generated(1, 12000), writer)
            measure(directory, args, probes, "compiler", bootstrap.bundle(files), writer)


if __name__ == "__main__":
    main()
