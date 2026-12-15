"""Test case schema, discovery, and validation for Cinch E2E tests."""

from __future__ import annotations

import json
import os
import re
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from typing import Any, Optional

from . import VALID_FEATURES, VALID_KINDS, VALID_TIERS

ID_REGEX = re.compile(r"^T[1-4]-[A-Z0-9]+-[0-9]{2,}$")

ALLOWED_CASE_KEYS = frozenset(
    {
        "id",
        "tier",
        "features",
        "title",
        "kind",
        "files",
        "fixture_dir",
        "args",
        "git_init",
        "git_commits",
        "lsp_requests",
        "stdin",
        "env",
        "timeout_sec",
        "expect",
    }
)

ALLOWED_EXPECT_KEYS = frozenset(
    {
        "exit_code",
        "stdout_contains",
        "stdout_not_contains",
        "stdout_regex",
        "stderr_contains",
        "stderr_not_contains",
        "stderr_regex",
        "output_contains",
        "output_not_contains",
        "output_regex",
        "diagnostic_codes",
        "json_checks",
        "sarif_checks",
        "lsp_checks",
        "file_checks",
    }
)

ALLOWED_FILE_CHECK_KEYS = frozenset(
    {
        "exists",
        "contains",
        "not_contains",
        "regex",
        "json_checks",
    }
)


class SchemaError(ValueError):
    """Raised when a test case file fails schema validation."""


@dataclass(frozen=True)
class GitCommitSpec:
    message: str
    files: dict[str, Optional[str]]


@dataclass(frozen=True)
class TestCase:
    id: str
    tier: int
    features: tuple[str, ...]
    title: str
    kind: str
    files: dict[str, str] = field(default_factory=dict)
    fixture_dir: Optional[str] = None
    args: tuple[str, ...] = ()
    git_init: bool = False
    git_commits: tuple[GitCommitSpec, ...] = ()
    lsp_requests: tuple[dict[str, Any], ...] = ()
    stdin: Optional[str] = None
    env: dict[str, str] = field(default_factory=dict)
    timeout_sec: Optional[float] = None
    expect: dict[str, Any] = field(default_factory=dict)
    source_file: str = ""


def is_safe_relpath(rel_path: str) -> bool:
    """Return True if rel_path is a safe relative path without traversal."""
    if not isinstance(rel_path, str) or not rel_path:
        return False
    if "\x00" in rel_path:
        return False
    if rel_path.startswith("/") or rel_path.startswith("\\"):
        return False
    if re.match(r"^[A-Za-z]:", rel_path):
        return False
    normalized = rel_path.replace("\\", "/")
    parts = normalized.split("/")
    if any(part in ("", ".", "..") for part in parts):
        return False
    posix = PurePosixPath(normalized)
    if posix.is_absolute():
        return False
    return True


def _validate_str_list(val: Any, ctx: str, *, regex_compile: bool = False) -> None:
    if not isinstance(val, list):
        raise SchemaError(f"{ctx}: expected list of strings")
    for idx, item in enumerate(val):
        if not isinstance(item, str):
            raise SchemaError(f"{ctx}[{idx}]: expected string")
        if regex_compile:
            try:
                re.compile(item)
            except re.error as exc:
                raise SchemaError(f"{ctx}[{idx}]: invalid regex {item!r}: {exc}") from exc


