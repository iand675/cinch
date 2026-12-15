"""CLI entrypoint and binary/stdlib discovery for Cinch E2E runner."""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import Any, Optional

# Support direct execution (`python3 runner/main.py`) as well as `-m runner.main`.
if __package__ in (None, ""):
    _RUNNER_DIR = Path(__file__).resolve().parent
    sys.path.insert(0, str(_RUNNER_DIR.parent))
    __package__ = "runner"

from . import VALID_FEATURES
from .assertions import evaluate_case
from .exec_driver import (
    ExecResult,
    cleanup_workspace,
    execute_case,
    materialize_workspace,
)
from .schema import SchemaError, TestCase, load_all_cases, load_cases_from_file
from .self_check import run_self_check


def find_repo_roots(suite_dir: Path) -> list[Path]:
    """Return active workspace root followed by sibling main checkout if present."""
    roots: list[Path] = []
    seen: set[Path] = set()

    cur = suite_dir.resolve()
    workspace_root: Optional[Path] = None
    for candidate in (cur, *cur.parents):
        if (candidate / "seed" / "Cargo.toml").is_file() or (
            candidate / "tests" / "e2e_v03"
        ).is_dir():
            workspace_root = candidate
            break
    if workspace_root is None:
        workspace_root = suite_dir.resolve().parent.parent

    resolved_ws = workspace_root.resolve()
    roots.append(resolved_ws)
    seen.add(resolved_ws)

    sibling_main = (resolved_ws.parent / "designing-a-safe-language").resolve()
    if sibling_main.is_dir() and sibling_main not in seen:
        roots.append(sibling_main)
        seen.add(sibling_main)

    return roots


def probe_cli_capable(binary: Path) -> bool:
    """Return True if binary supports the end-user subcommand CLI."""
    if not binary.is_file() or not os.access(binary, os.X_OK):
        return False
    try:
        proc = subprocess.run(
            [str(binary), "--help"],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=5.0,
        )
    except (OSError, subprocess.SubprocessError):
        return False
    combined = (
        proc.stdout.decode("utf-8", errors="replace")
        + "\n"
        + proc.stderr.decode("utf-8", errors="replace")
    )
    return "usage:" in combined.lower()


def resolve_compiler(explicit_compiler: Optional[str], suite_dir: Path) -> str:
    """Resolve the `cinch` compiler binary using strict precedence + CLI probe."""
    explicit_sources: list[tuple[str, str]] = []
    if explicit_compiler:
        explicit_sources.append(("--compiler", explicit_compiler))
    elif os.environ.get("CINCH_BIN"):
        explicit_sources.append(("CINCH_BIN", os.environ["CINCH_BIN"]))
    elif os.environ.get("CINCH_TEST_COMPILER"):
        explicit_sources.append(
            ("CINCH_TEST_COMPILER", os.environ["CINCH_TEST_COMPILER"])
        )

    if explicit_sources:
        source_name, raw_path = explicit_sources[0]
        p = Path(raw_path)
        if not p.is_file() or not os.access(p, os.X_OK):
            raise RuntimeError(
                f"{source_name} binary does not exist or is not executable: {raw_path}"
            )
        if not probe_cli_capable(p):
            raise RuntimeError(
                f"{source_name} ({raw_path}): binary appears to be a staged frontend "
                "without subcommand CLI (run with seed CLI or post-R5 stage3)"
            )
        return str(p.resolve())

    roots = find_repo_roots(suite_dir)
    for root in roots:
        ordered_candidates: list[Path] = [
            root / "build" / "modules" / "cinch",
            root / "build" / "bootstrap" / "stage3" / "cinch",
        ]

        release_bin = root / "seed" / "target" / "release" / "cinch"
        debug_bin = root / "seed" / "target" / "debug" / "cinch"
        seed_bins: list[tuple[int, int, Path]] = []
        for tie_rank, cand in ((1, release_bin), (0, debug_bin)):
            if cand.is_file() and os.access(cand, os.X_OK):
                try:
                    mtime_ns = cand.stat().st_mtime_ns
                except OSError:
                    mtime_ns = 0
                seed_bins.append((mtime_ns, tie_rank, cand))
        seed_bins.sort(reverse=True)
        for _, _, cand in seed_bins:
            ordered_candidates.append(cand)

        ordered_candidates.append(root / "build" / "bootstrap" / "stage0" / "cinch")

        for cand in ordered_candidates:
            if probe_cli_capable(cand):
                return str(cand.resolve())

    which_cinch = shutil.which("cinch")
    if which_cinch:
        p = Path(which_cinch)
        if probe_cli_capable(p):
            return str(p.resolve())

    raise RuntimeError(
        "Unable to locate a CLI-capable `cinch` compiler binary. "
        "Pass --compiler <path> or set CINCH_BIN."
    )


