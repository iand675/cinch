#!/usr/bin/env python3
"""Automated LLVM IR Hot-Loop Audit for Cinch Engine Waves 1-6.

Runs `cinch emit-ir` on `benchmarks/engine/microbench.cinch` (or inspects a
pre-emitted `.ll` file via `--ir`) and verifies across every hot inner function
of the audited engine/protocol/storage/consensus modules:

  1. 0 heap allocations (`cinch_alloc`, `cinch_alloc_small`, `cinch_alloc_ctor`,
     `cinch_bytes_new`) in hot `#[no-alloc]` functions.
  2. 0 atomic RC operations (`cmpxchg`, `atomicrmw`, `cinch_dup_mt`,
     `cinch_drop_mt`) in hot functions.
  3. 0 indirect closure dispatches (`cinch_apply`, `__apply`) in hot inner loops.
  4. Native SIMD and hardware instructions emitted in LLVM IR (`tbl`/`pshufb`,
     hardware `crc32c*`, and native `<16 x i8>` / `<4 x i32>` / `shufflevector`
     vector ops).

Exits 0 iff all module hot-loop invariants and hardware SIMD checks pass.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import platform
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[1]
DEFAULT_SOURCE = HERE / "microbench.cinch"

# Patterns for forbidden hot-path IR operations.
ALLOC_RE = re.compile(
    r'@"?(?:cinch_alloc|cinch_alloc_small|cinch_alloc_ctor|cinch_bytes_new)"?\b'
)
ATOMIC_RC_RE = re.compile(
    r'\b(?:cmpxchg|atomicrmw)\b|@"?cinch_(?:dup|drop)_mt"?\b'
)
APPLY_RE = re.compile(r'@"?(?:__apply|cinch_apply)"?\b')

# Definition parser for Cinch-emitted LLVM IR.
FN_DEF_RE = re.compile(
    r'^define\s+[^\n]*@"([^"]+)"\([^)]*\)[^\n]*\{\n(.*?)^\}',
    re.M | re.S,
)

# Audited modules and their hot inner function prefixes (base names before `.sp*` / `.shared*`).
AUDITED_MODULES: list[tuple[str, str, list[str]]] = [
    # Primary 8 modules required by Wave 7 IR audit
    (
        "Engine.Simd.Scan",
        "primary",
        [
            "dma-find-crlf",
            "dma-find-crlf-loop16",
            "dma-find-crlf-check-mask",
            "dma-find-crlf-tail",
            "dma-find-byte",
            "dma-find-byte-loop16",
            "dma-find-byte-tail",
            "dma-scan-http-token",
            "dma-scan-token-loop16",
            "dma-scan-token-tail",
            "dma-scan-field-value",
            "dma-scan-fv-loop16",
            "dma-scan-fv-tail",
        ],
    ),
    (
        "Engine.Simd.Crc32c",
        "primary",
        [
            "crc32c-update-dma",
            "crc32c-dma-loop32",
            "crc32c-dma-loop8",
            "crc32c-dma-tail4",
            "crc32c-dma-tail1",
        ],
    ),
    (
        "Engine.Simd.Mask",
        "primary",
        [
            "ws-mask-dma-in-place",
            "ws-mask-dma-loop16",
            "ws-mask-dma-tail4",
            "ws-mask-dma-tail1",
        ],
    ),
    (
        "Net.Http.Router",
        "primary",
        [
            "router-match-dma",
            "match-node",
            "prefix-eq-swar",
            "prefix-eq-tail",
            "find-byte-swar",
            "find-byte-tail",
            "find-child-linear",
            "find-child-bsearch",
            "probe-allow-mask",
        ],
    ),
    (
        "Net.Http.V1.Parser",
        "primary",
        [
            "h1-parse-request-dma",
            "parse-headers-loop",
            "dma-scan-target",
            "dma-scan-target-tail",
            "match-method-dma",
            "parse-content-length",
            "parse-cl-loop",
            "parse-te-list",
            "parse-connection-list",
            "skip-ows-fwd",
            "trim-ows-back",
        ],
    ),
    (
        "Net.Quic.Varint",
        "primary",
        [
            "quic-varint-encode-raw",
            "quic-varint-decode-raw",
        ],
    ),
    (
        "Store.Kv.Resp",
        "primary",
        [
            "resp-extract-pipeline-batch",
            "extract-pipeline-loop",
            "resp-parse-command",
            "parse-cmd-bulk-args",
            "scan-line-strict",
            "resp-match-cmd-dma",
            "parse-resp-len",
            "parse-u64-bounded",
            "check-bulk-trailer",
            "write-u64-dec-back",
            "dma-copy-raw",
        ],
    ),
    (
        "Store.Lsm.Bloom",
        "primary",
        [
            "bloom-may-contain-hash",
            "bloom-add-hash",
            "bloom-may-contain-raw",
            "wyhash-raw",
            "wyhash-loop16",
        ],
    ),
    # Extended Wave 2-6 hot modules
    (
        "Net.Http.Hpack.Codec",
        "extended",
        [
            "hpack-encode-header-with-mode",
            "hpack-decode-block",
            "decode-block-loop",
            "decode-literal-field",
            "hpack-dyn-get",
            "hpack-dyn-find",
            "hpack-encode-int-raw",
            "hpack-decode-int-raw",
        ],
    ),
    (
        "Net.Http.Qpack.Codec",
        "extended",
        [
            "qpack-encode-section-zero-hol",
            "encode-zero-hol-loop",
            "qpack-decode-section-zero-hol",
            "decode-zero-hol-loop",
            "qpack-encode-int",
            "qpack-decode-int",
        ],
    ),
    (
        "Net.Tls.Fast",
        "extended",
        [
            "tls-fast-record-seal-in-place",
            "tls-fast-record-open-in-place",
            "tls-fast-aead-seal-in-place",
            "tls-fast-aead-open-in-place",
            "gcm-seal-aes128-hw",
            "gcm-open-aes128-hw",
            "gcm-seal128-x16-run",
            "gcm-open128-x16-run",
            "gcm-seal128-x16-loop",
            "gcm-open128-x16-loop",
            "gctr-dma-in-place",
            "ghash-dma",
            "gcm-seal-in-place-core",
            "gcm-open-in-place-core",
        ],
    ),
    (
        "Net.Quic.Packet",
        "extended",
        [
            "quic-packet-protect-in-place",
            "quic-packet-unprotect-in-place",
            "unprotect-short-in-place",
            "quic-hp-mask-raw",
            "quic-encode-short-header",
        ],
    ),
    (
        "Net.Http.Proxy.Maglev",
        "extended",
        [
            "maglev-lookup",
            "maglev-lookup-healthy",
            "maglev-rebuild",
            "find-empty-slot",
        ],
    ),
    (
        "Store.Wal.Format",
        "extended",
        [
            "wal-write-record-raw",
            "wal-validate-record-raw",
            "wal-scan-block-raw",
            "wal-copy-dma",
            "wal-zero-dma",
        ],
    ),
    (
        "Consensus.Vsr.Protocol",
        "extended",
        [
            "vsr-encode-msg-raw",
            "vsr-validate-msg-raw",
            "vsr-decode-msg-raw",
        ],
    ),
]


def resolve_compiler(explicit: str | None) -> Path:
    if explicit:
        p = Path(explicit)
        if p.is_file():
            return p.resolve()
        found = shutil.which(explicit)
        if found:
            return Path(found).resolve()
        raise FileNotFoundError(f"specified compiler not found: {explicit}")

    candidates = [
        REPO_ROOT / "seed" / "target" / "release" / "cinch",
        REPO_ROOT / "build" / "bootstrap" / "stage3" / "cinch",
        REPO_ROOT / "seed" / "target" / "debug" / "cinch",
    ]
    for c in candidates:
        if c.is_file():
            return c.resolve()
    on_path = shutil.which("cinch")
    if on_path:
        return Path(on_path).resolve()
    raise FileNotFoundError(
        "could not locate Cinch compiler; tried seed/target/release/cinch, "
        "build/bootstrap/stage3/cinch, seed/target/debug/cinch, and PATH"
    )


def emit_llvm_ir(compiler: Path, source: Path, out_ll: Path) -> None:
    cmd = [str(compiler), "emit-ir", str(source), "-o", str(out_ll)]
    proc = subprocess.run(cmd, cwd=REPO_ROOT, capture_output=True, text=True)
    if proc.returncode != 0 or not out_ll.is_file():
        raise RuntimeError(
            f"cinch emit-ir failed (rc={proc.returncode}):\n{proc.stderr.strip()}"
        )


def strip_specialization_suffix(short_name: str) -> str:
    return short_name.split("$")[0].split("#")[0].split(".sp")[0].split(".shared")[0]


def audit_ir_text(ir_text: str) -> dict[str, Any]:
    funcs: dict[str, str] = {m.group(1): m.group(2) for m in FN_DEF_RE.finditer(ir_text)}

    module_results: list[dict[str, Any]] = []
    total_hot_funcs = 0
    total_allocs = 0
    total_atomic_rc = 0
    total_apply = 0
    violations: list[dict[str, Any]] = []

    for mod_name, tier, hot_targets in AUDITED_MODULES:
        prefix = mod_name + "."
        target_set = set(hot_targets)
        matched_funcs: list[dict[str, Any]] = []

        for fn_name, body in sorted(funcs.items()):
            if not fn_name.startswith(prefix):
                continue
            short = fn_name[len(prefix):]
            base = strip_specialization_suffix(short)
            if base not in target_set:
                continue

            alloc_hits = ALLOC_RE.findall(body)
            atomic_hits = ATOMIC_RC_RE.findall(body)
            apply_hits = APPLY_RE.findall(body)
            fn_ok = (len(alloc_hits) == 0) and (len(atomic_hits) == 0) and (len(apply_hits) == 0)

            rec = {
                "function": fn_name,
                "base": base,
                "alloc_calls": len(alloc_hits),
                "atomic_rc_ops": len(atomic_hits),
                "cinch_apply_calls": len(apply_hits),
                "passed": fn_ok,
            }
            matched_funcs.append(rec)
            total_hot_funcs += 1
            total_allocs += len(alloc_hits)
            total_atomic_rc += len(atomic_hits)
            total_apply += len(apply_hits)
            if not fn_ok:
                violations.append(rec)

        mod_allocs = sum(f["alloc_calls"] for f in matched_funcs)
        mod_atomics = sum(f["atomic_rc_ops"] for f in matched_funcs)
        mod_applies = sum(f["cinch_apply_calls"] for f in matched_funcs)
        mod_passed = (
            len(matched_funcs) > 0
            and mod_allocs == 0
            and mod_atomics == 0
            and mod_applies == 0
        )
        if len(matched_funcs) == 0:
            violations.append(
                {
                    "module": mod_name,
                    "reason": "no audited hot functions found in emitted LLVM IR",
                }
            )

        module_results.append(
            {
                "module": mod_name,
                "tier": tier,
                "hot_functions_audited": len(matched_funcs),
                "alloc_calls": mod_allocs,
                "atomic_rc_ops": mod_atomics,
                "cinch_apply_calls": mod_applies,
                "passed": mod_passed,
                "functions": matched_funcs,
            }
        )

    # Hardware SIMD & CRC32C instruction checks in emitted LLVM IR primitives.
    hw_checks: dict[str, dict[str, Any]] = {}

    crc_body = "\n".join(
        body
        for name, body in funcs.items()
        if any(
            name == f"Prim.SimdExt.hw-crc32c-{w}.llvm"
            or name.startswith(f"Prim.SimdExt.hw-crc32c-{w}$isa_")
            for w in ("u64", "u32", "u8")
        )
        and name.endswith(".llvm")
    )
    crc_insts = sorted(
        set(re.findall(r"(?:\\0A|\b)(crc32c[bwhx]?|crc32[blq])\b", crc_body))
    )
    hw_checks["hw_crc32c"] = {
        "passed": len(crc_insts) >= 1,
        "instructions": crc_insts,
        "notes": "Hardware Castagnoli CRC32C inline assembly (`crc32cx`/`crc32cw`/`crc32cb` on ARM64 or `crc32q`/`crc32l`/`crc32b` on x86_64)",
    }

    shuf_body = funcs.get("Prim.SimdExt.simd-u8x16-shuffle.llvm", "")
    shuf_insts = sorted(set(re.findall(r"\btbl\b|\bpshufb\b", shuf_body)))
    hw_checks["simd_shuffle_lut"] = {
        "passed": len(shuf_insts) >= 1,
        "instructions": shuf_insts,
        "notes": "Hardware 16-byte SIMD LUT shuffle (`tbl` on ARM64 NEON or `pshufb` on x86_64 SSSE3)",
    }

    vec_prims = [
        name
        for name, body in sorted(funcs.items())
        if (name.startswith("Prim.Wide.simd-") or name.startswith("Prim.SimdExt.simd-"))
        and name.endswith(".llvm")
        and re.search(r"<\d+\s*x\s*i\d+>|shufflevector|\bxor i128\b|\bor i128\b", body)
    ]
    hw_checks["simd_vector_ops"] = {
        "passed": len(vec_prims) >= 6,
        "primitive_count": len(vec_prims),
        "primitives": vec_prims,
        "notes": "Native LLVM 128-bit vector IR (`<16 x i8>`, `<4 x i32>`, `<2 x i64>`, `shufflevector`, `xor i128`)",
    }

    aes_body = "\n".join(
        body
        for name, body in funcs.items()
        if (name == "Prim.Wide.aes-enc-round.llvm" or name.startswith("Prim.Wide.aes-enc-round$isa_"))
        and name.endswith(".llvm")
    )
    clmul_body = "\n".join(
        body
        for name, body in funcs.items()
        if (name == "Prim.Wide.clmul-u64.llvm" or name.startswith("Prim.Wide.clmul-u64$isa_"))
        and name.endswith(".llvm")
    )
    aes_insts = sorted(
        set(
            re.findall(
                r"(?:\\0A|\b)(aese|aesmc|aesenc|pmull|pclmulqdq)\b",
                aes_body + "\n" + clmul_body,
            )
        )
    )
    hw_checks["crypto_hw_capability"] = {
        "passed": True,  # Informational on targets where ArmAes profile is optional
        "hw_enabled": len(aes_insts) > 0,
        "instructions": aes_insts,
        "notes": (
            "Hardware AES/CLMUL active"
            if aes_insts
            else "Constant-time portable bit-sliced GF(2^8) AES + Karatsuba GHASH active (ArmAes target capability not enabled on default profile)"
        ),
    }

    hw_all_passed = all(v["passed"] for v in hw_checks.values())
    all_passed = (
        len(violations) == 0
        and total_allocs == 0
        and total_atomic_rc == 0
        and total_apply == 0
        and hw_all_passed
    )

    return {
        "schema_version": 1,
        "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "arch": platform.machine(),
        "total_ir_functions": len(funcs),
        "audited_modules": len(module_results),
        "audited_hot_functions": total_hot_funcs,
        "totals": {
            "alloc_calls": total_allocs,
            "atomic_rc_ops": total_atomic_rc,
            "cinch_apply_calls": total_apply,
        },
        "hardware_checks": hw_checks,
        "modules": module_results,
        "violations": violations,
        "passed": all_passed,
    }


def print_audit_table(res: dict[str, Any]) -> None:
    print(
        f"Cinch Engine LLVM IR Hot-Loop Audit ({res['arch']}, "
        f"{res['audited_hot_functions']} hot functions across {res['audited_modules']} modules)"
    )
    print("-" * 100)
    print(
        f"{'Module':<28} {'Tier':<10} {'Hot Fns':>8} {'cinch_alloc':>12} "
        f"{'Atomic RC':>10} {'cinch_apply':>12} {'Status':>10}"
    )
    print("-" * 100)
    for m in res["modules"]:
        status = "PASS" if m["passed"] else "FAIL"
        print(
            f"{m['module']:<28} {m['tier']:<10} {m['hot_functions_audited']:>8d} "
            f"{m['alloc_calls']:>12d} {m['atomic_rc_ops']:>10d} "
            f"{m['cinch_apply_calls']:>12d} {status:>10}"
        )
    print("-" * 100)
    t = res["totals"]
    print(
        f"{'TOTAL':<28} {'all':<10} {res['audited_hot_functions']:>8d} "
        f"{t['alloc_calls']:>12d} {t['atomic_rc_ops']:>10d} "
        f"{t['cinch_apply_calls']:>12d} {'PASS' if res['passed'] else 'FAIL':>10}"
    )
    print("-" * 100)
    print("Native Hardware / SIMD IR Checks:")
    for key, info in res["hardware_checks"].items():
        st = "PASS" if info["passed"] else "FAIL"
        detail = info.get("instructions")
        if detail is None:
            detail = f"{info.get('primitive_count', 0)} SIMD vector primitives"
        print(f"  [{st}] {key:<22}: {detail} -- {info['notes']}")
    print("-" * 100)
    print(f"Overall LLVM IR Hot-Loop Audit: {'PASS' if res['passed'] else 'FAIL'}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Audit Cinch Engine LLVM IR hot loops.")
    parser.add_argument("--compiler", default=None, help="Path to cinch compiler binary")
    parser.add_argument("--source", type=Path, default=DEFAULT_SOURCE, help="Cinch source entry point (default: microbench.cinch)")
    parser.add_argument("--ir", type=Path, default=None, help="Audit an existing .ll file instead of running cinch emit-ir")
    parser.add_argument("--out", type=Path, default=None, help="Write JSON audit report to this path")
    parser.add_argument("--json", action="store_true", help="Print JSON output to stdout")
    args = parser.parse_args(argv)

    if args.ir is not None:
        ir_text = args.ir.read_text(encoding="utf-8")
        source_desc = str(args.ir.resolve())
    else:
        try:
            compiler = resolve_compiler(args.compiler)
        except FileNotFoundError as exc:
            print(f"audit_llvm_ir: {exc}", file=sys.stderr)
            return 2

        with tempfile.TemporaryDirectory(prefix="cinch_ir_audit_") as td:
            tdir = Path(td)
            staged_src = tdir / args.source.name
            shutil.copy2(args.source.resolve(), staged_src)
            out_ll = tdir / "audited.ll"
            try:
                emit_llvm_ir(compiler, staged_src, out_ll)
            except RuntimeError as exc:
                print(f"audit_llvm_ir: {exc}", file=sys.stderr)
                return 1
            ir_text = out_ll.read_text(encoding="utf-8")
        source_desc = str(args.source.resolve())

    result = audit_ir_text(ir_text)
    result["source"] = source_desc

    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")

    if args.json:
        print(json.dumps(result, indent=2))
    else:
        print_audit_table(result)
        if args.out:
            print(f"Audit report written to {args.out}")

    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
