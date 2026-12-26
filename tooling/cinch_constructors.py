"""Preserve checked constructor identities in native allocation stacks.

A comment binds the constructor to the *result* word in one LLVM function.
Follow the ptrtoint back to its allocator. Never join by tag, source order,
nearby allocation, or the name of the outer function.
"""

import re

MARK = re.compile(r'  ; cinch\.ctor (%[\w.]+) ([^\s"\\]+)$')
WORD = re.compile(r"  (%[\w.]+) = ptrtoint ptr (%[\w.]+) to i64\b")
CALL = re.compile(
    r"  (%[\w.]+) = call ptr @(cinch\.typed\.alloc\.ctor(?:\.\d+)?|cinch_alloc_ctor_desc)\("
)
# Decode legacy captures from the former named-allocator build.
FRAME = re.compile(r"cinch\.profile\.ctor\.\d+\.(\S+)")
ATTRIBUTE = "cinch.heap.constructor_name"


def display(symbol):
    """Decode nominal.cinch's UTF-8 byte escapes after removing the linkage prefix."""
    prefix, _, body = symbol.partition(".")
    if prefix not in ("m", "o", "i") or not body:
        return symbol
    try:
        raw = re.sub(
            rb"\$([0-9a-f]{2})", lambda m: bytes([int(m[1], 16)]), body.encode()
        )
        return raw.decode()
    except UnicodeDecodeError:
        return symbol


def bindings(lines):
    """Return original line numbers for allocations and their reuse guards."""
    found = {}
    if not any("  ; cinch.ctor " in line for line in lines):
        return found
    calls, pointers, misses, block = {}, {}, {}, ""
    for i, line in enumerate(lines, 1):
        if line == "}" or line.startswith("define "):
            calls, pointers, misses, block = {}, {}, {}, ""
        elif line.endswith(":"):
            block = line[:-1]
        elif m := re.match(
            r"  br i1 %[\w.]+, label %reuse\w+, label %(reusemiss\d+|allocate\d+)\b",
            line,
        ):
            misses[m[1]] = i
        elif m := CALL.match(line):
            calls[m[1]] = (i, misses.get(block))
        elif m := WORD.match(line):
            pointers[m[1]] = m[2]
        elif m := MARK.match(line):
            pointer = pointers.get(m[1])
            if pointer in calls:
                for index in calls[pointer]:
                    if index:
                        found[index] = m[2]
    return found


def annotate(profile, library=None):
    """Intern names once at conversion, including on raw flight journals."""
    d = profile["dictionary"]
    strings = d["stringTable"]
    if ATTRIBUTE in strings and library is None:
        return False
    functions = d["functionTable"]
    markers = {}
    for i, f in enumerate(functions):
        if m := FRAME.fullmatch(strings[f.get("nameStrindex", 0)]):
            markers[i] = display(m[1])
    if not markers and library is None:
        return False
    by_stack = {}
    for i, stack in enumerate(d["stackTable"]):
        anchor = None
        pcs = []
        for loc in stack.get("locationIndices", []):
            location = d["locationTable"][loc]
            lines = location.get("lines", [])
            marker = next(
                (
                    markers[line["functionIndex"]]
                    for line in lines
                    if line.get("functionIndex") in markers
                ),
                None,
            )
            if marker:
                by_stack[i] = marker
                break
            if library is None:
                continue
            index = lines[0].get("functionIndex") if len(lines) == 1 else None
            if not location.get("address"):
                break
            label = (
                strings[functions[index].get("nameStrindex", 0)]
                if index is not None
                else ""
            )
            pc = int(location["address"])
            pcs.append(pc)
            if anchor:
                by_stack[i] = library.resolve(*anchor, label, pc)
                break
            if label.startswith("cinch_alloc_ctor"):
                anchor = label, pc
        else:
            if library and not anchor and pcs:
                by_stack[i] = library.resolve_raw(pcs)
    table = d["attributeTable"]
    ids = {}
    changed = False
    for group in profile["resourceProfiles"]:
        for scope in group["scopeProfiles"]:
            for series in scope["profiles"]:
                if strings[series["sampleType"]["typeStrindex"]] not in (
                    "allocated_space",
                    "inuse_space",
                ):
                    continue
                for sample in series["samples"]:
                    name = by_stack.get(sample["stackIndex"])
                    if not name:
                        continue
                    indices = sample.get("attributeIndices", [])
                    fields = {
                        strings[table[i]["keyStrindex"]]: table[i]["value"]
                        for i in indices
                    }
                    if (
                        ATTRIBUTE in fields
                        or fields.get("cinch.heap.kind", {}).get("stringValue")
                        != "ctor"
                    ):
                        continue
                    if isinstance(name, dict):
                        size = fields.get("cinch.heap.block_bytes", {}).get("intValue")
                        tag = fields.get("cinch.heap.constructor_tag", {}).get(
                            "intValue"
                        )
                        if size is None or tag is None:
                            continue
                        name = name.get((int(size), int(tag)))
                        if not name:
                            continue
                    if not ids:
                        if ATTRIBUTE not in strings:
                            strings.append(ATTRIBUTE)
                        key = strings.index(ATTRIBUTE)
                        ids.update(
                            {
                                a["value"]["stringValue"]: i
                                for i, a in enumerate(table)
                                if a.get("keyStrindex") == key
                            }
                        )
                    if name not in ids:
                        ids[name] = len(table)
                        table.append(
                            {"keyStrindex": key, "value": {"stringValue": name}}
                        )
                    changed = True
                    sample["attributeIndices"] = [*indices, ids[name]]
    return changed
