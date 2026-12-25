"""Native code used for offline profile symbolization. No process access."""

import re
import struct
import subprocess
import sys
import tempfile
from bisect import bisect_right
from pathlib import Path


def merge_sections(obj, tmp, output):
    """Give Linux function sections a shared address space for DWARF lookup."""
    script = tmp / "text.ld"
    script.write_text("SECTIONS { .text : { *(.text .text.*) } }\n")
    linker = "ld" if sys.platform.startswith("linux") else "ld.lld"
    subprocess.run([linker, "-r", "-T", script, "-o", output, obj], check=True)


def library_image(obj):
    with obj.open("rb") as f:
        if f.read(4) != b"\x7fELF":
            return Image(obj, 1)
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory)
        merge_sections(obj, tmp, tmp / "base.o")
        return Image(tmp / "base.o", 1)


class Image:
    """Read only the native text, symbol table and relocations needed for call matching."""

    x86 = False
    elf = False

    @property
    def call_size(self):
        return 5 if self.x86 else 4

    def __init__(self, path, kind):
        try:
            self._read(path, kind)
        except (struct.error, IndexError, UnicodeDecodeError) as e:
            raise ValueError(f"{path}: malformed native image") from e

    def _read(self, path, kind):
        data = path.read_bytes()
        if data.startswith(b"\x7fELF"):
            return self._elf(path, data, kind)
        header = struct.unpack_from("<8I", data)
        if header[:2] != (0xFEEDFACF, 0x100000C) or header[3] != kind:
            raise ValueError(
                f"{path}: expected a 64-bit Linux x86-64/arm64 or macOS arm64 {'object' if kind == 1 else 'executable'}"
            )
        offset, section, text_index = 32, 0, None
        symtab = None
        for _ in range(header[4]):
            cmd, length = struct.unpack_from("<II", data, offset)
            if cmd == 2:  # LC_SYMTAB
                symtab = struct.unpack_from("<4I", data, offset + 8)
            elif cmd == 0x19:  # LC_SEGMENT_64
                (count,) = struct.unpack_from("<I", data, offset + 64)
                for i in range(count):
                    section += 1
                    p = offset + 72 + i * 80
                    if (
                        data[p : p + 7] == b"__text\0"
                        and data[p + 16 : p + 23] == b"__TEXT\0"
                    ):
                        text_index = section
                        self.base, size, start, _, reloc, nrel = struct.unpack_from(
                            "<QQ4I", data, p + 32
                        )
                        self.text = data[start : start + size]
            offset += length
        if not text_index or not symtab or len(self.text) != size:
            raise ValueError(f"{path}: missing text or symbols")
        sym, count, strings, _ = symtab
        names, entries = [], []
        for i in range(count):
            j, t, sect, _, pc = struct.unpack_from("<IBBHQ", data, sym + i * 16)
            pos = strings + j
            name = data[pos : data.index(b"\0", pos)].decode()
            names.append(name)
            if sect == text_index and (t & 0xEE) == 0x0E and name.startswith("_"):
                entries.append((pc, name[1:]))
        if not entries:
            raise ValueError(f"{path}: no named functions")
        self.names = dict(entries)
        self.starts = sorted(self.names)
        self.functions = {}
        ends = dict(zip(self.starts, self.starts[1:] + [self.base + size]))
        for pc, name in entries:
            end = ends[pc]
            self.functions[name] = (pc, end) if name not in self.functions else None
        self.relocs = {}
        for i in range(nrel):
            p, info = struct.unpack_from("<II", data, reloc + i * 8)
            target = info & 0xFFFFFF
            self.relocs[p] = (info >> 24, names[target] if info & (1 << 27) else target)

    def word(self, pc):
        return struct.unpack_from("<I", self.text, pc - self.base)[0]

    def code(self, start, end):
        return self.text[start - self.base : end - self.base]

    def _elf(self, path, data, kind):
        # ELF64 little-endian. Only a regular symbol table is sufficiently
        # precise for private functions and the internal allocator helpers.
        header = struct.unpack_from("<16sHHIQQQIHHHHHH", data)
        if (
            header[0][4:6] != b"\x02\x01"
            or header[2] not in (62, 183)
            or header[1] not in ((1,) if kind == 1 else (2, 3))
        ):
            raise ValueError(f"{path}: expected a Linux x86-64 or arm64 ELF64 image")
        self.elf = True
        self.x86 = header[2] == 62
        stride, count, strings = header[-3:]
        if not count:
            (count,) = struct.unpack_from("<Q", data, header[6] + 32)
        if strings == 0xFFFF:
            (strings,) = struct.unpack_from("<I", data, header[6] + 40)
        sections = [
            struct.unpack_from("<IIQQQQIIQQ", data, header[6] + stride * i)
            for i in range(count)
        ]

        def name(section, pos):
            start = sections[section][4] + pos
            return data[start : data.index(b"\0", start)].decode()

        text = sym = None
        for i, sec in enumerate(sections):
            if name(strings, sec[0]) == ".text":
                text = i
            if sec[1] == 2:  # SHT_SYMTAB
                sym = i
        if not text or not sym:
            raise ValueError(f"{path}: expected unstripped ELF with .text and .symtab")
        self.base, start, size = sections[text][3:6]
        self.text = data[start : start + size]
        if len(self.text) != size:
            raise ValueError(f"{path}: truncated .text")
        offset, length, table = sections[sym][4:7]
        names = []
        self.functions, self.names = {}, {}
        for pos in range(offset, offset + length, 24):
            idx, info, _, sect, pc, n = struct.unpack_from("<IBBHQQ", data, pos)
            label = name(table, idx)
            names.append(label or ("section", sect))
            if (
                sect == text
                and info & 15 == 2
                and n
                and self.base <= pc < pc + n <= self.base + size
            ):
                self.names[pc] = label
                self.functions[label] = (
                    (pc, pc + n) if label not in self.functions else None
                )
        self.starts = sorted(self.names)
        if not self.starts:
            raise ValueError(f"{path}: no named ELF functions")
        # Private LLVM workers may have no ELF symbol at all. Preserve
        # their offsets relative to the preceding named text symbol.
        self.extents = dict(self.functions)
        for pc, end in zip(self.starts, self.starts[1:] + [self.base + size]):
            label = self.names[pc]
            if self.functions[label]:
                self.functions[label] = (pc, end)
        self.relocs = {}
        for sec in sections:
            if sec[1] == 4 and sec[6:8] == (sym, text):  # SHT_RELA for .text
                for pos in range(sec[4], sec[4] + sec[5], 24):
                    p, info, addend = struct.unpack_from("<QQq", data, pos)
                    kind = info & 0xFFFFFFFF
                    target = names[info >> 32]
                    # ld -r rewrites local calls as .text + addend. Recover
                    # the exact entry so the linked call can be checked too.
                    if target == ("section", text) and kind in (
                        (2, 4) if self.x86 else (283,)
                    ):
                        bias = -4 if self.x86 else 0
                        label = self.names.get(addend - bias)
                        if label:
                            target, addend = label, bias
                    self.relocs[p] = (kind, target, addend)

    def containing(self, pc):
        i = bisect_right(self.starts, pc) - 1
        if i >= 0:
            label = self.names[self.starts[i]]
            bounds = self.functions.get(label)
            if bounds and pc < bounds[1]:
                return label

    def target(self, pc):
        if self.x86:
            if self.text[pc - self.base] == 0xE8:
                (delta,) = struct.unpack_from("<i", self.text, pc - self.base + 1)
                return self.names.get(pc + 5 + delta)
        else:
            insn = self.word(pc)
            if insn >> 26 == 0b100101:  # BL with a signed, word-scaled displacement
                delta = ((insn & 0x3FFFFFF) ^ 0x2000000) - 0x2000000
                return self.names.get(pc + 4 * delta)

    def calls(self):
        """Object-local ELF branches are often already fully resolved."""
        if not self.elf:
            for pc, (kind, target) in self.relocs.items():
                if kind == 0x2D and self.word(pc) == 0x94000000:
                    yield pc, target.removeprefix("_")
            return
        pattern = b"\xe8" if self.x86 else b"[\x94-\x97]"
        for match in re.finditer(pattern, self.text):
            pc = match.start() - (0 if self.x86 else 3)
            if (
                pc < 0
                or pc + self.call_size > len(self.text)
                or (not self.x86 and pc % 4)
            ):
                continue
            rel = self.relocs.get(pc + int(self.x86))
            if rel:
                kind, target, addend = rel
                if isinstance(target, str) and (
                    (self.x86 and kind in (2, 4) and addend == -4)
                    or (not self.x86 and kind == 283 and addend == 0)
                ):
                    yield pc, target
            elif target := self.target(pc):
                yield pc, target

    def identical(self, other, name):
        start, end = self.functions[name]
        a, b = other.functions[name]
        return self.code(start, end) == other.code(a, b) and all(
            self.relocs.get(p) == other.relocs.get(a + p - start)
            for p in range(start, end, 1 if self.x86 else 4)
        )

    def scheduled_prefix(self, other, name, call):
        """AArch64 Clang may reschedule setup around debug locations.

        Permit only permutations of a short straight-line entry sequence,
        with the same operands and relocations. Require a byte-identical
        suffix from the first allocation call through the end of the worker.
        """
        start, end = self.functions[name]
        a, b = other.functions[name]
        if self.x86 or end - start != b - a:
            return False
        # A leading thunk can jump to a private worker. Find the smallest
        # window containing every changed instruction, before this call.
        changes = [
            p
            for p in range(start, call, 4)
            if self.word(p) != other.word(a + p - start)
            or self.relocs.get(p) != other.relocs.get(a + p - start)
        ]
        if not changes or changes[-1] - changes[0] >= 64:
            return False
        shift = changes[0] - start
        start, a, call = changes[0], a + shift, changes[-1] + 4

        def prefix(obj, base):
            instructions = []
            for p in range(base, base + call - start, 4):
                word = obj.word(p)
                # A64 branches, exception generation and system instructions.
                if (word >> 26) & 7 == 5:
                    return None
                instructions.append((word, obj.relocs.get(p)))
            return sorted(instructions, key=repr)

        first = prefix(self, start)
        return (
            first is not None
            and first == prefix(other, a)
            and self.code(call, end) == other.code(a + call - start, b)
            and all(
                self.relocs.get(p) == other.relocs.get(a + p - start)
                for p in range(call, end, 4)
            )
        )

    def linked(self, exe, name, entries):
        bounds = self.functions.get(name)
        linked = exe.functions.get(name)
        if not bounds or not linked or (self.elf, self.x86) != (exe.elf, exe.x86):
            return False
        start, end = bounds
        a, b = linked
        if self.elf:
            # Exclude padding and unrelated private workers removed by
            # --gc-sections. A site in a private worker needs the whole span.
            extent = self.extents[name][1]
            if all(start + offset + self.call_size <= extent for offset, _ in entries):
                end = extent
                if end - start != exe.extents[name][1] - a:
                    return False
        if end - start > b - a:
            return False
        # Compare all non-relocated bytes. x86 rel32 operands can be unaligned.
        last = start
        for pc in range(start, end, 1 if self.x86 else 4):
            if pc in self.relocs:
                if self.code(last, pc) != exe.code(a + last - start, a + pc - start):
                    return False
                last = pc + 4
        return self.code(last, end) == exe.code(a + last - start, a + end - start)
