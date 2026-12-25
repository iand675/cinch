"""Offline constructor maps for applications and ABI 10 providers.

Recover inlined calls with line tables in a throwaway compilation. Only
transfer sites from matching code. Never link the debug copy or change the
program's instructions, headers, stack capture or allocation fast path.
"""

import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from bisect import bisect_right
from functools import cached_property
from pathlib import Path

import cinch_constructors
from cinch_image import Image, library_image, merge_sections


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def contracts(package, root):
    bootstrap = Path(__file__).with_name("bootstrap.sh")
    subprocess.run(
        [bootstrap, "inspect-package", package, "editable", root],
        stdout=subprocess.DEVNULL,
        check=True,
    )
    tags = {}
    for path in root.rglob("*.cinchif"):
        for ty in json.loads(path.read_bytes())["exports"]["types"]:
            for ctor in ty.get("ctors", []):
                name, tag = ctor["symbol"], ctor["tag"]
                if tags.setdefault(name, tag) != tag:
                    raise ValueError(f"conflicting constructor tags for {name}")
    return tags


# Only the allocation returned by a checked constructor worker qualifies.
# A packed value, unpacked field or pointer-tagged sum has no such call.
WORKER = re.compile(r'^define i64 @"([^"]+)"\(')
ALLOC = re.compile(
    r"  (%\w+) = call ptr @cinch\.typed\.alloc\.ctor"
    r"(?:\.(8|16|24)\(i64 |\(i64 (\d+), i64 )(\d+)\)"
)


