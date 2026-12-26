"""Translate local Samply captures into Cinch's OpenTelemetry Profiles dictionary."""

import bisect
import json
import re
import shutil
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

from cinch_flight import attrs, intervals


class TaskIndex:
    def __init__(self, spans, links):
        by_id = {
            (link["traceId"], link["spanId"]): i for i, link in enumerate(links) if i
        }
        self.runs = defaultdict(list)
        if spans and int(attrs(spans[0]).get("cinch.runtime.dropped_worker_events", 0)):
            # An unrecorded migration can make a retained interval look longer.
            return
        for span in spans:
            link = by_id[span["traceId"], span["spanId"]]
            for start, end, state, tid in intervals(span):
                if tid and state == "running":
                    self.runs[str(tid)].append((start, end, link))
        for runs in self.runs.values():
            runs.sort()
            # Inconsistent ownership is evidence of a bad clock or trace.
            if any(runs[i - 1][1] > runs[i][0] for i in range(1, len(runs))):
                runs.clear()

    def lookup(self, tid, previous, now):
        runs = self.runs.get(str(tid), [])
        if previous is None or now <= previous:
            return 0
        # Leave a margin for the two recorders' independent epoch anchors.
        i = bisect.bisect_right(runs, (previous - 100_000, float("inf")))
        return runs[i - 1][2] if i and now + 100_000 <= runs[i - 1][1] else 0


def tail_targets(lines, base):
    """Recognize only single-branch Cinch entry thunks, never nearest symbol."""
    targets = {}
    name = None
    for line in lines:
        if line.endswith(":\n"):
            name = line[1:-2] if line.startswith("_cinch.typed.m.") else None
        elif name:
            match = re.fullmatch(r"[0-9a-f]+\s+b\s+0x([0-9a-f]+)\s*", line)
            if match:
                target = int(match[1], 16) - base
                targets[target] = name if target not in targets else None
            name = None
    return targets


def tail_names(executable):
    if sys.platform != "darwin" or not shutil.which("otool"):
        return {}
    header = subprocess.run(
        ["otool", "-l", executable], capture_output=True, text=True, check=False
    )
    text = re.search(r"segname __TEXT\s+vmaddr (0x[0-9a-f]+)", header.stdout)
    if not text:
        return {}
    with subprocess.Popen(
        ["otool", "-tv", executable],
        stdout=subprocess.PIPE,
        text=True,
        errors="replace",
    ) as proc:
        names = tail_targets(proc.stdout, int(text[1], 16))
    return names if proc.returncode == 0 else {}


class Symbols:
    def __init__(self, dictionary, native, sidecar, executable):
        self.d = dictionary
        self.ids = defaultdict(dict)
        self.strings = {s: i for i, s in enumerate(dictionary["stringTable"])}
        self.libs = native["libs"]
        self.symbols = {}
        self.names = sidecar.get("string_table", [])
        for lib in sidecar.get("data", []):
            if lib.get("code_id"):
                self.symbols[lib["code_id"]] = (
                    dict(lib["known_addresses"]),
                    lib["symbol_table"],
                )
        self.executable = executable
        self.tails = None
        self.frames = {}

    def intern(self, table, key, item):
        ids = self.ids[table]
        if key not in ids:
            ids[key] = len(self.d[table])
            self.d[table].append(item)
        return ids[key]

    def string(self, value):
        if value not in self.strings:
            self.strings[value] = len(self.d["stringTable"])
            self.d["stringTable"].append(value)
        return self.strings[value]

    def attribute(self, key, value, kind="stringValue"):
        return self.intern(
            "attributeTable",
            (key, value, kind),
            {"keyStrindex": self.string(key), "value": {kind: str(value)}},
        )

    def location(self, thread, frame):
        frames, funcs = thread["frameTable"], thread["funcTable"]
        func, rva = frames["func"][frame], frames["address"][frame]
        resource = funcs["resource"][func]
        lib_id = thread["resourceTable"]["lib"][resource] if resource >= 0 else None
        lib = self.libs[lib_id] if lib_id is not None and lib_id >= 0 else {}
        fallback = thread["stringArray"][funcs["name"][func]]
        key = (lib_id, rva, fallback)
        if key in self.frames:
            return self.frames[key]
        addresses, table = self.symbols.get(lib.get("codeId"), ({}, []))
        sym = table[addresses[rva]] if rva in addresses else {}
        name = self.names[sym["symbol"]] if sym else fallback
        if (
            re.fullmatch(r"fun_[0-9a-f]+", name)
            and self.executable
            and Path(lib.get("path", "")).resolve() == self.executable
        ):
            if self.tails is None:
                self.tails = tail_names(self.executable)
            target = self.tails.get(sym.get("rva"))
            if target:
                name = target + " [tail]"
        lines = []
        for source in sym.get("frames") or [{}]:
            label = (
                self.names[source["function"]]
                if source.get("function") is not None
                else name
            )
            file = self.names[source["file"]] if source.get("file") is not None else ""
            fn = self.intern(
                "functionTable",
                (lib_id, label, file),
                {
                    "nameStrindex": self.string(label),
                    "filenameStrindex": self.string(file),
                },
            )
            lines.append({"functionIndex": fn, "line": str(source.get("line") or 0)})
        # Firefox stores relative addresses. Never invent loader addresses.
        tags = []
        for tag, value in [
            ("cinch.module", lib.get("name")),
            ("cinch.code_id", lib.get("codeId")),
            ("cinch.rva", hex(rva) if rva >= 0 else None),
        ]:
            if value:
                tags.append(self.attribute(tag, value))
        result = self.intern(
            "locationTable", key, {"lines": lines, "attributeIndices": tags}
        )
        self.frames[key] = result
        return result

    def stack(self, thread, idx):
        if idx is None:
            return 0
        table = thread["stackTable"]
        locations = []
        while idx is not None:
            locations.append(self.location(thread, table["frame"][idx]))
            parent = table["prefix"][idx]
            if parent is not None and not 0 <= parent < idx:
                raise ValueError("invalid native stack prefix")
            idx = parent
        return self.intern(
            "stackTable", tuple(locations), {"locationIndices": locations}
        )


