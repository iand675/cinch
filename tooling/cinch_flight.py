"""Decode the runtime's bounded per-worker journals. No symbolizer or server required."""

import json
from collections import defaultdict

import cinch_constructors

UNRECORDED = (1 << 64) - 1
SPAWN = {"cinch.task", "cinch.race", "cinch.background", "cinch.timeout"}
PARK = {
    "park",
    "sleep",
    "join",
    "mutex",
    "mvar",
    "channel",
    "stm",
    "race",
    "background",
    "timeout",
    "blocking",
}
READY = {"wake", "timer_ready", "ready", "enqueue"}


def attrs(item):
    return {
        a["key"]: next(iter(a["value"].values())) for a in item.get("attributes", [])
    }


def attr(key, value):
    kind = "intValue" if isinstance(value, int) else "stringValue"
    return {"key": key, "value": {kind: str(value)}}


def intervals(span):
    """Split only observed transitions. Never infer a wake from a timeout request."""
    start = int(span["startTimeUnixNano"])
    meta = attrs(span)
    tid = meta.get("thread.id")
    state = (
        "unknown" if "cinch.partial_start" in meta else "running" if tid else "queued"
    )
    if state == "queued" and any(
        e["name"] == "cinch.task.enqueue" for e in span["events"]
    ):
        state = "creating"
    deadline = None
    for event in span["events"]:
        name = event["name"].removeprefix("cinch.task.")
        fields = attrs(event)
        end = int(event["timeUnixNano"])
        if name == "deadline":
            deadline = int(fields["cinch.deadline_unix_ns"])
            continue
        if name == "yield_ready":
            next_state = "queued"
        elif name == "yield_dispatch":
            next_state = "running"
        elif name in READY:
            # A stored wake token outside a wait does not suspend a running task.
            if state == "running":
                continue
            if (
                name == "timer_ready"
                and deadline is not None
                and start <= deadline < end
            ):
                yield start, deadline, state, tid
                start, state = deadline, "timer late"
            next_state = "queued"
        elif name == "dispatch":
            next_state = "dispatch"
        elif name in ("start", "resume"):
            next_state = "running"
        elif name in ("park", "park_timeout", "yield"):
            next_state = fields.get("cinch.wait.reason", name)
        else:
            continue
        if end > start:
            yield start, end, state, tid
        start, state, deadline = end, next_state, None
        tid = fields.get("thread.id") if state in ("running", "dispatch") else None
    if span["droppedEventsCount"]:
        state, tid = "unknown", None
    end = int(span["endTimeUnixNano"])
    if end > start:
        yield start, end, state, tid


def span_id(trace, task):
    # Stable across the incident and exit windows even if their prefixes differ.
    return f"{(int(trace[-16:], 16) + task) % ((1 << 64) - 1) + 1:016x}"


