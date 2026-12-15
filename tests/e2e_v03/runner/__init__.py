"""Opaque-box E2E test runner package for Cinch."""

from __future__ import annotations

SCHEMA_VERSION = 1

VALID_TIERS = (1, 2, 3, 4)

VALID_FEATURES = tuple(f"F{i:02d}" for i in range(1, 22))

VALID_KINDS = (
    "check_pass",
    "check_fail",
    "run_pass",
    "run_fail",
    "build_pass",
    "build_fail",
    "test_pass",
    "test_fail",
    "cli",
    "lsp_session",
    "sarif",
    "fix",
)