def shape(call):
    """Decode only inline ABI 10 layouts. The upper bits mark counted pointer slots."""
    size, field = int(call[2] or call[3]), int(call[4])
    tag = field & 255
    if (
        tag != 255
        and size % 8 == 0
        and 8 <= size <= 248
        and field < 1 << 24
        and (field >> 8) >> (size // 8) == 0
    ):
        return size + 8, tag, field


def application_sites(lines):
    """Bind lowered result words to allocation calls, including large descriptors."""
    descriptors = {}
    for line in lines:
        if desc := re.match(
            r"^(@cinch\.desc\.[\w.]+) = private unnamed_addr constant \[\d+ x i64\] \[i64 (\d+), i64 (\d+),",
            line,
        ):
            descriptors[desc[1]] = (int(desc[2]), int(desc[3]))
    sites = {}
    for i, symbol in cinch_constructors.bindings(lines).items():
        line = lines[i - 1]
        name = cinch_constructors.display(symbol)
        if call := ALLOC.match(line):
            if layout := shape(call):
                sites[i] = (name, *layout)
        elif call := re.search(
            r"call ptr @cinch_alloc_ctor_desc\(i64 (\d+), ptr (@[\w.]+)\)", line
        ):
            if call[2] not in descriptors:
                continue
            tag, words = descriptors[call[2]]
            if int(call[1]) == words * 8:
                sites[i] = (name, words * 8 + 16, tag, None)
    return sites


def worker(symbol, body, tags):
    name = re.sub(r"@[ROT]+$", "", symbol)
    if name not in tags:
        return
    matches = [(i, ALLOC.match(s)) for i, s in body if "call ptr " in s]
    if len(matches) != 1 or not matches[0][1]:
        return
    line, call = matches[0]
    layout = shape(call)
    if not layout or layout[1] != tags[name]:
        return
    result = re.fullmatch(r"  ret i64 (%\w+)\n", body[-1][1])
    if result and body[-2][1] == f"  {result[1]} = ptrtoint ptr {call[1]} to i64\n":
        return line, (name, *layout)


DEBUG = """!llvm.dbg.cu = !{!1010}
!llvm.module.flags = !{!1011,!1012}
!1010 = distinct !DICompileUnit(language: DW_LANG_C, file: !1013, producer: "cinch", isOptimized: true, runtimeVersion: 0, emissionKind: LineTablesOnly)
!1011 = !{i32 2, !"Dwarf Version", i32 4}
!1012 = !{i32 2, !"Debug Info Version", i32 3}
!1013 = !DIFile(filename: "ctors", directory: "/")
!1016 = !DISubroutineType(types: !1017)
!1017 = !{}
"""


def rebox_workers(symbol, body):
    """Match the two-way reboxing wrapper emitted for a register return."""
    if len(body) != 15 or '#cc"(' not in body[1][1]:
        return
    lines = [text.strip() for _, text in body]
    if not lines[1].startswith(f'%r = call {{ i8, i64 }} @"{symbol}#cc"('):
        return
    if lines[2:6] != [
        "%t0 = extractvalue { i8, i64 } %r, 0",
        "%t1 = extractvalue { i8, i64 } %r, 1",
        "%t2 = icmp eq i8 %t0, 0",
        "br i1 %t2, label %bb0, label %bb1",
    ]:
        return
    arms = []
    for i, label in enumerate((6, 9)):
        call = re.fullmatch(
            r'%t(\d+) = call i64 @"([^"]+)"\(i64 %t1\)', lines[label + 1]
        )
        if (
            not call
            or call[1] != str(i + 3)
            or lines[label] != f"bb{i}:"
            or lines[label + 2] != "br label %bb2"
        ):
            return
        arms.append(call[2])
    if lines[12:] == [
        "bb2:",
        "%t5 = phi i64 [ %t3, %bb0 ], [ %t4, %bb1 ]",
        "ret i64 %t5",
    ]:
        return arms


def project(source, output, tags):
    """Use IR line numbers as stable site IDs through LLVM inlining."""
    meta, sites, wrappers, workers = [DEBUG], {}, {}, {}
    body = []
    symbol = None
    n = 2000
    for i, s in enumerate(source, 1):
        if s.startswith(("!llvm.dbg.", "!llvm.module.flags")) or re.match(
            r"^!\d{4,} =", s
        ):
            raise ValueError("expected native Cinch IR without debug metadata")
        if s.startswith("define "):
            scope = n
            n += 2
            meta.append(
                f'!{scope} = distinct !DISubprogram(name: "f{scope}", scope: !1013, file: !1013, line: 1, type: !1016, scopeLine: 1, spFlags: DISPFlagDefinition | DISPFlagOptimized, unit: !1010)\n'
            )
            meta.append(f"!{scope + 1} = !DILocation(line: 1, scope: !{scope})\n")
            s = s.rstrip()[:-1] + f"!dbg !{scope} {{\n"
            symbol = m[1] if (m := WORKER.match(s)) else None
            body = []
        elif s.startswith("}"):
            if symbol and (site := worker(symbol, body, tags)):
                line, info = site
                workers[symbol] = sites[line] = info
            elif symbol and (arms := rebox_workers(symbol, body)):
                wrappers[symbol + "#cc"] = arms
            symbol = None
        else:
            if symbol:
                body.append((i, s))
            if " call " in s and not s.lstrip().startswith(";"):
                loc = scope + 1
                if (
                    "call ptr @cinch.typed.alloc.ctor" in s
                    or "call ptr @cinch_alloc_ctor_desc" in s
                ):
                    loc = n
                    n += 1
                    meta.append(
                        f"!{loc} = !DILocation(line: {i}, column: 1, scope: !{scope})\n"
                    )
                s = s.rstrip() + f", !dbg !{loc}\n"
        output.write(s)
    output.writelines(meta)
    return sites, {
        name: [workers[a], workers[b]]
        for name, (a, b) in wrappers.items()
        if a in workers and b in workers
    }


def shadow(provider, tmp, flags=()):
    receipt = json.loads(provider.read_bytes())
    abi = receipt.get(
        "runtime_abi", receipt.get("inputs", {}).get("producer", {}).get("runtime_abi")
    )
    if abi != 10:
        raise ValueError("expected a Cinch ABI 10 library provider")
    root = provider.parent
    for name in ("library.ll", "library.cpk", "library.o"):
        if digest(root / name) != receipt["artifacts"][name]:
            raise ValueError(f"{name} differs from provider.json")
    tags = contracts(root / "library.cpk", tmp / "contracts")
    with (root / "library.ll").open() as source, (tmp / "shadow.ll").open("w") as out:
        sites, pairs = project(source, out, tags)
    if not sites:
        raise ValueError("no checked constructor workers in provider IR")
    compile_debug(tmp, flags)
    return sites, pairs


def compile_debug(tmp, flags=()):
    subprocess.run(
        [
            "clang",
            "-O2",
            "-Wno-override-module",
            *flags,
            "-c",
            "shadow.ll",
            "-o",
            "shadow.o",
        ],
        cwd=tmp,
        check=True,
    )
    if "-ffunction-sections" in flags:
        merge_sections(tmp / "shadow.o", tmp, tmp / "combined.o")
        (tmp / "combined.o").replace(tmp / "shadow.o")
    dumper = shutil.which("llvm-dwarfdump") or (
        shutil.which("dwarfdump") if sys.platform == "darwin" else None
    )
    cmd = (
        [dumper, "--debug-line", "shadow.o"]
        if dumper
        else ["readelf", "-W", "--debug-dump=decodedline", "shadow.o"]
    )
    with (tmp / "lines").open("w") as out:
        subprocess.run(cmd, cwd=tmp, stdout=out, check=True)


def locations(path):
    starts, lines = [], []
    with path.open() as f:
        for row in f:
            if row.startswith("0x"):
                addr, line, *_ = row.split()
                starts.append(int(addr, 16))
                lines.append(int(line))
            elif m := re.match(r"\s*(?:/)?ctors\s+(\d+|-)\s+(0x[0-9a-f]+|0)\b", row):
                starts.append(int(m[2], 16))
                lines.append(0 if m[1] == "-" else int(m[1]))
    if not starts or starts != sorted(starts):
        raise ValueError("expected ordered DWARF lines in native text")
    return lambda pc: lines[bisect_right(starts, pc) - 1] if pc >= starts[0] else 0


def rebox_target(image, pc):
    """Match the direct #cc call before the conditional shape selection."""
    call = pc - (21 if image.x86 else 20)
    rel = image.relocs.get(call + int(image.x86))
    if not rel:
        return image.target(call)
    if not isinstance(rel[1], str):
        return
    if image.x86:
        if rel[0] in (2, 4) and rel[2] == -4 and image.text[call] == 0xE8:
            return rel[1]
    elif rel[0] in (0x2D, 283) and image.word(call) == 0x94000000:
        return rel[1].removeprefix("_")


def rebox(image, pc, pairs):
    """Prove both arms of an optimized register-return reboxing call."""
    arms = pairs.get(rebox_target(image, pc))
    if not arms or arms[0][1:] != (16, 0, 0) or arms[1][1:3] != (16, 1):
        return
    shape = arms[1][3]
    if image.x86:
        # Save rdx, zero ecx, test al, load shape into edi, cmove rcx,rdi.
        setup = image.code(pc - 16, pc)
        if (
            setup[:3] in (b"\x49\x89\xd7", b"\x49\x89\xd6", b"\x48\x89\xd3")
            and setup[3:]
            == b"\x31\xc9\x84\xc0\xbf" + struct.pack("<I", shape) + b"\x48\x0f\x44\xf9"
        ):
            return arms
        return
    # Darwin and Linux schedule the independent save and load differently.
    save, test, imm, select = struct.unpack_from("<4I", image.text, pc - 16)
    if save & ~31 == 0x52800000 | (shape << 5):
        save, imm = imm, save
    if (
        save & ~31 == 0xAA0103E0
        and save & 31 not in (0, imm & 31)
        and test == 0x72001C1F
        and imm & 31 not in (0, 31)
        and shape < 65536
        and imm & ~31 == 0x52800000 | (shape << 5)
        and select == 0x9A8003E0 | ((imm & 31) << 16)
    ):
        return arms


def transfer(original, debug, lines, sites, pairs, required=True):
    """Verify worker instructions and relocation targets before transferring sites."""
    result = {}
    verified = {}
    for pc, target in debug.calls():
        if not (
            target.startswith("cinch.typed.alloc.ctor")
            or target == "cinch_alloc_ctor_desc"
        ):
            continue
        name = debug.containing(pc)
        bounds = debug.functions.get(name)
        other = original.functions.get(name)
        if not bounds or not other:
            continue
        start, end = bounds
        if not start <= pc < end:
            continue
        if name not in verified:
            verified[name] = debug.identical(original, name)
        if not verified[name] and not debug.scheduled_prefix(original, name, pc):
            continue
        line = lines(pc)
        if line in sites:
            arms = [sites[line]]
        elif pairs and line in (0, 1) and pc >= start + 16 + debug.call_size:
            arms = rebox(debug, pc, pairs)
            if not arms:
                continue
        else:
            continue
        payload = arms[0][1] - 8
        suffix = f".{payload}" if payload in (8, 16, 24) else ""
        expected = (
            "cinch_alloc_ctor_desc"
            if arms[0][3] is None
            else "cinch.typed.alloc.ctor" + suffix
        )
        if target == expected:
            result.setdefault(name, []).append((pc - start, [arm[:3] for arm in arms]))
    if required and not result:
        raise ValueError(
            "no matching constructor code, check provider and clang version"
        )
    return result


def build(provider):
    obj = provider.parent / "library.o"
    original = library_image(obj)
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory)
        flags = []
        if original.elf:
            arch = "x86_64" if original.x86 else "aarch64"
            flags = [
                "-ffunction-sections",
                "-fdata-sections",
                "-target",
                arch + "-unknown-linux-gnu",
            ]
        sites, pairs = shadow(provider, tmp, flags)
        functions = transfer(
            original, Image(tmp / "shadow.o", 1), locations(tmp / "lines"), sites, pairs
        )
    return {"librarySHA256": digest(obj), "functions": functions}