def decode(path):
    raw = json.loads(path.read_bytes())
    if raw["version"] != 1:
        raise ValueError("unsupported Cinch flight recording")
    trace = raw["traceId"]
    base = raw["start"]
    # A worker may have wrapped while another worker was asleep. Intersect
    # their retained windows so we never join events across an unknown gap.
    cutoff = max(
        (
            lane["events"][0][0]
            for lane in raw["lanes"]
            if lane["overwritten"] and lane["events"]
        ),
        default=0,
    )
    events = []
    overwritten = 0
    for lane in raw["lanes"]:
        overwritten += lane["overwritten"]
        for ns, task, name, arg in lane["events"]:
            if ns >= cutoff:
                events.append((ns, task, name, arg, lane["tid"]))
    events.sort(key=lambda e: e[0])
    if not events:
        raise ValueError("empty flight recording")
    start = base + events[0][0]
    end = base + max(events[-1][0], raw.get("cut", 0))
    births = {
        task: (ns, name, parent, tid)
        for ns, task, name, parent, tid in events
        if name in SPAWN or name == "main"
    }
    worker = {"idle", "active"}
    # An untracked thread has no task. Its sentinel would wrap to the
    # main span ID and turn unrelated wakes into edges from main.
    ids = {task for _, task, name, _, _ in events if name not in worker} | {0}
    ids.discard(UNRECORDED)
    by_task = {}
    for task in sorted(ids):
        span = {
            "traceId": trace,
            "spanId": span_id(trace, task),
            "name": "cinch.main" if task == 0 else "cinch.task",
            "kind": 1,
            "flags": 1,
            "attributes": [attr("cinch.task.id", task)],
            "events": [],
            "droppedEventsCount": 0,
            "startTimeUnixNano": str(start),
            "endTimeUnixNano": str(end),
        }
        if task in births:
            ns, name, parent, tid = births[task]
            if task == 0:
                if tid:
                    span["attributes"].append(attr("thread.id", tid))
            else:
                span["name"] = name
                span["startTimeUnixNano"] = str(base + ns)
                if parent in ids:
                    span["parentSpanId"] = span_id(trace, parent)
        else:
            span["attributes"].append(attr("cinch.partial_start", 1))
        by_task[task] = span
    root = by_task[0]
    root["attributes"].extend(
        [
            attr("cinch.flight.reason", raw["reason"]),
            attr("cinch.flight.overwritten", overwritten),
            attr("cinch.runtime.dropped_worker_events", raw["lost"]),
        ]
    )
    finished = set()
    for ns, task, name, arg, tid in events:
        if name in SPAWN or name == "main":
            continue
        if name in worker:
            task = 0
        elif task == UNRECORDED:
            continue
        span = by_task[task]
        stamp = str(base + ns)
        if name in ("finish", "exit"):
            if arg:
                span["status"] = {"code": 2}
            finished.add(task)
            if task:
                span["endTimeUnixNano"] = stamp
            continue
        if task in finished and task:
            continue
        fields = [attr("thread.id", tid)] if tid else []
        if name in PARK:
            fields.append(attr("cinch.wait.reason", name))
            name = "park"
        elif name == "wake" and arg in ids:
            fields.append(attr("cinch.waker.span_id", span_id(trace, arg)))
        elif name in ("deadline", "timer"):
            fields.append(attr("cinch.deadline_unix_ns", base + arg))
            if name == "timer":
                name = "timer_ready"
        elif name in ("dispatch", "yield_dispatch", "steal", "idle", "active"):
            fields.append(
                attr(
                    "cinch.stolen_from" if name == "steal" else "cinch.worker.slot", arg
                )
            )
        elif name == "handoff":
            name = "ready"
        elif name == "cancel":
            name = "cancel_requested"
        prefix = "cinch.worker." if name in worker else "cinch.task."
        span["events"].append(
            {"name": prefix + name, "timeUnixNano": stamp, "attributes": fields}
        )
    for task in ids - finished:
        by_task[task]["attributes"].append(attr("cinch.partial_end", 1))
    spans = list(by_task.values())
    resource = {
        "attributes": [
            attr("service.name", raw["service"]),
            attr("process.pid", raw["pid"]),
        ]
    }
    traces = {
        "resourceSpans": [
            {
                "resource": resource,
                "scopeSpans": [{"scope": {"name": "cinch.runtime"}, "spans": spans}],
            }
        ]
    }
    profile = schedule_profile(spans, resource, trace, start, end)
    if "heap" in raw:
        heap_profiles(raw["heap"], base, start, end, profile, spans)
    cinch_constructors.annotate(profile)
    return profile, traces


