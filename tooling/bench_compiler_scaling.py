#!/usr/bin/env python3
"""Compare self-hosted compiler builds on generated, standalone modules.

Example: python3 tooling/bench_compiler_scaling.py old/cinch new/cinch
The timed samples alternate compiler order. A separate instrumented run
counts allocations, checks for leaks and compares packed interfaces and IR.
"""
import argparse
import os
from pathlib import Path
import re
import resource
import statistics
import subprocess
import tempfile
import time


def wide_module(count):
    # Reversed exports exercise insertion order. Use positions from both
    # ends of the environment, with sparse safety annotations.
    names = [f"f{i:06}" for i in range(count)]
    lines = ["module Main where"]
    lines.extend(f"  export {name}" for name in reversed(names))
    for i, name in enumerate(names):
        if i % 8 == 0:
            lines.append("  #[no-alloc]")
        lines.append(f"  {name} :: Int -> Int")
        body = "x" if i % 2 == 0 else f"{names[0]} ({names[i - 1]} x)"
        lines.append(f"  {name} x = {body}")
    lines.extend(["  main :: Int", f"  main = {names[-1]} 0"])
    return "\n".join(lines) + "\n"


def array_module(count):
    return f"""module Main where
  export Block
  #[repr(C, value)]
  record Block where
    payload :: FixedArray {count} U8
    stamp :: U64
    flag :: U8
  main :: Int
  main = 0
"""


def backend_module(count):
    # Force reachable workers with distinct nominal argument types.
    lines = ["module Main where"]
    for i in range(count):
        lines.extend([f"  data Tag{i} where", f"    Tag{i} :: Int -> Tag{i}"])
    for i in range(count):
        body = "x" if i == 0 else f"f{i-1} (Tag{i-1} x)"
        lines.extend(["  #[inline(never)]", f"  f{i} :: Tag{i} -> Int",
                      f"  f{i} t = case t of", f"    Tag{i} x -> {body}"])
    lines.extend(["  main :: Int", f"  main = f{count-1} (Tag{count-1} 1)"])
    return "\n".join(lines) + "\n"


def layout_module(count, values):
    # Hold the field types and call graph fixed while varying how many
    # declarations contribute a by-value layout.
    lines = ["module Main where"]
    for i in range(count):
        if i < values:
            lines.append("  #[repr(value)]")
        lines.extend([f"  record Pair{i} where", "    left :: U64", "    right :: U64"])
    # Keep the aggregate ABI visible across worker specialization.
    for i in range(count):
        body = "x" if i == 0 else f"f{i-1} (make{i-1} y x)"
        lines.extend(["  #[inline(never)]", f"  make{i} :: U64 -> U64 -> Pair{i}",
                      f"  make{i} x y = Pair{i} x y",
                      "  #[inline(never)]", f"  f{i} :: Pair{i} -> U64",
                      f"  f{i} t = case t of", f"    Pair{i} x y -> {body}"])
    lines.extend(["  main :: Int", f"  main = if f{count-1} (make{count-1} 1 2) == 1 then 1 else 2"])
    return "\n".join(lines) + "\n"


def representation_module(families):
    # Hold the worker graph and reduced argument types constant. Only P0
    # applies, so increasing the rule count measures unrelated lookups too.
    lines = ["module Main where", "  data Boxed a where", "    Wrap :: a -> Boxed a"]
    for i in range(families):
        lines.extend([f"  type family P{i} a where", f"    P{i} Int = Int", f"    P{i} _ = Bool"])
    ty = "P0 Int" if families else "Int"
    value, pattern = "42", "x"
    for _ in range(8):
        ty = f"Boxed ({ty})"
        value, pattern = f"Wrap ({value})", f"Wrap ({pattern})"
    for i in range(64):
        body = "x" if i == 0 else f"f{i-1} x"
        lines.extend(["  #[inline(never)]", f"  f{i} :: {ty} -> {ty}", f"  f{i} x = {body}"])
    lines.extend(["  main :: Int", f"  main = case f63 ({value}) of", f"    {pattern} -> x"])
    return "\n".join(lines) + "\n"


def forwarding_module(branches, eligible):
    # Four calls exhaust the backend's forwarding budget. Vary the arguments
    # to keep the branches distinct without specializing away the workers.
    lines = ["module Main where", "  data Choice where",
             "    Yes :: Int -> Choice", "    No :: Int -> Choice"]
    for i in range(5):
        if i == 0:
            body = "if x < 0 then Yes x else " + ("No x" if eligible else "Yes (x + 1)")
        else:
            body = "".join(f"if x < {j} then f{i-1} (x + {j+1}) else "
                           for j in range(branches - 1)) + f"f{i-1} (x - 1)"
        lines.extend(["  #[inline(never)]", f"  f{i} :: Int -> Choice", f"  f{i} x = {body}"])
    lines.extend(["  #[inline(never)]", "  input :: Int -> Int", "  input x = x + 1",
                  "  main :: Int", "  main = case f4 (input 14) of",
                  "    Yes x -> x", "    No y -> y"])
    return "\n".join(lines) + "\n"


