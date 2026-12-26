"""Checked IR -> machine call -> recorded caller. No host toolchain required."""

import io
import json
import struct
import tempfile
import unittest
from pathlib import Path

from cinch_constructors import ATTRIBUTE, annotate
from cinch_library import Image, Lookup, project, rebox, transfer
from cinch_profile import tags
from test_cinch_flight import lane, replay

IR = """define i64 @"market.Line@O"(i64 %p0) #7 {
entry:
  %t0 = call ptr @cinch.typed.alloc.ctor.8(i64 257)
  store i64 %p0, ptr %t0
  %t2 = ptrtoint ptr %t0 to i64
  ret i64 %t2
}
define i64 @"market.Pixel"(i64 %p0) #7 {
entry:
  %t0 = shl i64 %p0, 8
  ret i64 %t0
}
"""

HELPER = "cinch.typed.alloc.ctor.8"
ALLOCATOR = "cinch_alloc_ctor_8"
CALLER = "market.checkout"
ARMS = [("market.Cash", 16, 0, 0), ("market.Line", 16, 1, 257)]


def image(base, branch):
    obj = Image.__new__(Image)
    obj.base = base
    obj.text = struct.pack("<3I", 0xA9BF7BFD, branch, 0xD65F03C0)
    obj.names = {base: CALLER}
    obj.starts = [base]
    obj.functions = {CALLER: (base, base + 12)}
    obj.relocs = {4: (0x2D, "_" + HELPER)}
    return obj


def lookup():
    q = Lookup.__new__(Lookup)
    q.original = image(0, 0x94000000)
    q.exe = image(0x4100, 0x97FFFFBF)  # bl 0x4000
    q.exe.names[0x4000] = HELPER
    q.exe.functions[ALLOCATOR] = (0x4200, 0x4400)
    q.sites = {CALLER: [[4, [ARMS[1][:3]]]]}
    q.checked = {}
    q.local = {}
    return q