def _validate_expect(expect: Any, ctx: str) -> dict[str, Any]:
    if not isinstance(expect, dict):
        raise SchemaError(f"{ctx}.expect: must be a JSON object")
    unknown = set(expect.keys()) - ALLOWED_EXPECT_KEYS
    if unknown:
        raise SchemaError(f"{ctx}.expect: unknown keys {sorted(unknown)}")

    if "exit_code" in expect:
        ec = expect["exit_code"]
        if isinstance(ec, bool):
            raise SchemaError(f"{ctx}.expect.exit_code: bool is not valid")
        if isinstance(ec, int):
            pass
        elif isinstance(ec, str):
            if ec not in ("nonzero", "zero"):
                raise SchemaError(
                    f"{ctx}.expect.exit_code: string must be 'nonzero' or 'zero'"
                )
        elif isinstance(ec, list):
            if not ec or not all(
                isinstance(x, int) and not isinstance(x, bool) for x in ec
            ):
                raise SchemaError(
                    f"{ctx}.expect.exit_code: list must be non-empty list of ints"
                )
        else:
            raise SchemaError(
                f"{ctx}.expect.exit_code: expected int, 'nonzero', 'zero', or list[int]"
            )

    for key in (
        "stdout_contains",
        "stdout_not_contains",
        "stderr_contains",
        "stderr_not_contains",
        "output_contains",
        "output_not_contains",
        "diagnostic_codes",
    ):
        if key in expect:
            _validate_str_list(expect[key], f"{ctx}.expect.{key}")

    for key in ("stdout_regex", "stderr_regex", "output_regex"):
        if key in expect:
            _validate_str_list(expect[key], f"{ctx}.expect.{key}", regex_compile=True)

    if "json_checks" in expect:
        jc = expect["json_checks"]
        if isinstance(jc, dict):
            pass
        elif isinstance(jc, list):
            for idx, item in enumerate(jc):
                if not isinstance(item, dict) or "path" not in item:
                    raise SchemaError(
                        f"{ctx}.expect.json_checks[{idx}]: must be object with 'path'"
                    )
        else:
            raise SchemaError(f"{ctx}.expect.json_checks: expected list or object")

    if "sarif_checks" in expect:
        sc = expect["sarif_checks"]
        if not isinstance(sc, dict):
            raise SchemaError(f"{ctx}.expect.sarif_checks: expected object")
        for int_key in ("min_results", "max_results"):
            if int_key in sc:
                val = sc[int_key]
                if isinstance(val, bool) or not isinstance(val, int) or val < 0:
                    raise SchemaError(
                        f"{ctx}.expect.sarif_checks.{int_key}: expected non-negative int"
                    )
        if "has_code_flows" in sc and not isinstance(sc["has_code_flows"], bool):
            raise SchemaError(
                f"{ctx}.expect.sarif_checks.has_code_flows: expected bool"
            )
        if "file" in sc and (not isinstance(sc["file"], str) or not is_safe_relpath(sc["file"])):
            raise SchemaError(
                f"{ctx}.expect.sarif_checks.file: expected safe relative path"
            )
        if "rule_ids" in sc:
            _validate_str_list(sc["rule_ids"], f"{ctx}.expect.sarif_checks.rule_ids")
        if "code_flow_contains" in sc:
            _validate_str_list(
                sc["code_flow_contains"],
                f"{ctx}.expect.sarif_checks.code_flow_contains",
            )
        if "checks" in sc:
            if not isinstance(sc["checks"], list) or not all(
                isinstance(c, dict) and "path" in c for c in sc["checks"]
            ):
                raise SchemaError(
                    f"{ctx}.expect.sarif_checks.checks: expected list of check objects"
                )

    if "lsp_checks" in expect:
        lc = expect["lsp_checks"]
        if not isinstance(lc, dict):
            raise SchemaError(f"{ctx}.expect.lsp_checks: expected object")
        if "diagnostics" in lc:
            if not isinstance(lc["diagnostics"], list) or not all(
                isinstance(d, dict) and "uri" in d for d in lc["diagnostics"]
            ):
                raise SchemaError(
                    f"{ctx}.expect.lsp_checks.diagnostics: expected list of objects with 'uri'"
                )

    if "file_checks" in expect:
        fc = expect["file_checks"]
        if not isinstance(fc, dict):
            raise SchemaError(f"{ctx}.expect.file_checks: expected object")
        for rel_path, spec in fc.items():
            if not is_safe_relpath(rel_path):
                raise SchemaError(
                    f"{ctx}.expect.file_checks: unsafe path {rel_path!r}"
                )
            if not isinstance(spec, dict):
                raise SchemaError(
                    f"{ctx}.expect.file_checks[{rel_path!r}]: expected object"
                )
            bad = set(spec.keys()) - ALLOWED_FILE_CHECK_KEYS
            if bad:
                raise SchemaError(
                    f"{ctx}.expect.file_checks[{rel_path!r}]: unknown keys {sorted(bad)}"
                )
            for skey in ("contains", "not_contains"):
                if skey in spec:
                    _validate_str_list(
                        spec[skey],
                        f"{ctx}.expect.file_checks[{rel_path!r}].{skey}",
                    )
            if "regex" in spec:
                _validate_str_list(
                    spec["regex"],
                    f"{ctx}.expect.file_checks[{rel_path!r}].regex",
                    regex_compile=True,
                )

    return expect