def resolve_base(explicit_base: Optional[str], suite_dir: Path) -> str:
    """Resolve CINCH_BASE stdlib root containing cinch-base.cinchpkg."""
    candidates: list[tuple[str, Path]] = []
    if explicit_base:
        candidates.append(("--base", Path(explicit_base)))
    elif os.environ.get("CINCH_BASE"):
        candidates.append(("CINCH_BASE", Path(os.environ["CINCH_BASE"])))
    elif os.environ.get("CINCH_STDLIB"):
        candidates.append(("CINCH_STDLIB", Path(os.environ["CINCH_STDLIB"])))
    else:
        for root in find_repo_roots(suite_dir):
            candidates.append((f"{root.name}/seed/prelude", root / "seed" / "prelude"))

    for source_name, cand in candidates:
        manifest = cand / "cinch-base.cinchpkg"
        if manifest.is_file():
            return str(cand.resolve())
        if explicit_base or os.environ.get("CINCH_BASE") or os.environ.get("CINCH_STDLIB"):
            raise RuntimeError(
                f"{source_name} ({cand}) does not contain cinch-base.cinchpkg"
            )

    raise RuntimeError(
        "Unable to locate stdlib root containing cinch-base.cinchpkg. "
        "Pass --base <path> or set CINCH_BASE."
    )


def _run_single_case(
    case: TestCase,
    *,
    cases_dir: Path,
    cinch: str,
    base: str,
    default_timeout_sec: float,
    keep_tmp: bool,
) -> dict[str, Any]:
    ws = ""
    start = time.monotonic()
    try:
        ws = materialize_workspace(case, cases_dir)
        result: ExecResult = execute_case(
            case,
            ws=ws,
            cinch=cinch,
            base=base,
            default_timeout_sec=default_timeout_sec,
        )
        failures = evaluate_case(case, result, cinch=cinch, base=base)
        passed = not failures
        return {
            "id": case.id,
            "tier": case.tier,
            "features": list(case.features),
            "title": case.title,
            "kind": case.kind,
            "passed": passed,
            "failures": failures,
            "exit_code": result.exit_code,
            "timed_out": result.timed_out,
            "duration_ms": round(result.duration_ms, 2),
            "command": result.command,
            "stdout": result.stdout,
            "stderr": result.stderr,
            "workspace": ws if keep_tmp else None,
        }
    except Exception as exc:
        return {
            "id": case.id,
            "tier": case.tier,
            "features": list(case.features),
            "title": case.title,
            "kind": case.kind,
            "passed": False,
            "failures": [f"runner exception: {type(exc).__name__}: {exc}"],
            "exit_code": -1,
            "timed_out": False,
            "duration_ms": round((time.monotonic() - start) * 1000.0, 2),
            "command": [],
            "stdout": "",
            "stderr": "",
            "workspace": ws if keep_tmp else None,
        }
    finally:
        if ws and not keep_tmp:
            cleanup_workspace(ws)


def _parse_features(raw_features: Optional[list[str]]) -> set[str]:
    selected: set[str] = set()
    if not raw_features:
        return selected
    for item in raw_features:
        for part in item.split(","):
            feat = part.strip().upper()
            if not feat:
                continue
            if feat not in VALID_FEATURES:
                raise ValueError(
                    f"Unknown feature {feat!r}; expected one of {VALID_FEATURES[0]}..{VALID_FEATURES[-1]}"
                )
            selected.add(feat)
    return selected


def build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="run.sh",
        description="Opaque-box E2E test suite runner for Cinch",
    )
    parser.add_argument("--compiler", help="Path to `cinch` compiler binary")
    parser.add_argument("--base", help="Path to CINCH_BASE stdlib directory")
    parser.add_argument(
        "--tier",
        choices=("1", "2", "3", "4", "all"),
        default="all",
        help="Select tier to execute (default: all)",
    )
    parser.add_argument(
        "--feature",
        action="append",
        help="Filter cases by feature code (e.g. F01, repeatable or comma-separated)",
    )
    parser.add_argument(
        "--filter",
        dest="substr_filter",
        help="Filter cases by case-insensitive substring in id or title",
    )
    parser.add_argument(
        "--case",
        action="append",
        dest="case_files",
        help="Run cases from a specific JSON case file",
    )
    parser.add_argument(
        "--canary",
        action="store_true",
        help="Run runner/canary_smoke.json",
    )
    parser.add_argument(
        "--self-check",
        action="store_true",
        help="Validate runner syntax, zero leakage, case schemas, and coverage",
    )
    parser.add_argument(
        "--allow-empty-cases",
        action="store_true",
        help="Allow --self-check to pass before tier case thresholds are populated",
    )
    parser.add_argument(
        "--jobs",
        type=int,
        default=1,
        help="Number of parallel worker threads (default: 1)",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=30.0,
        help="Default per-case timeout in seconds (default: 30.0)",
    )
    parser.add_argument("--report", help="Write JSON execution report to path")
    parser.add_argument(
        "--keep-tmp",
        action="store_true",
        help="Keep isolated temp workspaces after execution",
    )
    parser.add_argument(
        "-v",
        "--verbose",
        action="store_true",
        help="Print command lines and captured stdout/stderr",
    )
    return parser


