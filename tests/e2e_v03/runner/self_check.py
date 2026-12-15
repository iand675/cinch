"""Structural, schema, leakage, and coverage self-checks for tests/e2e_v03/."""

from __future__ import annotations

import os
import py_compile
from collections import Counter
from pathlib import Path

from . import VALID_FEATURES
from .schema import SchemaError, load_all_cases, load_cases_from_file

_FORBIDDEN_INTERNAL_REFS = (
    "seed/" + "src",
    "seed/" + "tests",
    "compiler/" + "Cinch",
    "tools/" + "cinch-bootstrap",
)


def run_self_check(suite_dir: Path, *, allow_empty_cases: bool = False) -> int:
    """Run all structural and schema checks. Returns 0 on pass, 1 on fail."""
    runner_dir = suite_dir / "runner"
    cases_dir = suite_dir / "cases"
    run_sh = suite_dir / "run.sh"
    canary_file = runner_dir / "canary_smoke.json"

    failures: list[str] = []
    warnings: list[str] = []
    checks: list[tuple[str, bool, str]] = []

    # 1. py_compile on runner/*.py
    py_files = sorted(runner_dir.glob("*.py"))
    py_ok = True
    py_msg = f"compiled {len(py_files)} Python modules"
    for py_file in py_files:
        try:
            py_compile.compile(str(py_file), doraise=True)
        except py_compile.PyCompileError as exc:
            py_ok = False
            py_msg = f"{py_file.name}: {exc}"
            failures.append(f"py_compile failed for {py_file}: {exc}")
            break
    checks.append(("py_compile", py_ok, py_msg))

    # 2. run.sh exists and is executable
    sh_ok = run_sh.is_file() and os.access(run_sh, os.X_OK)
    sh_msg = str(run_sh) if sh_ok else f"missing or not executable: {run_sh}"
    if not sh_ok:
        failures.append(sh_msg)
    checks.append(("run.sh executable", sh_ok, sh_msg))

    # 3. Zero repo leakage check on runner/*.py, canary_smoke.json, and cases/
    leak_ok = True
    leak_details: list[str] = []
    for py_file in py_files:
        text = py_file.read_text(encoding="utf-8", errors="replace")
        for forbidden in _FORBIDDEN_INTERNAL_REFS:
            if forbidden in text:
                leak_ok = False
                leak_details.append(f"{py_file.name} references {forbidden!r}")
    if canary_file.is_file():
        text = canary_file.read_text(encoding="utf-8", errors="replace")
        for forbidden in _FORBIDDEN_INTERNAL_REFS:
            if forbidden in text:
                leak_ok = False
                leak_details.append(
                    f"runner/{canary_file.name} references {forbidden!r}"
                )
    cases_root = cases_dir.resolve()
    if cases_dir.is_dir():
        for entry in sorted(cases_dir.rglob("*")):
            if entry.is_symlink():
                resolved = entry.resolve()
                if resolved != cases_root and cases_root not in resolved.parents:
                    leak_ok = False
                    leak_details.append(
                        f"symlink {entry} resolves outside cases/: {resolved}"
                    )
                    continue
            if entry.is_file() and entry.suffix == ".json":
                text = entry.read_text(encoding="utf-8", errors="replace")
                for forbidden in _FORBIDDEN_INTERNAL_REFS:
                    if forbidden in text:
                        leak_ok = False
                        rel = entry.relative_to(suite_dir).as_posix()
                        leak_details.append(f"{rel} references {forbidden!r}")
    if not leak_ok:
        failures.extend(leak_details)
    checks.append(
        (
            "zero repo leakage",
            leak_ok,
            "clean" if leak_ok else "; ".join(leak_details),
        )
    )

    # 4. Validate canary_smoke.json
    canary_ok = canary_file.is_file()
    canary_msg = "missing runner/canary_smoke.json"
    canary_ids: set[str] = set()
    if canary_ok:
        try:
            canary_cases = load_cases_from_file(canary_file, cases_dir)
            if not canary_cases:
                canary_ok = False
                canary_msg = "canary_smoke.json has 0 cases"
            else:
                canary_ids = {c.id for c in canary_cases}
                canary_msg = f"valid ({len(canary_cases)} case: {', '.join(sorted(canary_ids))})"
        except SchemaError as exc:
            canary_ok = False
            canary_msg = str(exc)
    if not canary_ok:
        failures.append(f"canary_smoke.json: {canary_msg}")
    checks.append(("canary_smoke.json", canary_ok, canary_msg))

    # 5. Load & validate all cases under cases/tier{1,2,3,4}/*.json
    cases = []
    schema_ok = True
    schema_msg = ""
    try:
        cases = load_all_cases(cases_dir)
        for c in cases:
            if c.id in canary_ids:
                raise SchemaError(f"Case ID {c.id!r} collides with canary_smoke.json")
        schema_msg = f"validated {len(cases)} cases across tiers 1-4"
    except SchemaError as exc:
        schema_ok = False
        schema_msg = str(exc)
        failures.append(f"schema validation: {exc}")
    checks.append(("cases schema & unique IDs", schema_ok, schema_msg))

    # 6. Coverage thresholds
    tier_counts: Counter[int] = Counter()
    tier1_feat: Counter[str] = Counter()
    tier2_feat: Counter[str] = Counter()
    for c in cases:
        tier_counts[c.tier] += 1
        if c.tier == 1:
            for f in c.features:
                tier1_feat[f] += 1
        elif c.tier == 2:
            for f in c.features:
                tier2_feat[f] += 1

    cov_summary = (
        f"total={len(cases)} "
        f"(T1={tier_counts[1]}, T2={tier_counts[2]}, T3={tier_counts[3]}, T4={tier_counts[4]})"
    )
    if allow_empty_cases:
        checks.append(
            ("coverage thresholds", True, f"allow-empty-cases mode: {cov_summary}")
        )
    else:
        cov_ok = True
        cov_errs: list[str] = []
        for feat in VALID_FEATURES:
            if tier1_feat[feat] < 5:
                cov_ok = False
                cov_errs.append(f"Tier 1 {feat}={tier1_feat[feat]} (<5)")
            elif tier1_feat[feat] < 6:
                warnings.append(f"Tier 1 {feat}={tier1_feat[feat]} (below target 6)")
            if tier2_feat[feat] < 5:
                cov_ok = False
                cov_errs.append(f"Tier 2 {feat}={tier2_feat[feat]} (<5)")
            elif tier2_feat[feat] < 6:
                warnings.append(f"Tier 2 {feat}={tier2_feat[feat]} (below target 6)")
        if tier_counts[3] < 21:
            cov_ok = False
            cov_errs.append(f"Tier 3={tier_counts[3]} (<21)")
        elif tier_counts[3] < 25:
            warnings.append(f"Tier 3={tier_counts[3]} (below target 25)")
        if tier_counts[4] < 10:
            cov_ok = False
            cov_errs.append(f"Tier 4={tier_counts[4]} (<10)")
        elif tier_counts[4] < 12:
            warnings.append(f"Tier 4={tier_counts[4]} (below target 12)")
        if len(cases) < 240:
            cov_ok = False
            cov_errs.append(f"total={len(cases)} (<240)")

        if not cov_ok:
            failures.extend(cov_errs)
            checks.append(("coverage thresholds", False, "; ".join(cov_errs)))
        else:
            checks.append(("coverage thresholds", True, cov_summary))

    print("=== E2E Self-Check ===")
    for name, ok, msg in checks:
        tag = "PASS" if ok else "FAIL"
        print(f"[{tag}] {name}: {msg}")
    for w in warnings:
        print(f"[WARN] {w}")

    if failures:
        print(f"\nSelf-check FAILED ({len(failures)} issue(s)).")
        return 1
    print("\nSelf-check PASSED.")
    return 0
