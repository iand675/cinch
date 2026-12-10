#!/usr/bin/env python3
"""Historical feature-benchmark helpers; not part of the supported toolchain.

The public standard-library benchmark and comparison commands are native Rust
tools exposed by stdlib-bench.sh and stdlib-bench-compare.sh. Retained one-off
qualification experiments import these source/closure helpers independently.
"""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
PRELUDE = ROOT / "seed/prelude"
WORKLOADS = (
    "hex-encode", "hex-decode", "base32-encode", "base32-decode",
    "base64-encode", "base64-decode", "adler32", "crc32", "crc32c",
    "crc64", "fnv32a", "fnv64a", "binary", "varint",
    "stream-copy-buffer", "stream-copy-discard", "stream-read-all",
    "ascii85-encode", "ascii85-decode", "ascii85-stream-encode", "ascii85-stream-decode",
    "utf16le-encode", "utf16le-decode", "utf16be-encode", "utf16be-decode",
    "word-add64", "word-mul64", "word-div64", "word-bits64", "word-load", "word-div64-proven",
    "fnv128", "fnv128a",
    "hex-append-encode", "hex-append-decode", "hex-into-encode", "hex-into-decode",
    "hex-dump", "hex-stream-encode", "hex-stream-decode", "hex-stream-dump",
    "hex-bytes-encode", "hex-prefix-decode",
    "ascii85-bytes-encode", "ascii85-into-encode", "ascii85-into-decode", "ascii85-prefix-decode",
    "ascii85-controls-decode", "ascii85-controls-prefix-decode", "ascii85-offset-decode",
    "fnv-state32", "fnv-state32a", "fnv-state64", "fnv-state64a", "fnv-state128", "fnv-state128a",
    "fnv-roundtrip32", "fnv-roundtrip32a", "fnv-roundtrip64", "fnv-roundtrip64a", "fnv-roundtrip128", "fnv-roundtrip128a",
    "fnv-stream32", "fnv-stream32a", "fnv-stream64", "fnv-stream64a", "fnv-stream128", "fnv-stream128a",
    "adler32-state", "adler32-roundtrip", "adler32-stream", "adler32-stream4096",
    "crc64-table", "crc64-state", "crc64-roundtrip", "crc64-stream", "crc64-stream4096", "crc64-table-build",
    "sha256", "sha224", "sha256-state", "sha224-state", "sha256-roundtrip", "sha224-roundtrip",
    "sha256-stream", "sha224-stream", "sha256-stream4096", "sha224-stream4096", "sha256-runtime",
)

# Historical feature benchmark scripts import this source and the closure helpers.
# The supported benchmark CLI is tooling/stdlib-bench.sh, implemented in Rust.
SOURCE = (ROOT / "tooling/stdlib-bench.cinch").read_text()

# Resolve names once before the timer. The measured dispatch uses an unboxed
# code, so tiny word operations are not dominated by repeated text comparisons.
resolver = ["  -- | Resolve a validated workload name outside the measured interval.",
            "  workload-code :: String -> U32", "  workload-code mode ="]
for code, name in enumerate(WORKLOADS):
    SOURCE = SOURCE.replace(f"__CODE_{name}__", str(code))
    resolver.append(f'    {"if" if code == 0 else "else if"} mode == "{name}" then {code}')
resolver.append("    else 4294967295")
SOURCE = SOURCE.replace("  -- | Time only the repeated workload", "\n".join(resolver) + "\n\n  -- | Time only the repeated workload")


def source_closure(entry: str, overrides: dict[str, Path] | None = None) -> dict[str, Path]:
    """Resolve source-distributed imports without duplicating embedded modules."""
    overrides = overrides or {}
    embedded = {m.get("name") or m["path"].removesuffix(".cinch") for m in tomllib.loads((PRELUDE / "cinch-base.toml").read_text())["modules"]}
    found: dict[str, Path] = {}

    def visit(text: str) -> None:
        for name in re.findall(r"^\s*import\s+([A-Z][\w.]*)", text, re.M):
            if name in embedded or name in found:
                continue
            path = overrides.get(name, PRELUDE / (name.replace(".", "/") + ".cinch"))
            if not path.exists():
                raise ValueError(f"missing source dependency {name}")
            found[name] = path
            visit(path.read_text())

    visit(entry)
    unused = set(overrides) - set(found)
    if unused:
        raise ValueError(f"source overrides must name reachable source-distributed modules: {sorted(unused)}")
    return found


def digest(path: Path) -> str:
    """Identify the exact compiler or library bytes used for a measurement."""
    return hashlib.sha256(path.read_bytes()).hexdigest()


def source_digest(paths: list[Path]) -> str:
    """Hash sorted relative source names and contents, including uncommitted fixes."""
    result = hashlib.sha256()
    for path in sorted(paths):
        result.update(str(path.relative_to(ROOT)).encode() + b"\0")
        result.update(path.read_bytes())
        result.update(b"\0")
    return result.hexdigest()


def run(args: list[str], **kwargs) -> subprocess.CompletedProcess[str]:
    """Run a bounded tool invocation and surface failures rather than partial results."""
    result = subprocess.run(args, capture_output=True, text=True, timeout=300, **kwargs)
    if result.returncode:
        raise RuntimeError(f"command failed ({result.returncode}): {args}\n{result.stderr}")
    return result