def schedule_profile(spans, resource, trace, start, end):
    """Produce linked OTel duration series without fabricating call stacks."""
    d = {
        name + "Table": [{}]
        for name in ("function", "location", "attribute", "stack", "mapping")
    }
    d["stringTable"] = ["", "cinch.scheduler", "nanoseconds", "cinch.wait.reason"]
    d["linkTable"] = [{"traceId": "0" * 32, "spanId": "0" * 16}]
    reasons = {}
    samples = []
    for span in spans:
        link = len(d["linkTable"])
        d["linkTable"].append({"traceId": trace, "spanId": span["spanId"]})
        groups = {}
        for a, b, state, _ in intervals(span):
            if state in ("running", "unknown", "dispatch", "creating") or a == b:
                continue
            if state not in reasons:
                reasons[state] = len(d["attributeTable"])
                d["attributeTable"].append(
                    {"keyStrindex": 3, "value": {"stringValue": state}}
                )
            group = groups.setdefault(
                state,
                {
                    "attributeIndices": [reasons[state]],
                    "stackIndex": 0,
                    "linkIndex": link,
                    "values": [],
                    "timestampsUnixNano": [],
                },
            )
            group["values"].append(str(b - a))
            group["timestampsUnixNano"].append(str(a))
        samples.extend(groups.values())
    profile = {
        "sampleType": {"typeStrindex": 1, "unitStrindex": 2},
        "timeUnixNano": str(start),
        "durationNano": str(end - start + 1),
        "samples": samples,
    }
    return {
        "resourceProfiles": [
            {
                "resource": resource,
                "scopeProfiles": [
                    {"scope": {"name": "cinch.runtime"}, "profiles": [profile]}
                ],
            }
        ],
        "dictionary": d,
    }