def main(argv: Optional[list[str]] = None) -> int:
    suite_dir = Path(__file__).resolve().parent.parent
    cases_dir = suite_dir / "cases"
    args = build_arg_parser().parse_args(argv)

    if args.self_check:
        return run_self_check(suite_dir, allow_empty_cases=args.allow_empty_cases)

    try:
        feature_filter = _parse_features(args.feature)
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    if args.jobs < 1:
        print("error: --jobs must be >= 1", file=sys.stderr)
        return 2

    try:
        cinch = resolve_compiler(args.compiler, suite_dir)
        base = resolve_base(args.base, suite_dir)
    except RuntimeError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    try:
        cases: list[TestCase] = []
        if args.canary or args.case_files:
            paths: list[Path] = []
            if args.canary:
                paths.append(suite_dir / "runner" / "canary_smoke.json")
            for raw_p in args.case_files or []:
                p = Path(raw_p)
                if not p.is_absolute() and not p.exists():
                    alt = suite_dir / raw_p
                    if alt.exists():
                        p = alt
                paths.append(p)
            for p in paths:
                cases.extend(load_cases_from_file(p, cases_dir))
        else:
            cases = load_all_cases(cases_dir)
    except SchemaError as exc:
        print(f"schema error: {exc}", file=sys.stderr)
        return 2

    if args.tier != "all" and not (args.canary or args.case_files):
        tier_num = int(args.tier)
        cases = [c for c in cases if c.tier == tier_num]
    if feature_filter:
        cases = [c for c in cases if any(f in feature_filter for f in c.features)]
    if args.substr_filter:
        needle = args.substr_filter.lower()
        cases = [
            c
            for c in cases
            if needle in c.id.lower() or needle in c.title.lower()
        ]

    if not cases:
        print("error: no test cases selected.", file=sys.stderr)
        return 1

    print(f"Compiler: {cinch}")
    print(f"CINCH_BASE: {base}")
    print(f"Running {len(cases)} test case(s) with jobs={args.jobs} ...")

    results_by_idx: dict[int, dict[str, Any]] = {}
    if args.jobs == 1 or len(cases) == 1:
        for idx, case in enumerate(cases):
            results_by_idx[idx] = _run_single_case(
                case,
                cases_dir=cases_dir,
                cinch=cinch,
                base=base,
                default_timeout_sec=args.timeout,
                keep_tmp=args.keep_tmp,
            )
    else:
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            fut_to_idx = {
                pool.submit(
                    _run_single_case,
                    case,
                    cases_dir=cases_dir,
                    cinch=cinch,
                    base=base,
                    default_timeout_sec=args.timeout,
                    keep_tmp=args.keep_tmp,
                ): idx
                for idx, case in enumerate(cases)
            }
            for fut in as_completed(fut_to_idx):
                idx = fut_to_idx[fut]
                results_by_idx[idx] = fut.result()

    ordered_results = [results_by_idx[i] for i in range(len(cases))]
    passed_count = sum(1 for r in ordered_results if r["passed"])
    failed_count = len(ordered_results) - passed_count

    for res in ordered_results:
        status = "PASS" if res["passed"] else "FAIL"
        print(
            f"[{status}] {res['id']} ({res['kind']}, {res['duration_ms']:.1f}ms): {res['title']}"
        )
        if not res["passed"] or args.verbose:
            if res["command"]:
                print(f"  cmd: {' '.join(res['command'])}")
            if res["workspace"]:
                print(f"  workspace: {res['workspace']}")
            if not res["passed"]:
                print(f"  exit_code: {res['exit_code']}")
                for f in res["failures"]:
                    print(f"  reason: {f}")
            if res["stdout"].strip():
                print("  stdout:")
                for line in res["stdout"].rstrip().splitlines():
                    print(f"    {line}")
            if res["stderr"].strip():
                print("  stderr:")
                for line in res["stderr"].rstrip().splitlines():
                    print(f"    {line}")

    if args.report:
        report_path = Path(args.report)
        report_path.parent.mkdir(parents=True, exist_ok=True)
        report_payload = {
            "compiler": cinch,
            "base": base,
            "summary": {
                "total": len(ordered_results),
                "passed": passed_count,
                "failed": failed_count,
            },
            "results": ordered_results,
        }
        report_path.write_text(
            json.dumps(report_payload, indent=2) + "\n", encoding="utf-8"
        )

    print(f"\nSummary: {passed_count}/{len(ordered_results)} passed, {failed_count} failed.")
    return 0 if failed_count == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
