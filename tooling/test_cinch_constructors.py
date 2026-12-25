"""Names come from the compiler and actual sampled frames, never from guessing tags."""

import platform
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from cinch_constructors import ATTRIBUTE, annotate, bindings, display
from cinch_library import Lookup, application, application_sites, write_map
from cinch_ownership import instrument
from cinch_profile import tags
from test_cinch_flight import lane, replay

IR = """define internal noalias ptr @cinch.typed.alloc.ctor.16(i64 %shape) noinline nounwind {
entry:
  %fb = tail call ptr @cinch_alloc_ctor_16(i64 %shape)
  ret ptr %fb
}
define i64 @"cinch.typed.m.Main.book"(i64 %x) {
entry:
  %p = call ptr @cinch.typed.alloc.ctor.16(i64 0)
  %word = ptrtoint ptr %p to i64
  %q = call ptr @cinch.typed.alloc.ctor.16(i64 0)
  %word2 = ptrtoint ptr %q to i64
  ; cinch.ctor %word2 m.Main.Seat
  ; cinch.ctor %word m.Main.Ticket
  ret i64 %word
}
define i32 @main() {
  %code = call i64 @cinch_run_main(ptr @entry)
  ret i32 0
}
"""


class ConstructorTest(unittest.TestCase):
    def test_exact_value_binding_and_qualified_names(self):
        names = bindings(IR.splitlines())
        self.assertEqual(names, {8: "m.Main.Ticket", 10: "m.Main.Seat"})
        self.assertEqual(display("i.data$2fcore$2eCons"), "data/core.Cons")
        self.assertEqual(display("m.West$2dEnd.$ce$94$24"), "West-End.Δ$")
        self.assertEqual(display("m.Main.$ff"), "m.Main.$ff")
        self.assertEqual(display("o.lib$2fdata.Item"), "lib/data.Item")

    @unittest.skipUnless(
        shutil.which("clang")
        and (
            (
                sys.platform == "darwin"
                and platform.machine() == "arm64"
                and shutil.which("dwarfdump")
            )
            or (
                sys.platform.startswith("linux")
                and platform.machine() in ("aarch64", "x86_64")
                and shutil.which("ld")
                and (shutil.which("llvm-dwarfdump") or shutil.which("readelf"))
            )
        ),
        "requires native constructor-map tools",
    )
    def test_real_call_offsets_in_unmodified_executable(self):
        ir = (
            IR.split("define i32 @main")[0]
            + """declare ptr @cinch_alloc_ctor_16(i64)
define i32 @main() {
  ret i32 0
}
"""
        )
        with tempfile.TemporaryDirectory() as root:
            tmp = Path(root)
            src, stub, exe, out = (
                tmp / f for f in ("app.ll", "stub.c", "app", "app.json")
            )
            src.write_text(ir)
            stub.write_text("void *cinch_alloc_ctor_16(long shape) {return 0;}\n")
            subprocess.run(
                ["clang", "-Wno-override-module", "-O2", src, stub, "-o", exe],
                check=True,
            )
            before = exe.read_bytes()
            data = application(ir, exe)
            write_map(out, data)
            self.assertEqual(before, exe.read_bytes())
            self.assertEqual(out.stat().st_mode & 0o777, 0o600)
            q = Lookup(None, None, exe, out)
            caller = "cinch.typed.m.Main.book"
            start = q.exe.functions[caller][0]
            allocator = "cinch_alloc_ctor_16"
            anchor = q.exe.functions[allocator][0]
            names = []
            for offset, _ in sorted(data["functions"][caller]):
                pc = start + offset + q.exe.call_size
                names.append(
                    q.resolve(allocator, anchor + 0x2000, caller, pc + 0x2000)[24, 0]
                )
            self.assertEqual(names, ["Main.Ticket", "Main.Seat"])

    def test_multiple_calls_in_one_worker_keep_distinct_sites(self):
        ir, sites = instrument(IR, "book.ll")
        self.assertNotIn("cinch.profile.ctor.", ir)
        self.assertIn("%p = call ptr @cinch.typed.alloc.ctor.16(i64 0)", ir)
        self.assertEqual(
            [v for _, v in sorted(application_sites(ir.splitlines()).items())],
            [("Main.Ticket", 24, 0, 0), ("Main.Seat", 24, 0, 0)],
        )
        self.assertEqual(
            [s[3] for s in sites],
            [
                "Allocate Main.Ticket · 16 B payload",
                "Allocate Main.Seat · 16 B payload",
            ],
        )

    def test_names_only_keeps_unrelated_instructions_and_omits_all_counters(self):
        ir, sites = instrument(IR, "book.ll", names_only=True)
        self.assertEqual(sites, [])
        self.assertNotIn("__cinch_profile_", ir)
        self.assertEqual(ir, IR)
        old = "\n".join(line for line in IR.splitlines() if "; cinch.ctor" not in line)
        with self.assertRaisesRegex(ValueError, "no named"):
            instrument(old, "old.ll", names_only=True)
        fallback, _ = instrument(old, "old.ll")
        self.assertNotIn("cinch.profile.ctor.", fallback)

    def test_missing_result_does_not_match_an_earlier_function(self):
        text = IR.replace("  ; cinch.ctor %word m.Main.Ticket", "").replace(
            "  %code =", "  ; cinch.ctor %word m.Main.Bad\n  %code ="
        )
        self.assertEqual(bindings(text.splitlines()), {10: "m.Main.Seat"})

    def test_guard_points_to_fresh_constructor_and_escaped_descriptor_abi(self):
        text = IR.replace(
            "  %p = call ptr @cinch.typed.alloc.ctor.16(i64 0)",
            """  br i1 %ok, label %reusehit1, label %reusemiss2
reusemiss2:
  %p = call ptr @cinch_alloc_ctor_desc(i64 48, ptr @layout)""",
        )
        ir, sites = instrument(text, "book.ll")
        self.assertEqual(sites[0][1], "Main.Ticket")
        self.assertIn("call ptr @cinch_alloc_ctor_desc(i64 48, ptr @layout)", ir)
        self.assertNotIn(
            "Main.Ticket", [v[0] for v in application_sites(ir.splitlines()).values()]
        )
        declared = "@cinch.desc.0.6.1 = private unnamed_addr constant [3 x i64] [i64 0, i64 6, i64 1], align 8\n"
        marked = declared + ir.replace("@layout", "@cinch.desc.0.6.1")
        self.assertIn(
            ("Main.Ticket", 64, 0, None),
            application_sites(marked.splitlines()).values(),
        )
        self.assertEqual(sites[1][3], "Allocate Main.Ticket · descriptor")

    def test_flight_names_live_and_released_same_shape_blocks(self):
        view, profile, _ = replay(
            lane(11, [10, 0, "main", 0], [30, 0, "exit", 0]),
            heap={
                "period": 16,
                "pruned": 0,
                "lost": 0,
                "symbols": {
                    "12": "cinch.profile.ctor.0.m.Main.Seat",
                    "13": "cinch.profile.ctor.1.i.shop$2eTicket",
                    "14": "Main.book",
                },
                "blocks": [
                    [0, 11, 0, 16, [12, 14], "ctor", 24, 0],
                    [0, 12, 13, 16, [13, 14], "ctor", 24, 0],
                    [0, 14, 0, 16, [14], "ctor", 24, 0],
                    [0, 15, 0, 16, [12, 14], "bytes", 24, None],
                ],
            },
        )

        def leaves(signal):
            return [view["stacks"][r[2]][0] for r in view["signals"][signal]["rows"]]

        self.assertEqual(
            leaves("allocated_space"),
            [
                "Main.Seat #0 · 24 B",
                "shop.Ticket #0 · 24 B",
                "ctor #0 · 24 B",
                "bytes · 24 B",
            ],
        )
        self.assertEqual(leaves("churn"), ["shop.Ticket #0 · 24 B"])
        self.assertIn("Main.Seat #0 · 24 B", leaves("live"))
        self.assertFalse(annotate(profile))
        d = profile["dictionary"]
        self.assertEqual(d["stringTable"].count(ATTRIBUTE), 1)
        samples = [
            s
            for p in profile["resourceProfiles"][0]["scopeProfiles"][0]["profiles"]
            for s in p["samples"]
        ]
        self.assertEqual(
            [tags(d, s)[ATTRIBUTE] for s in samples if ATTRIBUTE in tags(d, s)],
            ["Main.Seat", "shop.Ticket", "Main.Seat"],
        )