def application(ir, executable):
    """Project the exact input to Clang, including any optional counter probes."""
    sites = application_sites(ir.splitlines())
    if not sites:
        raise ValueError(
            "no named allocations in this IR. Use Stage 3 with cinch.ctor markers"
        )
    exe = Image(executable, 2)
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory)
        (tmp / "original.ll").write_text(ir)
        with (
            (tmp / "original.ll").open() as source,
            (tmp / "shadow.ll").open("w") as out,
        ):
            project(source, out, {})
        variants = [()]
        if exe.elf:
            # Stage 3 dead-strips Linux programs. Ownership builds and
            # explicit clang links may instead have a single .text section.
            variants.insert(0, ("-ffunction-sections", "-fdata-sections"))
        matched = {}
        for flags in variants:
            subprocess.run(
                [
                    "clang",
                    "-O2",
                    *flags,
                    "-c",
                    "original.ll",
                    "-o",
                    "original.o",
                    "-Wno-override-module",
                ],
                cwd=tmp,
                check=True,
            )
            compile_debug(tmp, flags)
            obj = (
                library_image(tmp / "original.o")
                if flags
                else Image(tmp / "original.o", 1)
            )
            functions = transfer(
                obj,
                Image(tmp / "shadow.o", 1),
                locations(tmp / "lines"),
                sites,
                {},
                required=False,
            )
            for name, entries in functions.items():
                if name not in matched and obj.linked(exe, name, entries):
                    matched[name] = entries
    if not matched:
        raise ValueError(
            "no application sites match this executable. Check IR and Clang flags"
        )
    return {"executableSHA256": digest(executable), "functions": matched}