def add_cpu(profile, spans, directory, executable):
    raw = json.loads((directory / "native.json").read_bytes())
    sidecar = directory / "native.syms.json"
    symbols = Symbols(
        profile["dictionary"],
        raw,
        json.loads(sidecar.read_bytes()) if sidecar.exists() else {},
        executable,
    )
    meta = raw["meta"]
    units = meta["sampleUnits"]
    if units["time"] != "ms" or units["threadCPUDelta"] not in ("µs", "us", "ns"):
        raise ValueError(f"unsupported sample units {units}")
    scale = 1 if units["threadCPUDelta"] == "ns" else 1000
    epoch = round(meta["startTime"] * 1_000_000)
    resource = profile["resourceProfiles"][0]
    pid = str(attrs(resource["resource"])["process.pid"])
    index = TaskIndex(spans, profile["dictionary"]["linkTable"])
    if spans:
        start = int(spans[0]["startTimeUnixNano"])
        end = int(spans[0]["endTimeUnixNano"])
    else:
        # The sampler epoch includes setup before the target even exists.
        process = raw["threads"][0]
        start = epoch + round((process.get("processStartupTime") or 0) * 1_000_000)
        shutdown = process.get("processShutdownTime")
        end = epoch + round(shutdown * 1_000_000) if shutdown is not None else None
        if end is not None and end < start:
            raise ValueError("invalid native process window")
    last = start
    groups = {}
    matched = False
    for thread in raw["threads"]:
        if str(thread["pid"]) != pid:
            continue
        matched = True
        tid = thread["tid"]
        attr = symbols.attribute("thread.id", tid, "intValue")
        samples = thread["samples"]
        previous = None
        stacks = {}
        for i, relative in enumerate(samples["time"]):
            now = epoch + round(relative * 1_000_000)
            prev, previous = previous, now
            delta = round((samples["threadCPUDelta"][i] or 0) * scale)
            if delta <= 0 or now < start or (end is not None and now > end):
                continue
            last = max(last, now)
            link = index.lookup(tid, prev, now)
            idx = samples["stack"][i]
            if idx not in stacks:
                stacks[idx] = symbols.stack(thread, idx)
            stack = stacks[idx]
            sample = groups.setdefault(
                (stack, link, attr),
                {
                    "stackIndex": stack,
                    "linkIndex": link,
                    "attributeIndices": [attr],
                    "timestampsUnixNano": [],
                    "values": [],
                },
            )
            sample["timestampsUnixNano"].append(str(now))
            sample["values"].append(str(delta))
    if not matched:
        raise ValueError("runtime process missing from native capture")
    ty = {
        "typeStrindex": symbols.string("cpu"),
        "unitStrindex": symbols.string("nanoseconds"),
    }
    resource["scopeProfiles"].append(
        {
            "scope": {"name": "cinch.samply"},
            "profiles": [
                {
                    "sampleType": ty,
                    "timeUnixNano": str(start),
                    "durationNano": str((end or last) - start + 1),
                    "periodType": ty,
                    "period": str(round(meta["interval"] * 1_000_000)),
                    "samples": list(groups.values()),
                }
            ],
        }
    )


def cpu_only(directory):
    raw = json.loads((directory / "native.json").read_bytes())
    first = raw["threads"][0]
    resource = {
        "attributes": [{"key": "process.pid", "value": {"intValue": str(first["pid"])}}]
    }
    d = {
        name + "Table": [{}]
        for name in ("function", "location", "attribute", "stack", "mapping")
    }
    d["stringTable"] = [""]
    d["linkTable"] = [{"traceId": "0" * 32, "spanId": "0" * 16}]
    return {
        "resourceProfiles": [{"resource": resource, "scopeProfiles": []}],
        "dictionary": d,
    }
