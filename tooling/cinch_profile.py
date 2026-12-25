#!/usr/bin/env python3
"""Record, inspect and compare local Cinch profiles. Requires Python 3.9+."""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from collections import Counter
from pathlib import Path

import cinch_constructors
import cinch_library
import cinch_ownership
from cinch_flight import attrs, decode, intervals, scheduling
from cinch_memory import Allocations, differential
from cinch_samply import add_cpu, cpu_only


def create_private(path):
    return open(
        path,
        "x",
        encoding="utf-8",
        opener=lambda name, flags: os.open(name, flags, 0o600),
    )


def constructor_lookup(args, executable):
    if args.library and not args.library_map:
        raise ValueError("--library requires --library-map")
    application = args.application_map
    if executable and not application and cinch_library.sidecar(executable).is_file():
        application = cinch_library.sidecar(executable)
    if not (args.library_map or application):
        return None
    if not executable:
        raise ValueError("supply the recorded --executable with constructor maps")
    return cinch_library.Lookup(
        args.library_map,
        args.library or executable.with_suffix(".library.o"),
        executable,
        application,
    )


def unpack(source, directory, executable=None, native=None, library=None):
    profile, traces = decode(source)
    if library:
        cinch_constructors.annotate(profile, library)
    spans = traces["resourceSpans"][0]["scopeSpans"][0]["spans"]
    if native is not None:
        add_cpu(profile, spans, native, executable)
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    for signal, doc in [("traces", traces), ("profiles", profile)]:
        path = directory / (spans[0]["traceId"] + "." + signal + ".json")
        with create_private(path) as out:
            json.dump(doc, out, separators=(",", ":"))
    view = cinch_ownership.attach(analyze(profile, spans), directory)
    summary(view)
    report(view, directory / "index.html")


def snapshot(directory, output):
    active = list(directory.glob("*.recording"))
    if len(active) != 1:
        raise ValueError("expected one active flight recording")
    stem = active[0].stem
    request = directory / (stem + ".trigger")
    try:
        create_private(request).close()
    except FileExistsError:
        pass
    until = time.monotonic() + 15
    while time.monotonic() < until:
        for path in directory.glob(stem + ".*.flight.json"):
            if not path.name.endswith(".exit.flight.json"):
                return unpack(path, output)
        time.sleep(0.02)
    raise ValueError(
        "no incident published within 15 s, check the program and recording directory"
    )


def load(directory):
    if directory.is_file() and directory.name.endswith(".flight.json"):
        profile, trace = decode(directory)
        return profile, trace["resourceSpans"][0]["scopeSpans"][0]["spans"], directory

    paths = list(directory.glob("*.profiles.json"))
    if len(paths) != 1:
        raise ValueError(
            f"expected a single program capture in {directory}, found {len(paths)}"
        )
    path = paths[0]
    profile = json.loads(path.read_bytes())
    if path.name == "cpu.profiles.json":
        return profile, [], path
    trace = json.loads(
        path.with_name(path.name.replace(".profiles.", ".traces.")).read_bytes()
    )
    resource = trace["resourceSpans"][0]
    if resource["resource"] != profile["resourceProfiles"][0]["resource"]:
        raise ValueError("profile and trace describe different processes")
    return profile, resource["scopeSpans"][0]["spans"], path


