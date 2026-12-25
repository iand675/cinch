"""Offline allocation attribution and stack comparisons. No code on the allocation path."""

import re
from collections import Counter

from cinch_constructors import ATTRIBUTE


class Allocations:
    def __init__(self, stacks):
        self.stacks = stacks
        self.indices = {}
        self.native = {}
        self.blocks = []
        self.churn = []
        self.lifetimes = []
        self.ctor_bytes = 0
        self.named_bytes = 0

    def shape(self, stack, fields):
        kind = fields.get("cinch.heap.kind")
        size = int(fields.get("cinch.heap.block_bytes", 0))
        if not kind or size <= 0:
            return stack
        tag = fields.get("cinch.heap.constructor_tag")
        name = fields.get(ATTRIBUTE, kind) if kind == "ctor" else kind
        label = name + (f" #{tag}" if tag is not None else "") + f" · {size:,} B"
        key = stack, label
        if key not in self.indices:
            frames = self.stacks[stack]
            # Keep raw stack IDs accessible even when hiding runtime scaffolding.
            application = [
                f
                for f in frames
                if f.startswith("Main.")
                or (
                    "." in f
                    and "::" not in f
                    and not f.startswith(("cinch.", "0x", "_"))
                )
            ]
            path = application or [
                f for f in frames if not f.startswith("cinchruntime::otel::")
            ]
            i = len(self.stacks)
            self.indices[key] = i
            self.stacks.append([label, *(path or frames)])
            self.native[i] = stack
        return self.indices[key]

    def observe(self, row, fields, epoch, tracked):
        t, weight, stack, task, _, _ = row
        size = int(fields.get("cinch.heap.block_bytes", 0))
        if fields.get("cinch.heap.kind") == "ctor":
            self.ctor_bytes += weight
            if fields.get(ATTRIBUTE):
                self.named_bytes += weight
        if size > 0:
            self.blocks.append([t, weight / size, *row[2:]])
        if tracked:
            freed = fields.get("cinch.heap.free_unix_ns")
            end = int(freed) - epoch if freed else None
            self.lifetimes.append([t, end, weight, task, stack])
            if end is not None and 0 <= end - t < 1_000_000:
                self.churn.append(row)

    def finish(self, signals, notes):
        alloc = signals.get("allocated_space")
        if not alloc or len(self.blocks) != len(alloc["rows"]):
            return
        if self.named_bytes:
            notes.append(
                f"Named {self.named_bytes:,} of {self.ctor_bytes:,} recorded constructor bytes. Other constructors keep their tags."
            )
        period = alloc["period"]
        signals["allocated_objects"] = {
            "unit": "blocks",
            "rows": sorted(self.blocks),
            "period": period,
        }
        if int(period or 1) > 1:
            notes.append(
                "Block counts are estimates, weighted by sampled bytes divided by block size."
            )
        if self.lifetimes:
            signals["churn"] = {
                "unit": "bytes",
                "rows": sorted(self.churn),
                "period": period,
            }


def differential(before, after):
    """Align full call paths by symbol. Keep removed stacks visible."""
    stacks, signals = [], {}
    notes = [
        "Whole runs. Width is the larger cost per path. Red means an increase, teal a decrease. Gray means unchanged."
    ]
    for name in (
        "allocated_space",
        "allocated_objects",
        "churn",
        "peak",
        "return",
        "live",
        "cpu",
        "cinch.park",
        "cinch.scheduler",
    ):
        if name not in before["signals"] or name not in after["signals"]:
            continue
        a, b = before["signals"][name], after["signals"][name]
        if (a["unit"], a["period"]) != (b["unit"], b["period"]):
            notes.append(f"Skipped {name} because units or sampling periods differ.")
            continue

        def aggregate(view, signal):
            paths = Counter()
            for _, value, index, _, reason, _ in view["signals"][signal]["rows"]:
                # Absolute PCs move across processes, even for the same binary.
                path = tuple(
                    "[unsymbolized]" if re.fullmatch(r"0x[0-9a-f]+", f) else f
                    for f in view["stacks"][index]
                )
                if reason:
                    path = ("wait · " + reason, *path)
                paths[path] += value
            return paths

        old, new = aggregate(before, name), aggregate(after, name)
        rows = []
        for path in sorted(old.keys() | new.keys()):
            rows.append(
                [
                    0,
                    max(old[path], new[path]),
                    len(stacks),
                    -1,
                    "",
                    None,
                    old[path],
                    new[path],
                ]
            )
            stacks.append(path)
        signals[name] = {"unit": a["unit"], "period": a["period"], "rows": rows}
    if not signals:
        raise ValueError("no signals with matching units and sampling periods")
    return {
        "service": before["service"] + " → " + after["service"],
        "comparison": True,
        "tasks": [],
        "schedule": {
            "workers": {},
            "queue": {"count": 0},
            "delays": [],
            "wakes": [],
            "steals": 0,
        },
        "duration": 1,
        "stacks": stacks,
        "signals": signals,
        "lifetimes": [],
        "notes": notes
        + [n if n in after["notes"] else "Before · " + n for n in before["notes"]]
        + ["After · " + n for n in after["notes"] if n not in before["notes"]],
    }