def validate_case(
    raw: Any,
    source_file: str,
    cases_dir: Path,
    *,
    expected_tier: Optional[int] = None,
) -> TestCase:
    """Validate a raw JSON object and return a normalized TestCase."""
    if not isinstance(raw, dict):
        raise SchemaError(f"{source_file}: test case must be a JSON object")

    unknown = set(raw.keys()) - ALLOWED_CASE_KEYS
    if unknown:
        raise SchemaError(f"{source_file}: unknown case keys {sorted(unknown)}")

    case_id = raw.get("id")
    if not isinstance(case_id, str) or not ID_REGEX.match(case_id):
        raise SchemaError(
            f"{source_file}: invalid id {case_id!r}; expected T<1-4>-<SCOPE>-<NUM>"
        )
    ctx = f"{source_file} ({case_id})"

    tier = raw.get("tier")
    if isinstance(tier, bool) or tier not in VALID_TIERS:
        raise SchemaError(f"{ctx}: tier must be one of {VALID_TIERS}, got {tier!r}")
    if expected_tier is not None and tier != expected_tier:
        raise SchemaError(
            f"{ctx}: tier {tier} does not match directory tier {expected_tier}"
        )
    if not case_id.startswith(f"T{tier}-"):
        raise SchemaError(f"{ctx}: id prefix must match tier T{tier}-")

    features = raw.get("features")
    if not isinstance(features, list) or not features:
        raise SchemaError(f"{ctx}: features must be a non-empty list")
    for feat in features:
        if not isinstance(feat, str) or feat not in VALID_FEATURES:
            raise SchemaError(f"{ctx}: invalid feature {feat!r}")

    title = raw.get("title")
    if not isinstance(title, str) or not title.strip():
        raise SchemaError(f"{ctx}: title must be a non-empty string")

    kind = raw.get("kind")
    if not isinstance(kind, str) or kind not in VALID_KINDS:
        raise SchemaError(f"{ctx}: kind must be one of {VALID_KINDS}, got {kind!r}")

    files_raw = raw.get("files")
    fixture_dir = raw.get("fixture_dir")
    files: dict[str, str] = {}

    if files_raw is not None:
        if not isinstance(files_raw, dict):
            raise SchemaError(f"{ctx}: files must be an object mapping path -> content")
        for rel_path, content in files_raw.items():
            if not is_safe_relpath(rel_path):
                raise SchemaError(f"{ctx}: unsafe relative file path {rel_path!r}")
            if not isinstance(content, str):
                raise SchemaError(
                    f"{ctx}: file {rel_path!r} content must be a string"
                )
            files[rel_path] = content

    if fixture_dir is not None:
        if not isinstance(fixture_dir, str) or not is_safe_relpath(fixture_dir):
            raise SchemaError(
                f"{ctx}: fixture_dir must be a safe relative path under cases/"
            )
        cases_root = cases_dir.resolve()
        resolved_fixture = (cases_root / fixture_dir).resolve()
        if (
            resolved_fixture != cases_root
            and cases_root not in resolved_fixture.parents
        ):
            raise SchemaError(
                f"{ctx}: fixture_dir {fixture_dir!r} escapes cases directory"
            )
        if not resolved_fixture.is_dir():
            raise SchemaError(
                f"{ctx}: fixture_dir {fixture_dir!r} does not exist at {resolved_fixture}"
            )

    if files_raw is None and fixture_dir is None:
        raise SchemaError(f"{ctx}: must specify 'files' or 'fixture_dir'")
    if kind != "cli" and not files and fixture_dir is None:
        raise SchemaError(
            f"{ctx}: non-'cli' case must provide non-empty 'files' or 'fixture_dir'"
        )

    args_raw = raw.get("args", [])
    if not isinstance(args_raw, list) or not all(isinstance(a, str) for a in args_raw):
        raise SchemaError(f"{ctx}: args must be a list of strings")

    git_init = raw.get("git_init", False)
    if not isinstance(git_init, bool):
        raise SchemaError(f"{ctx}: git_init must be a boolean")

    git_commits_raw = raw.get("git_commits", [])
    if not isinstance(git_commits_raw, list):
        raise SchemaError(f"{ctx}: git_commits must be a list")
    git_commits: list[GitCommitSpec] = []
    for idx, commit_raw in enumerate(git_commits_raw):
        if not isinstance(commit_raw, dict):
            raise SchemaError(f"{ctx}: git_commits[{idx}] must be an object")
        msg = commit_raw.get("message")
        cfiles = commit_raw.get("files")
        if not isinstance(msg, str) or not msg:
            raise SchemaError(
                f"{ctx}: git_commits[{idx}].message must be a non-empty string"
            )
        if not isinstance(cfiles, dict):
            raise SchemaError(f"{ctx}: git_commits[{idx}].files must be an object")
        parsed_cfiles: dict[str, Optional[str]] = {}
        for p, body in cfiles.items():
            if not is_safe_relpath(p):
                raise SchemaError(
                    f"{ctx}: git_commits[{idx}] unsafe file path {p!r}"
                )
            if body is not None and not isinstance(body, str):
                raise SchemaError(
                    f"{ctx}: git_commits[{idx}].files[{p!r}] must be str or null"
                )
            parsed_cfiles[p] = body
        git_commits.append(GitCommitSpec(message=msg, files=parsed_cfiles))

    lsp_requests_raw = raw.get("lsp_requests", [])
    if not isinstance(lsp_requests_raw, list) or not all(
        isinstance(item, dict) for item in lsp_requests_raw
    ):
        raise SchemaError(f"{ctx}: lsp_requests must be a list of JSON objects")
    if kind == "lsp_session" and not lsp_requests_raw:
        raise SchemaError(
            f"{ctx}: kind 'lsp_session' requires non-empty lsp_requests"
        )

    stdin = raw.get("stdin")
    if stdin is not None and not isinstance(stdin, str):
        raise SchemaError(f"{ctx}: stdin must be a string or null")

    env_raw = raw.get("env", {})
    if not isinstance(env_raw, dict) or not all(
        isinstance(k, str) and isinstance(v, str) for k, v in env_raw.items()
    ):
        raise SchemaError(f"{ctx}: env must be an object mapping str -> str")

    timeout_sec = raw.get("timeout_sec")
    if timeout_sec is not None:
        if isinstance(timeout_sec, bool) or not isinstance(timeout_sec, (int, float)):
            raise SchemaError(f"{ctx}: timeout_sec must be a positive number")
        if timeout_sec <= 0:
            raise SchemaError(f"{ctx}: timeout_sec must be > 0")
        timeout_sec = float(timeout_sec)

    if "expect" not in raw:
        raise SchemaError(f"{ctx}: missing required 'expect' object")
    expect = _validate_expect(raw["expect"], ctx)

    return TestCase(
        id=case_id,
        tier=tier,
        features=tuple(features),
        title=title,
        kind=kind,
        files=files,
        fixture_dir=fixture_dir,
        args=tuple(args_raw),
        git_init=git_init,
        git_commits=tuple(git_commits),
        lsp_requests=tuple(lsp_requests_raw),
        stdin=stdin,
        env=dict(env_raw),
        timeout_sec=timeout_sec,
        expect=expect,
        source_file=os.fspath(source_file),
    )