def record(args):
    command = args.command
    if command[:1] == ["--"]:
        command = command[1:]
    if not command or not shutil.which(command[0]):
        raise ValueError("supply an executable after --")
    if not args.runtime_only and not shutil.which("samply"):
        raise ValueError(
            "install samply or pass --runtime-only for tasks, waits and heap"
        )
    if args.heap not in ("off", "exact") and not 2 <= int(args.heap) <= 1073741824:
        raise ValueError(
            "--heap expects off, exact or a byte period from 2 to 1073741824"
        )
    if args.cpu_only and args.heap != "off":
        raise ValueError("--cpu-only cannot track heap allocations")
    if not 1 <= args.rate <= 10000:
        raise ValueError("--rate expects 1 to 10000 Hz")
    if args.flight and (args.cpu_only or args.heap == "exact"):
        raise ValueError(
            "--flight requires task tracing and accepts --heap off or a byte period"
        )
    if (args.trigger_ms or args.trigger_bytes or args.events) and not args.flight:
        raise ValueError("recording thresholds and ring capacity require --flight")
    if (
        not 16 <= (args.events if args.events is not None else 8192) <= 65536
        or min(args.trigger_ms, args.trigger_bytes) < 0
    ):
        raise ValueError("use 16–65536 events and nonnegative trigger thresholds")
    executable = Path(shutil.which(command[0])).resolve()
    if (
        args.library_map or args.application_map or args.library
    ) and args.heap == "off":
        raise ValueError("constructor maps require heap capture")
    library = constructor_lookup(args, executable) if args.heap != "off" else None
    directory = args.directory.resolve()
    directory.mkdir(mode=0o700, parents=True)
    env = dict(
        os.environ,
        CINCH_OTEL_DIR="" if args.cpu_only else str(directory),
        CINCH_OTEL_HEAP=args.heap,
        CINCH_PROFILE_SITES="" if args.cpu_only else str(directory / "ownership.json"),
        CINCH_OTEL_FLIGHT="1" if args.flight else "0",
        CINCH_FLIGHT_EVENTS=str(args.events or 8192),
        CINCH_FLIGHT_TRIGGER_MS=str(args.trigger_ms),
        CINCH_FLIGHT_TRIGGER_BYTES=str(args.trigger_bytes),
    )
    if not args.runtime_only:
        command = [
            "samply",
            "record",
            "-s",
            "--unstable-presymbolicate",
            "-r",
            str(args.rate),
            "-o",
            str(directory / "native.json"),
            "--",
            *command,
        ]
    status = subprocess.run(command, env=env, check=False).returncode
    if status < 0:
        status = 128 - status
    try:
        for file in directory.glob("native*.json"):
            if not file.is_symlink():
                file.chmod(0o600)
        if args.flight:
            captures = sorted(directory.glob("*.flight.json"))
            if not captures:
                raise ValueError("no flight data. Check the linked runtime")
            for capture in captures:
                final = capture.name.endswith(".exit.flight.json")
                dest = directory if final else directory / "incident"
                if not final and (dest / "index.html").exists():
                    dest = directory / "incident-complete"
                unpack(
                    capture,
                    dest,
                    executable,
                    None if args.runtime_only else directory,
                    library,
                )
            return status
        if args.cpu_only:
            profile, spans, path = (
                cpu_only(directory),
                [],
                directory / "cpu.profiles.json",
            )
        else:
            profile, spans, path = load(directory)
        if not args.runtime_only:
            add_cpu(profile, spans, directory, executable)
        named = cinch_constructors.annotate(profile, library)
        if named or not args.runtime_only:
            tmp = path.with_suffix(".tmp")
            with create_private(tmp) as f:
                json.dump(profile, f, separators=(",", ":"))
            tmp.replace(path)
        view = cinch_ownership.attach(analyze(profile, spans), directory)
        summary(view)
        report(view, directory / "index.html")
    except (OSError, ValueError, IndexError, KeyError) as error:
        print(f"cinch-profile: {error}. Raw output in {directory}", file=sys.stderr)
        return status or 1
    return status


def names(dictionary):
    strings = dictionary["stringTable"]
    labels = [strings[fn.get("nameStrindex", 0)] for fn in dictionary["functionTable"]]
    rust = list(
        dict.fromkeys(
            n
            for n in labels
            if n.startswith("_R") and n.replace("_", "").isalnum() and n.isascii()
        )
    )
    decoded = {}
    if rust and shutil.which("c++filt"):
        demangle = subprocess.run(
            ["c++filt"],
            input="\n".join(rust) + "\n",
            text=True,
            capture_output=True,
            check=False,
        )
        if demangle.returncode == 0:
            decoded = dict(zip(rust, demangle.stdout.splitlines()))
    return [decoded.get(n, n).removeprefix("cinch.typed.m.") for n in labels]