class LibraryTest(unittest.TestCase):
    def test_only_checked_boxed_results_receive_sites(self):
        for ir, expected in [
            (IR, {3: ARMS[1]}),
            (IR.replace("market.Line@O", "market.Anonymous"), {}),
            (IR.replace("ret i64 %t2", "ret i64 %p0"), {}),
            (IR.replace("257", "256"), {}),  # tag differs
            (IR.replace("257", "513"), {}),  # mask outside the payload
            (IR.replace("257", "255"), {}),  # descriptor sentinel
        ]:
            out = io.StringIO()
            sites, _ = project(
                io.StringIO(ir), out, {"market.Line": 1, "market.Pixel": 0}
            )
            self.assertEqual(sites, expected)
            self.assertIn("!DILocation(line: 3,", out.getvalue())

    def test_changed_instructions_or_relocations_prevent_transfer(self):
        original = image(0, 0x94000000)
        debug = image(0, 0x94000000)
        args = (original, debug, lambda pc: 3, {3: ARMS[1]}, {})
        self.assertEqual(transfer(*args), {CALLER: [(4, [ARMS[1][:3]])]})
        original.text = bytes(12)
        with self.assertRaises(ValueError):
            transfer(*args)
        original.text = debug.text
        original.relocs[4] = (0x2D, "_other")
        with self.assertRaises(ValueError):
            transfer(*args)

    def test_elf_gc_can_discard_only_unmapped_trailing_code(self):
        obj = image(0, 0x94000000)
        exe = image(0x4100, 0x97FFFFBF)
        for img in obj, exe:
            img.elf = True
            img.extents = img.functions.copy()
        obj.text += bytes(8)
        obj.functions[CALLER] = (0, 20)
        self.assertTrue(obj.linked(exe, CALLER, [(4, [])]))
        self.assertFalse(obj.linked(exe, CALLER, [(4, []), (12, [])]))
        exe.extents[CALLER] = (0x4100, 0x4108)
        self.assertFalse(obj.linked(exe, CALLER, [(4, [])]))

    def test_arm_setup_can_move_without_crossing_a_branch_or_changing_operands(self):
        def worker(a, b):
            obj = image(0, 0)
            obj.relocs = {8: (0x2D, "_" + HELPER)}
            obj.text = struct.pack("<4I", a, b, 0x94000000, 0xD65F03C0)
            obj.functions[CALLER] = (0, len(obj.text))
            return obj

        save, load = 0xAA0103F4, 0x52802028
        original = worker(save, load)
        self.assertTrue(worker(load, save).scheduled_prefix(original, CALLER, 8))
        self.assertFalse(worker(load, save + 1).scheduled_prefix(original, CALLER, 8))
        branch = 0x14000002
        self.assertFalse(
            worker(branch, save).scheduled_prefix(worker(save, branch), CALLER, 8)
        )
        original.relocs[8] = (0x2D, "_other")
        self.assertFalse(worker(load, save).scheduled_prefix(original, CALLER, 8))

    def test_rebox_requires_both_verified_arms_and_exact_select(self):
        obj = image(0, 0)
        obj.relocs = {0: (0x2D, "_order#cc")}
        obj.text = struct.pack(
            "<5I", 0x94000000, 0xAA0103F4, 0x72001C1F, 0x52802028, 0x9A8803E0
        )
        pairs = {"order#cc": ARMS}
        self.assertEqual(rebox(obj, 20, pairs), ARMS)
        self.assertIsNone(rebox(obj, 20, {}))
        obj.text = obj.text[:-4] + struct.pack("<I", 0x9A8813E0)
        self.assertIsNone(rebox(obj, 20, pairs))

    def test_aslr_and_exact_return_pc(self):
        q = lookup()
        for slide in (0, 0x40A000):
            self.assertEqual(
                q.resolve(ALLOCATOR, 0x4280 + slide, CALLER, 0x4108 + slide)[16, 1],
                "market.Line",
            )
        for pc in (0x4104, 0x410C, 0x5108):
            self.assertIsNone(q.resolve(ALLOCATOR, 0x4280, CALLER, pc))
        q.exe.names[0x4000] = "unrelated"
        self.assertIsNone(q.resolve(ALLOCATOR, 0x4280, CALLER, 0x4108))

    def test_flight_distinguishes_shared_pc_by_physical_tag_and_size(self):
        _, profile, _ = replay(
            lane(11, [10, 0, "main", 0], [30, 0, "exit", 0]),
            heap={
                "period": 16,
                "pruned": 0,
                "lost": 0,
                "symbols": {
                    str(0x4280): ALLOCATOR,
                    str(0x4108): CALLER,
                    "4": "cinch.profile.ctor.1.m.Main.App",
                },
                "blocks": [
                    [0, 11, 0, 16, [4], "ctor", 16, 0],
                    [0, 12, 0, 16, [0x4280, 0x4108], "ctor", 16, 1],
                    [0, 13, 14, 16, [0x4280, 0x4108], "ctor", 16, 0],
                    [0, 15, 0, 16, [0x4280, 0x4108], "ctor", 24, 0],
                    [0, 16, 0, 16, [0x4280, 0x4108], "ctor", 16, 2],
                    [0, 17, 0, 16, [0x4280, 5, 0x4108], "ctor", 16, 1],
                ],
            },
        )

        class Shared:
            def resolve(self, allocator, pc, name, caller):
                if lookup().resolve(allocator, pc, name, caller):
                    return {(size, tag): ctor for ctor, size, tag, _ in ARMS}

        self.assertTrue(annotate(profile, Shared()))
        self.assertFalse(annotate(profile, Shared()))
        d = profile["dictionary"]
        self.assertEqual(d["stringTable"].count(ATTRIBUTE), 1)
        got = [
            [tags(d, s).get(ATTRIBUTE) for s in p["samples"]]
            for p in profile["resourceProfiles"][0]["scopeProfiles"][0]["profiles"]
            if d["stringTable"][p["sampleType"]["typeStrindex"]]
            in ("allocated_space", "inuse_space")
        ]
        self.assertEqual(
            got[0], ["Main.App", "market.Line", "market.Cash", None, None, None]
        )
        self.assertEqual(got[1], ["Main.App", "market.Line", None, None, None])

    def test_x86_call_displacement_and_shared_pc(self):
        obj = image(0, 0)
        obj.elf = obj.x86 = True
        obj.text = bytes.fromhex(
            "e800000000 4989d7 31c9 84c0 bf01010000 480f44f9 e8e6ffffff"
        )
        obj.relocs = {1: (4, "order#cc", -4)}
        obj.names = {0: HELPER}
        self.assertEqual(list(obj.calls()), [(0, "order#cc"), (21, HELPER)])
        self.assertEqual(rebox(obj, 21, {"order#cc": ARMS}), ARMS)
        obj.text = obj.text.replace(b"\x44\xf9", b"\x45\xf9")
        self.assertIsNone(rebox(obj, 21, {"order#cc": ARMS}))

    def test_raw_linux_pcs_require_an_independent_recorder_frame(self):
        q = lookup()
        q.exe.elf = True
        q.exe.extents = q.exe.functions.copy()
        q.exe.starts = [0x4100, 0x4200, 0x4400]
        recorder = "_RN12cinchruntime4otel4heap10allocation"
        q.exe.names[0x4400] = recorder
        q.exe.functions[recorder] = (0x4400, 0x4500)
        q.local = q.sites
        self.assertEqual(
            q.resolve_raw([0x9444, 0x9280, 0x9108]), {(16, 1): "market.Line"}
        )
        self.assertIsNone(q.resolve_raw([0x9444, 0x8280, 0x8108]))
        self.assertIsNone(q.resolve_raw([0x9444, 0x9280, 0x910C]))

    def test_changed_binary_rejects_application_map(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "app.json"
            path.write_text(json.dumps({"executableSHA256": "different"}))
            with self.assertRaisesRegex(ValueError, "does not match"):
                Lookup(None, None, path, path)

    def test_wrong_library_fails_before_loading_executable(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "map.json"
            path.write_text(json.dumps({"librarySHA256": "different"}))
            with self.assertRaisesRegex(ValueError, "does not match"):
                Lookup(path, path, None)