def scheduling(spans, tasks, epoch):
    """Identify delayed transitions, causal wakes, and observed worker occupancy."""
    workers = defaultdict(list)
    idle = {}
    delays = []
    wakeups = []
    index = {s["spanId"]: i for i, s in enumerate(spans)}
    steals = 0
    for i, (span, task) in enumerate(zip(spans, tasks)):
        completed = {}
        for event in span["events"]:
            name = event["name"].removeprefix("cinch.task.")
            if name in ("dispatch", "yield_dispatch", "start", "resume", "timer_ready"):
                key = "timer late" if name == "timer_ready" else "queued"
                completed[key, int(event["timeUnixNano"]) - epoch] = attrs(event).get(
                    "thread.id"
                )
        for a, b, state, tid in task["states"]:
            if tid and state == "running":
                workers[tid].append([a, b, i])
            if (state, b) in completed and b > a:
                delays.append(
                    {
                        "task": i,
                        "start": a,
                        "end": b,
                        "kind": state,
                        "thread": completed[state, b],
                    }
                )
        for event in span["events"]:
            when = int(event["timeUnixNano"]) - epoch
            fields = attrs(event)
            tid = fields.get("thread.id")
            if event["name"] == "cinch.worker.idle":
                idle[tid] = when
            elif event["name"] == "cinch.worker.active" and tid in idle:
                workers[tid].append([idle.pop(tid), when, -1])
            elif event["name"] == "cinch.task.steal":
                steals += 1
            elif (
                event["name"] == "cinch.task.wake"
                and fields.get("cinch.waker.span_id") in index
            ):
                wakeups.append([when, index[fields["cinch.waker.span_id"]], i])
    if spans:
        end = int(spans[0]["endTimeUnixNano"]) - epoch
        for tid, when in idle.items():
            if when < end:
                workers[tid].append([when, end, -1])
    # Bound scan work for captures with millions of small intervals.
    waits = sorted(d["end"] - d["start"] for d in delays if d["kind"] == "queued")
    queue = {"count": len(waits)}
    if waits:
        queue.update(
            p50=waits[(len(waits) - 1) // 2], p99=waits[(99 * len(waits) - 1) // 100]
        )
    delays.sort(key=lambda d: d["start"] - d["end"])
    for delay in delays[:10]:
        # Only the servicing thread is evidence. A busy peer could have
        # been running completely unrelated work in parallel.
        overlap, owner = 0, None
        for a, b, i in workers.get(delay["thread"], []):
            if i < 0 or i == delay["task"]:
                continue
            duration = min(b, delay["end"]) - max(a, delay["start"])
            if duration > overlap:
                overlap, owner = duration, i
        delay.update(overlap=overlap, owner=owner)
    return {
        "queue": queue,
        "workers": {k: sorted(v) for k, v in workers.items() if k},
        "delays": delays[:10],
        "wakes": sorted(wakeups),
        "steals": steals,
    }


def heap_profiles(heap, base, start, end, profile, spans):
    """Project sampled lifetimes onto the common retained window."""
    d = profile["dictionary"]
    out = profile["resourceProfiles"][0]["scopeProfiles"][0]["profiles"]
    links = {int(attrs(span)["cinch.task.id"]): i + 1 for i, span in enumerate(spans)}
    root = spans[0]["attributes"]
    lost, pruned = heap["lost"], heap["pruned"]
    root.append(attr("cinch.runtime.dropped_lifetimes", lost))
    if pruned:
        root.append(attr("cinch.heap.pruned_before_ns", base + pruned))
    begin = max(start, base + pruned + 1 if pruned else start)
    if begin > end:
        return
    strings, stacks, locations, attributes = {}, {}, {}, {}

    def string(value):
        if value not in strings:
            strings[value] = len(d["stringTable"])
            d["stringTable"].append(value)
        return strings[value]

    def field(key, value):
        k = (key, value)
        if k not in attributes:
            attributes[k] = len(d["attributeTable"])
            d["attributeTable"].append(
                {"keyStrindex": string(key), "value": attr(key, value)["value"]}
            )
        return attributes[k]

    def stack(pcs):
        if not pcs:
            return 0
        key = tuple(pcs)
        if key not in stacks:
            for pc in pcs:
                if pc in locations:
                    continue
                loc = {"address": str(pc)}
                label = heap["symbols"].get(str(pc))
                if label:
                    loc["lines"] = [{"functionIndex": len(d["functionTable"])}]
                    d["functionTable"].append({"nameStrindex": string(label)})
                locations[pc] = len(d["locationTable"])
                d["locationTable"].append(loc)
            stacks[key] = len(d["stackTable"])
            d["stackTable"].append({"locationIndices": [locations[p] for p in pcs]})
        return stacks[key]

    def signal(name, when):
        result = {
            "sampleType": {
                "typeStrindex": string(name),
                "unitStrindex": string("bytes"),
            },
            "timeUnixNano": str(when),
            "durationNano": str(end - when + 1),
            "periodType": {
                "typeStrindex": string("allocated_bytes"),
                "unitStrindex": string("bytes"),
            },
            "period": str(heap["period"]),
            "samples": [],
        }
        out.append(result)
        return result

    allocations = signal("allocated_space", begin)
    live = None
    if not lost:
        live = signal("inuse_space", end)
        live["attributeIndices"] = [field("cinch.heap.snapshot", "live")]
    for task, born, freed, weight, frames, *shape in sorted(
        heap["blocks"], key=lambda row: row[1]
    ):
        born += base
        if born > end or (freed and base + freed < begin):
            continue
        sample = {
            "linkIndex": links.get(task, 0),
            "stackIndex": stack(frames),
            "values": [str(weight)],
        }
        # Earlier journals contain only the first five fields.
        info = []
        if shape:
            kind, size, tag = shape
            info = [
                field("cinch.heap.kind", kind),
                field("cinch.heap.block_bytes", size),
            ]
            if tag is not None:
                info.append(field("cinch.heap.constructor_tag", tag))
        if born >= begin:
            tags = info + (
                [field("cinch.heap.free_unix_ns", base + freed)] if freed else []
            )
            allocations["samples"].append(
                {**sample, "timestampsUnixNano": [str(born)], "attributeIndices": tags}
            )
        if not freed and live is not None:
            live["samples"].append(
                {
                    **sample,
                    "timestampsUnixNano": [str(end)],
                    "attributeIndices": info + [field("cinch.heap.age_ns", end - born)],
                }
            )