def tags(dictionary, item):
    result = {}
    for index in item.get("attributeIndices", []):
        attr = dictionary["attributeTable"][index]
        result[dictionary["stringTable"][attr["keyStrindex"]]] = next(
            iter(attr["value"].values())
        )
    return result


def stack_labels(d):
    functions = names(d)
    stacks = []
    for stack in d["stackTable"]:
        frames = []
        for i in stack.get("locationIndices", []):
            location = d["locationTable"][i]
            lines = location.get("lines", [])
            if not lines:
                frames.append(hex(int(location.get("address", 0))))
            for line in lines:
                frames.append(functions[line["functionIndex"]] or "[unknown]")
        stacks.append(frames or ["[no stack]"])
    return stacks


def analyze(profile, spans):
    cinch_constructors.annotate(profile)
    d = profile["dictionary"]
    resource = profile["resourceProfiles"][0]
    scope_profiles = [
        p for scope in resource["scopeProfiles"] for p in scope["profiles"]
    ]
    epoch = (
        int(spans[0]["startTimeUnixNano"])
        if spans
        else int(scope_profiles[0]["timeUnixNano"])
    )
    duration = (
        int(spans[0]["endTimeUnixNano"]) - epoch
        if spans
        else int(scope_profiles[0]["durationNano"])
    )
    tasks, signals, notes = [], {}, []
    ids = {s["spanId"]: i for i, s in enumerate(spans)}
    for i, span in enumerate(spans):
        fields = attrs(span)
        tasks.append(
            {
                "name": f"{span['name']} #{i}",
                "id": span["spanId"],
                "parent": ids.get(span.get("parentSpanId")),
                "cpu": int(fields["cinch.task.cpu_time_ns"])
                if "cinch.task.cpu_time_ns" in fields
                else None,
                "partial": "cinch.partial_start" in fields
                or "cinch.partial_end" in fields,
                "error": span.get("status", {}).get("code") == 2,
                "states": [
                    [a - epoch, b - epoch, state, tid]
                    for a, b, state, tid in intervals(span)
                ],
            }
        )
    schedule = scheduling(spans, tasks, epoch)
    if spans:
        meta = attrs(spans[0])
        if "cinch.flight.reason" in meta:
            notes.append(
                f"Flight recording · {meta['cinch.flight.reason']} · {schedule['steals']} steals."
            )
            if int(meta["cinch.flight.overwritten"]):
                notes.append(
                    f"{int(meta['cinch.flight.overwritten']):,} older events overwritten. Showing the shared retained window."
                )
        for key, value in meta.items():
            if "dropped" in key and int(value):
                notes.append(f"{key} = {value}. Capture incomplete.")
        merged = int(attrs(spans[0]).get("cinch.runtime.merged_allocation_samples", 0))
        if merged:
            notes.append(
                f"{merged:,} allocation observations merged by weight. "
                "Stacks and times represent multiple observations."
            )
        dropped = sum(s["droppedEventsCount"] for s in spans)
        if dropped:
            notes.append(
                f"{dropped} task events lost. Incomplete intervals marked unknown."
            )
    stacks = stack_labels(d)
    memory = Allocations(stacks)
    complete = (
        spans
        and not int(meta.get("cinch.runtime.dropped_allocation_samples", 0))
        and not int(meta.get("cinch.runtime.dropped_lifetimes", 0))
    )
    if spans and "cinch.heap.pruned_before_ns" in meta:
        notes.append(
            "Older released blocks expired. Allocation history starts at the retained heap window."
        )
    for p in scope_profiles:
        kind = d["stringTable"][p["sampleType"]["typeStrindex"]]
        unit = d["stringTable"][p["sampleType"]["unitStrindex"]]
        if kind == "inuse_space":
            kind = tags(d, p)["cinch.heap.snapshot"]
        if kind == "allocated_space" and int(p.get("period", 1)) > 1:
            notes.append(
                f"Allocation estimates use one random byte per {int(p['period']):,} bytes."
            )
        rows = []
        for sample in p["samples"]:
            link = d["linkTable"][sample.get("linkIndex", 0)]
            task = ids.get(link.get("spanId"), -1)
            fields = tags(d, sample)
            values, times = sample["values"], sample["timestampsUnixNano"]
            if len(values) != len(times):
                raise ValueError("unpaired sample timestamps")
            for value, timestamp in zip(values, times):
                index = sample["stackIndex"]
                if unit == "bytes":
                    index = memory.shape(index, fields)
                row = [
                    int(timestamp) - epoch,
                    int(value),
                    index,
                    task,
                    fields.get("cinch.wait.reason", ""),
                    fields.get("thread.id"),
                ]
                rows.append(row)
                if kind == "allocated_space":
                    tracked = complete and (
                        "cinch.flight.reason" in meta
                        or (
                            int(p.get("period", 0)) == 1 and "cinch.heap.kind" in fields
                        )
                    )
                    memory.observe(row, fields, epoch, tracked)
        rows.sort()
        signals[kind] = {"unit": unit, "rows": rows, "period": p.get("period")}
        if kind == "cpu":
            if not rows:
                notes.append(
                    "No CPU samples landed in this window. Run a longer workload."
                )
            elif spans:
                total = sum(r[1] for r in rows)
                linked = sum(r[1] for r in rows if r[3] >= 0)
                notes.append(
                    f"Task attribution covers {linked / total:.1%} of sampled CPU time."
                )
    memory.finish(signals, notes)
    for delay in schedule["delays"]:
        hot = Counter()
        for when, value, stack, owner, _, tid in signals.get("cpu", {}).get("rows", []):
            if (
                owner == delay["owner"]
                and str(tid) == str(delay["thread"])
                and delay["start"] <= when < delay["end"]
            ):
                hot[stacks[stack][0]] += value
        if hot:
            delay["hot"] = hot.most_common(1)[0][0]
    return {
        "duration": duration,
        "tasks": tasks,
        "schedule": schedule,
        "lifetimes": memory.lifetimes,
        "native": memory.native,
        "signals": signals,
        "stacks": stacks,
        "notes": notes,
        "service": attrs(resource["resource"]).get("service.name", "CPU only"),
    }