def seed_inputs(root):
    """Write standalone seed workloads for phase tracing or allocator profiling."""
    workers, folds = root / "workers", root / "folds"
    root.mkdir()
    workers.mkdir()
    folds.mkdir()
    lines = ["module Main where", "  data Pair where", "    Pair :: Int -> Int -> Pair"]
    for i in range(1024):
        body = "x" if i == 0 else f"f{i-1} (Pair y x)"
        lines.extend(["  #[inline(never)]", f"  f{i} :: Pair -> Int",
                      f"  f{i} p = case p of", f"    Pair x y -> {body}"])
    lines.extend(["  main :: Int", "  main = f1023 (Pair 1 2)"])
    (workers / "Main.cinch").write_text("\n".join(lines) + "\n")

    lines = ["module Main where"]
    for i in range(32):
        lines.append(f"  import M{i}")
        (folds / f"M{i}.cinch").write_text(
            f"module M{i} where\n  export c{i}\n  c{i} :: Int\n  c{i} = {i}\n"
        )
    for i in range(256):
        lines.extend([f"  f{i} :: List Int", f"  f{i} = [1, 2, 3]"])
    lines.extend(["  main :: Int", "  main = 0"])
    (folds / "Main.cinch").write_text("\n".join(lines) + "\n")


def run(compiler, directory, mode, instrument):
    env = os.environ.copy()
    for flag in ("CINCH_ALLOC_STATS", "CINCH_LEAK_CHECK"):
        if instrument:
            env[flag] = "1"
        else:
            env.pop(flag, None)
    artifact = directory / ("out.cpk" if mode == "--emit-interfaces" else "out")
    artifact.unlink(missing_ok=True)
    diagnostics = directory / "out.diagnostics"
    diagnostics.unlink(missing_ok=True)
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.perf_counter()
    result = subprocess.run(
        [compiler, mode, "Main.cinch", "out"], cwd=directory, env=env,
        capture_output=True, text=True,
    )
    wall = time.perf_counter() - start
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu = after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime
    if result.returncode:
        detail = diagnostics.read_text() if diagnostics.exists() else ""
        raise RuntimeError(f"{compiler} {mode} exited {result.returncode}\n"
                           f"{result.stdout}{result.stderr}{detail}")
    if not instrument:
        return wall * 1000, cpu * 1000
    if not re.search(r"cinch-leak: .*leaked=0\b", result.stderr):
        raise RuntimeError(f"missing clean leak report from {compiler}\n{result.stderr}")
    stats = re.search(r"cinch-alloc: blocks=(\d+) bytes=(\d+) peak=(\d+)", result.stderr)
    if not stats:
        raise RuntimeError(f"missing allocation statistics from {compiler}")
    output = artifact.read_bytes() if mode != "--check" else None
    if output == b"":
        raise RuntimeError(f"empty output from {compiler}")
    return stats.groups(), output


def compare(compilers, directory, mode, samples):
    counts, outputs = zip(*(run(c, directory, mode, True) for c in compilers))
    if len(set(outputs)) != 1:
        raise RuntimeError(f"{mode} output bytes differ between compilers")
    timings = {c: [] for c in compilers}
    for i in range(samples):
        for compiler in (compilers if i % 2 == 0 else reversed(compilers)):
            timings[compiler].append(run(compiler, directory, mode, False))
    for compiler, (blocks, size, peak) in zip(compilers, counts):
        wall, cpu = map(statistics.median, zip(*timings[compiler]))
        print(f"  {compiler} wall_ms={wall:.2f} cpu_ms={cpu:.2f} "
              f"blocks={blocks} bytes={size} peak={peak}", flush=True)


def positive(value):
    number = int(value)
    if number <= 0:
        raise argparse.ArgumentTypeError("expected a positive integer")
    return number


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compilers", nargs="*", type=Path)
    parser.add_argument("--write-seed-inputs", type=Path, metavar="NEW_DIRECTORY",
                        help="generate seed workloads for separate profiling")
    parser.add_argument("--samples", type=positive, default=5)
    parser.add_argument("--widths", nargs="+", type=positive, default=[256, 512, 1024])
    parser.add_argument("--array-size", type=positive, default=67108865)
    parser.add_argument("--types", type=positive, default=256)
    parser.add_argument("--branches", type=positive, default=8)
    parser.add_argument("--families", type=positive, default=32)
    args = parser.parse_args()
    if args.write_seed_inputs:
        seed_inputs(args.write_seed_inputs)
        if not args.compilers:
            return
    if not args.compilers:
        parser.error("provide a self-hosted compiler or --write-seed-inputs")
    compilers = [path.resolve(strict=True) for path in args.compilers]
    with tempfile.TemporaryDirectory() as work:
        directory = Path(work)
        source = directory / "Main.cinch"
        for count in args.widths:
            source.write_text(wide_module(count))
            for mode in ("--check", "--emit-interfaces"):
                print(f"{count} functions {mode}", flush=True)
                compare(compilers, directory, mode, args.samples)
        source.write_text(backend_module(args.types))
        print(f"{args.types} data types --emit-ir-only", flush=True)
        compare(compilers, directory, "--emit-ir-only", args.samples)
        for values in sorted({0, 1, args.types // 2, args.types}):
            source.write_text(layout_module(args.types, values))
            print(f"{values} of {args.types} records by value --emit-ir-only", flush=True)
            compare(compilers, directory, "--emit-ir-only", args.samples)
        for families in (0, args.families):
            source.write_text(representation_module(families))
            print(f"{families} type families, 64 workers --emit-ir-only", flush=True)
            compare(compilers, directory, "--emit-ir-only", args.samples)
        for eligible in (True, False):
            source.write_text(forwarding_module(args.branches, eligible))
            print(f"{args.branches} branches, CSR eligible={eligible} --emit-ir-only", flush=True)
            compare(compilers, directory, "--emit-ir-only", args.samples)
            if (b"Main.f4#csr" in (directory / "out").read_bytes()) != eligible:
                raise RuntimeError("unexpected register return for forwarding workload")
        source.write_text(array_module(args.array_size))
        print(f"{args.array_size} array elements --emit-interfaces", flush=True)
        compare(compilers, directory, "--emit-interfaces", args.samples)


if __name__ == "__main__":
    main()