def discover_case_files(cases_dir: Path) -> list[tuple[int, Path]]:
    """Discover depth-1 *.json case files in cases/tier{1,2,3,4}/."""
    found: list[tuple[int, Path]] = []
    for tier in VALID_TIERS:
        tier_dir = cases_dir / f"tier{tier}"
        if not tier_dir.is_dir():
            continue
        for json_file in sorted(tier_dir.glob("*.json")):
            if json_file.is_file():
                found.append((tier, json_file))
    return found


def load_cases_from_file(
    path: Path,
    cases_dir: Path,
    *,
    expected_tier: Optional[int] = None,
) -> list[TestCase]:
    """Load and validate all TestCases from a JSON file."""
    try:
        raw_text = path.read_text(encoding="utf-8")
        data = json.loads(raw_text)
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise SchemaError(f"{path}: failed to read/parse JSON: {exc}") from exc

    if isinstance(data, list):
        items = data
    elif isinstance(data, dict) and "cases" in data:
        if not isinstance(data["cases"], list):
            raise SchemaError(f"{path}: 'cases' field must be a list")
        items = data["cases"]
    elif isinstance(data, dict):
        items = [data]
    else:
        raise SchemaError(
            f"{path}: top-level JSON must be a case object, array, or {{'cases': [...]}}"
        )

    return [
        validate_case(item, str(path), cases_dir, expected_tier=expected_tier)
        for item in items
    ]


def load_all_cases(cases_dir: Path) -> list[TestCase]:
    """Load all case files under cases/tier{1,2,3,4}/ and check ID uniqueness."""
    cases: list[TestCase] = []
    seen_ids: dict[str, str] = {}
    for tier, json_file in discover_case_files(cases_dir):
        loaded = load_cases_from_file(json_file, cases_dir, expected_tier=tier)
        for case in loaded:
            if case.id in seen_ids:
                raise SchemaError(
                    f"Duplicate test ID {case.id!r} in {json_file} and {seen_ids[case.id]}"
                )
            seen_ids[case.id] = str(json_file)
            cases.append(case)
    return cases