def fmt(value, unit):
    if unit == "blocks":
        return f"{value:,.2f}".rstrip("0").rstrip(".") + " blocks"
    if unit == "bytes":
        return f"{value:,.0f} B"
    return f"{value / 1e6:,.3f} ms"


def costs(view, kind):
    direct, inclusive = Counter(), Counter()
    for _, value, index, _, reason, _ in view["signals"][kind]["rows"]:
        stack = view["stacks"][index]
        if kind != "cpu":
            # Allocation and park stacks begin inside the recorder.
            stack = [
                f for f in stack if not f.startswith("cinchruntime::otel::")
            ] or stack
        direct[reason or stack[0]] += value
        for frame in set(stack):
            inclusive[frame] += value
    return direct, inclusive


def summary(view, before=None):
    print(
        f"{view['service']}   {fmt(view['duration'], 'nanoseconds')} elapsed   "
        f"{len(view['tasks'])} tasks"
    )
    if before:
        print(
            f"  Elapsed change  {(view['duration'] - before['duration']) / 1e6:+,.3f} ms"
        )
        for missing in before["signals"].keys() - view["signals"].keys():
            print(f"  {missing} missing from current capture")
    for note in view["notes"]:
        print("  " + note)
    for label, location, ir, op, other, a, b in view.get("ownership", [])[:20]:
        extra = f" · {other} {b:,} ({b / (a + b):.1%})" if other else ""
        print(f"  {label} · {op} {a:,}{extra}  {location}  {ir}")
    for delay in view["schedule"]["delays"][:5]:
        elapsed = delay["end"] - delay["start"]
        if elapsed < 100_000:
            continue
        overlap = ""
        if delay["owner"] is not None:
            overlap = f" · task #{delay['owner']} ran concurrently for {delay['overlap'] / 1e6:.3f} ms on thread {delay['thread']}"
        if delay.get("hot"):
            overlap += " · " + delay["hot"]
        print(
            f"  Task #{delay['task']} · {delay['kind']} {elapsed / 1e6:.3f} ms{overlap}"
        )
    for kind, signal in view["signals"].items():
        unit = signal["unit"]
        direct, inclusive = costs(view, kind)
        total = sum(direct.values())
        print(f"\n{kind}   {fmt(total, unit)}   {len(signal['rows']):,} observations")
        if before is not None:
            if kind not in before["signals"]:
                print("  missing from baseline")
                continue
            old, previous_inclusive = costs(before, kind)
            if before["signals"][kind]["unit"] != unit:
                raise ValueError("incompatible measurement units")
            if before["signals"][kind]["period"] != signal["period"]:
                print(
                    "  Sampling periods differ. Repeat with matching settings to compare costs."
                )
                continue
            change = total - sum(old.values())
            print(
                f"  Total change  {'+' if change >= 0 else '-'}{fmt(abs(change), unit)}"
            )
            for title, new, baseline in [
                ("self", direct, old),
                ("inclusive", inclusive, previous_inclusive),
            ]:
                changes = [
                    (new[k] - baseline[k], k) for k in new.keys() | baseline.keys()
                ]
                for delta, label in sorted(changes, key=lambda x: (-abs(x[0]), x[1]))[
                    :5
                ]:
                    if delta:
                        print(
                            f"  {title:>9}  {'+' if delta > 0 else '-'}{fmt(abs(delta), unit):>14}  {label}"
                        )
        elif total:
            for label, amount in direct.most_common(5):
                print(f"  {amount / total:6.1%}  {fmt(amount, unit):>14}  {label}")
            callers = [
                (label, v)
                for label, v in inclusive.most_common()
                if label.startswith("Main.") and label not in direct
            ]
            for label, amount in callers[:3]:
                print(f"  caller  {fmt(amount, unit):>14}  {label}")