def sidecar(executable):
    return executable.with_name(executable.name + ".ctors.json")


def write_map(path, data):
    with open(
        path,
        "x",
        encoding="utf-8",
        opener=lambda name, flags: os.open(name, flags, 0o600),
    ) as out:
        json.dump(data, out, separators=(",", ":"))
    print(
        f"Mapped {sum(map(len, data['functions'].values())):,} allocation sites in {len(data['functions']):,} functions · {path}"
    )


class Lookup:
    """Combine executable-bound sites with a reusable provider map."""

    def __init__(self, path, library, executable, application_map=None):
        self.sites = {}
        self.local = {}
        if path:
            data = json.loads(path.read_bytes())
            if digest(library) != data["librarySHA256"]:
                raise ValueError(
                    "constructor map does not match the linked library object"
                )
            self.sites = data["functions"]
        if application_map:
            data = json.loads(application_map.read_bytes())
            if digest(executable) != data["executableSHA256"]:
                raise ValueError("application map does not match the executable")
            self.local = data["functions"]
        self.library = library
        self.executable = executable
        self.checked = {}

    @cached_property
    def original(self):
        return library_image(self.library)

    @cached_property
    def exe(self):
        return Image(self.executable, 2)

    def resolve_raw(self, frames):
        """Linux dladdr may supply no labels without -rdynamic.

        Require both a matching allocator and the independent recorder
        frame in the same image at the same slide. Never guess a page from
        the tag or choose between ambiguous candidates.
        """
        if not self.exe.elf or len(frames) < 3:
            return
        found = []
        for allocator in (
            "cinch_alloc_ctor",
            "cinch_alloc_ctor_8",
            "cinch_alloc_ctor_16",
            "cinch_alloc_ctor_24",
            "cinch_alloc_ctor_desc",
        ):
            anchor = self.exe.extents.get(allocator)
            if not anchor:
                continue
            for i, pc in enumerate(frames[1:-1], 1):
                slide = (pc - anchor[0]) & ~4095
                if pc - slide >= anchor[1]:
                    continue
                recorder = self.exe.containing(frames[0] - slide)
                if not recorder or "cinchruntime4otel" not in recorder:
                    continue
                choice = self.resolve(allocator, pc, None, frames[i + 1])
                if choice:
                    found.append(choice)
        if len(found) == 1:
            return found[0]

    def resolve(self, allocator, pc, name, caller):
        # The allocator frame gives a unique page-aligned ASLR slide.
        anchor = self.exe.functions.get(allocator)
        if not anchor:
            return
        start, end = self.exe.extents[allocator] if self.exe.elf else anchor
        slide = (pc - start) & ~4095
        if slide < 0 or end - start > 4096 or pc - slide >= end:
            return
        call = caller - slide - self.exe.call_size
        label = self.exe.containing(call)
        if not label or (name and label != name and not self.exe.elf):
            return
        if label in self.local:
            entries = self.local[label]
        elif label in self.sites:
            if label not in self.checked:
                self.checked[label] = self.original.linked(
                    self.exe, label, self.sites[label]
                )
            if not self.checked[label]:
                return
            entries = self.sites[label]
        else:
            return
        a, b = self.exe.functions[label]
        if call + self.exe.call_size > b or (not self.exe.x86 and call % 4):
            return
        for offset, arms in entries:
            if offset != call - a:
                continue
            helper = self.exe.target(call)
            if allocator == "cinch_alloc_ctor_desc":
                if helper != allocator:
                    return
            else:
                suffix = allocator.removeprefix("cinch_alloc_ctor")
                if suffix not in (
                    "",
                    "_8",
                    "_16",
                    "_24",
                ) or helper != "cinch.typed.alloc.ctor" + suffix.replace("_", "."):
                    return
            if len(arms) == 2:
                distance = self.exe.call_size + 16
                if offset < distance:
                    return
                src = self.original.functions[label][0] + offset
                expected = rebox_target(self.original, src)
                if not expected or self.exe.target(call - distance) != expected:
                    return
            choices = {(size, tag): ctor for ctor, size, tag in arms}
            if len(choices) == len(arms):
                return choices