def report(view, path):
    template = Path(__file__).with_name("cinch_profile.html").read_text()
    payload = json.dumps(view, separators=(",", ":")).replace("<", "\\u003c")
    with create_private(path) as out:
        out.write(template.replace("/*CAPTURE*/", payload))
    print(f"\nReport  {path.resolve()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    mapping = commands.add_parser(
        "library-map",
        help="recover precompiled constructor sites offline (Linux x86-64/arm64 or macOS arm64)",
    )
    mapping.add_argument(
        "provider",
        type=Path,
        help="provider.json beside library.o, library.ll and library.cpk",
    )
    mapping.add_argument("-o", "--output", type=Path, required=True)

    app = commands.add_parser(
        "application-map",
        help="name allocations in an existing native executable without changing it",
    )
    app.add_argument("ir", type=Path, help="original Stage 3 application LLVM text")
    app.add_argument("--executable", type=Path, required=True)
    app.add_argument(
        "-o", "--output", type=Path, help="default <executable>.ctors.json"
    )

    def constructor_options(command, replay=True):
        command.add_argument(
            "--application-map",
            type=Path,
            help="offline application names (default <executable>.ctors.json if present)",
        )
        command.add_argument(
            "--library-map",
            type=Path,
            help="offline constructor map for the linked library",
        )
        command.add_argument(
            "--library",
            type=Path,
            help="linked object (default <executable>.library.o)",
        )
        if replay:
            command.add_argument(
                "--executable",
                type=Path,
                help="original executable for constructor symbolization",
            )

    probe = commands.add_parser(
        "instrument",
        help="link a separate executable from native Stage 3 IR with Cinch ownership counters",
    )
    probe.add_argument("ir", type=Path)
    probe.add_argument(
        "--source", type=Path, help="matching Main source for definition lines"
    )
    probe.add_argument(
        "--library", type=Path, help="base object, defaults to PREFIX.library.o"
    )
    probe.add_argument(
        "--runtime",
        type=Path,
        default=Path(__file__).resolve().parents[1]
        / "seed/runtime/target/release/libcinchruntime.a",
    )
    modes = probe.add_mutually_exclusive_group()
    modes.add_argument(
        "--constructors-only",
        action="store_true",
        help="name heap allocations without ownership counters",
    )
    modes.add_argument(
        "--reuse-only",
        action="store_true",
        help="only count guarded reuse and copy-on-write decisions",
    )
    probe.add_argument(
        "--no-constructor-names",
        action="store_true",
        help="omit the offline application map",
    )
    probe.add_argument("-o", "--output", type=Path, required=True)
    run = commands.add_parser(
        "record", help="run a native executable into a new directory"
    )
    constructor_options(run, replay=False)
    run.add_argument("-o", "--directory", type=Path, required=True)
    run.add_argument(
        "--rate", type=int, default=250, help="CPU sample rate in Hz (default 250)"
    )
    run.add_argument(
        "--heap", default="off", help="off, exact, or estimated bytes per sample"
    )
    run.add_argument(
        "--flight", action="store_true", help="use rotating scheduler history"
    )
    run.add_argument(
        "--events", type=int, help="flight history capacity per worker (default 8192)"
    )
    run.add_argument(
        "--trigger-ms",
        type=int,
        default=0,
        help="seal history on a late timer or scheduling delay",
    )
    run.add_argument(
        "--trigger-bytes",
        type=int,
        default=0,
        help="seal history above a live heap threshold",
    )
    for verb in ["snapshot", "unpack"]:
        sub = commands.add_parser(verb)
        if verb == "unpack":
            constructor_options(sub)
        sub.add_argument("source", type=Path)
        sub.add_argument("-o", "--output", type=Path, required=True)
    mode = run.add_mutually_exclusive_group()
    mode.add_argument("--runtime-only", action="store_true", help="skip Samply")
    mode.add_argument(
        "--cpu-only", action="store_true", help="keep all runtime hooks disabled"
    )
    run.add_argument("command", nargs=argparse.REMAINDER)
    for verb in ["summary", "report", "diff"]:
        sub = commands.add_parser(verb)
        if verb != "diff":
            constructor_options(sub)
        if verb == "diff":
            sub.add_argument("baseline", type=Path)
            sub.add_argument(
                "-o",
                "--output",
                type=Path,
                help="write an interactive differential flame graph",
            )
        sub.add_argument("directory", type=Path)
        if verb == "report":
            sub.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    if args.action == "application-map":
        path = args.output or cinch_library.sidecar(args.executable.resolve())
        if path.exists():
            raise ValueError(f"{path} already exists")
        cinch_library.write_map(
            path, cinch_library.application(args.ir.read_text(), args.executable)
        )
        return
    if args.action == "library-map":
        if args.output.exists():
            raise ValueError(f"{args.output} already exists")
        cinch_library.write_map(
            args.output, cinch_library.build(args.provider.resolve())
        )
        return
    if args.action == "instrument":
        if args.constructors_only and args.no_constructor_names:
            probe.error("--constructors-only requires constructor names")
        return cinch_ownership.build(args)
    if args.action == "record":
        return record(args)
    if args.action == "snapshot":
        return snapshot(args.source, args.output)
    library = (
        constructor_lookup(args, args.executable) if args.action != "diff" else None
    )
    if args.action == "unpack":
        return unpack(args.source, args.output, library=library)
    profile, spans, _ = load(args.directory)
    if library:
        cinch_constructors.annotate(profile, library)
    view = cinch_ownership.attach(analyze(profile, spans), args.directory)
    if args.action == "report":
        report(view, args.output)
    else:
        baseline = (
            cinch_ownership.attach(analyze(*load(args.baseline)[:2]), args.baseline)
            if args.action == "diff"
            else None
        )
        if baseline:
            for note in baseline["notes"]:
                print("Baseline  " + note)
            for fn, op, a, b in cinch_ownership.changes(baseline, view)[:20]:
                print(f"  {fn} · {op}   {a:,} → {b:,} ({b - a:+,})")
        summary(view, baseline)
        if baseline and args.output:
            delta = differential(baseline, view)
            delta["ownershipChanges"] = cinch_ownership.changes(baseline, view)
            report(delta, args.output)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (
        OSError,
        ValueError,
        KeyError,
        IndexError,
        subprocess.CalledProcessError,
    ) as error:
        sys.exit(f"cinch-profile: {error}")
